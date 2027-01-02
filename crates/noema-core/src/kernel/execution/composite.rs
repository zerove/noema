//! `execute_composite`：复合 SOP 图并行调度与依赖聚合。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::*;

impl NoemaKernel {
    /// Execute composite.
    pub async fn execute_composite(
        &self,
        composite: &CompositeGraph,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        project_id: &str,
    ) -> Result<CompositeOutput, CoreError> {
        // P0 修复：环检测必须始终执行，即使提供了 execution_order。
        // 否则循环依赖跳过校验，调度器因 in_degree 永不归零而静默返回空结果。
        let resolved_order = DependencyResolver::resolve(composite)?;
        let order = if composite.execution_order.is_empty() {
            resolved_order
        } else {
            composite.execution_order.clone()
        };

        let order_len = order.len();
        let project_id_owned = project_id.to_string();

        // P1 修复：复合执行同时运行的 SOP 上限。每个 SOP 的认知循环会
        // 独立创建 Executor（各自持有 16 个节点并发许可），不设上限时
        // N 个并行 SOP 会放大为 16N 并发节点与同等规模的并行 LLM 管线。
        const MAX_CONCURRENT_SOPS: usize = 8;
        let sop_gate = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_SOPS));

        let mut failures: Vec<(String, String)> = Vec::new();
        let mut failed_ids: HashSet<String> = HashSet::new();
        let mut blocked: Vec<String> = Vec::new();
        let mut blocked_ids: HashSet<String> = HashSet::new();

        let mut results: HashMap<String, (NodeOutput, String)> = HashMap::with_capacity(order_len);

        let accumulated: Arc<DashMap<String, NodeOutput>> =
            Arc::new(DashMap::with_capacity(order_len));

        #[allow(clippy::type_complexity)]
        let mut join_set: JoinSet<(
            String,
            Result<
                (
                    NodeOutput,
                    crate::strategic_manager::CognitiveReport,
                    Option<Arc<SOPGraph>>,
                ),
                CoreError,
            >,
        )> = JoinSet::new();

        let in_degree: Arc<DashMap<String, usize>> = Arc::new(DashMap::with_capacity(order_len));

        for sop_id in &order {
            in_degree.entry(sop_id.clone()).or_insert(0);
        }

        for dep in &composite.dependencies {
            *in_degree.entry(dep.target_sop_id.clone()).or_insert(0) += 1;
        }

        let mut graph_cache: HashMap<String, (Arc<SOPGraph>, NodeIndex)> =
            HashMap::with_capacity(order_len);

        for sop_id in &order {
            let config = composite.graphs.get(sop_id).ok_or_else(|| {
                CoreError::Internal(format!("Graph {} not found in composite", sop_id))
            })?;

            let graph = SOPGraph::from_config(
                config,
                self.execution_manager.tool_router.clone(),
                self.test_executor.clone(),
            )
            .map_err(|e| CoreError::Internal(e.to_string()))?;

            let start_node = graph
                .graph
                .node_indices()
                .next()
                .ok_or_else(|| CoreError::Internal(format!("Graph {} has no nodes", sop_id)))?;

            graph_cache.insert(sop_id.clone(), (graph, start_node));
        }

        let composite = Arc::new(composite.clone());

        let self_arc = Arc::new(NoemaKernel {
            execution_manager: Arc::clone(&self.execution_manager),

            intelligence_manager: Arc::clone(&self.intelligence_manager),

            strategic_manager: Arc::clone(&self.strategic_manager),
            swarm_coordinator: Arc::clone(&self.swarm_coordinator),
            logical_simulator: Arc::clone(&self.logical_simulator),
            consensus: Arc::clone(&self.consensus),
            intervention_manager: Arc::clone(&self.intervention_manager),

            channel: Arc::clone(&self.channel),

            benchmark: Arc::clone(&self.benchmark),

            meta_learner: Arc::clone(&self.meta_learner),

            roadmap_manager: Arc::clone(&self.roadmap_manager),

            proposal_manager: Arc::clone(&self.proposal_manager),

            experience_bank: Arc::clone(&self.experience_bank),

            micro_reflector: self.micro_reflector.clone(),

            test_executor: self.test_executor.clone(),

            strategic_reflector: self.strategic_reflector.clone(),

            milestone_generator: self.milestone_generator.clone(),

            resource_optimizer: noema_roadmap::resource_optimizer::ResourceOptimizer::new(),
        });

        for sop_id in &order {
            if in_degree.get(sop_id).map(|d| *d).unwrap_or(0) == 0 {
                if let Some((graph, _start_node)) = graph_cache.remove(sop_id) {
                    let kernel = Arc::clone(&self_arc);

                    let acc = Arc::clone(&accumulated);

                    let composite_ref = Arc::clone(&composite);

                    let tx = event_tx.clone();

                    let sid = sop_id.clone();

                    let pid = project_id_owned.clone();
                    let gate = Arc::clone(&sop_gate);
                    let usage_scope = noema_llm_traits::usage_scope::captured_scope();
                    join_set.spawn(noema_llm_traits::usage_scope::attach_scope(
                        usage_scope,
                        async move {
                            let Ok(_sop_permit) = gate.acquire().await else {
                                return (
                                    sid,
                                    Err(CoreError::Internal(
                                        "SOP concurrency gate closed unexpectedly".into(),
                                    )),
                                );
                            };
                            let dep_ctx = build_dep_ctx_for(&sid, &composite_ref, &acc);

                            let result = kernel
                                .execute_with_cognition(graph, &sid, Some(&pid), dep_ctx, tx, None)
                                .await;

                            (sid, result)
                        },
                    ));
                }
            }
        }

        while let Some(res) = join_set.join_next().await {
            let (completed_id, outcome) = res.map_err(|e| CoreError::Internal(e.to_string()))?;

            let (node_output, report_obj, _evolved) = match outcome {
                Ok(triple) => triple,
                Err(e) => {
                    // P1 修复：单个 SOP 失败不再连坐中止兄弟 SOP。记录失败，
                    // 并把其传递闭包内的下游标记为 blocked（它们的输入已不可
                    // 能齐备）；无关分支跑完后由聚合错误统一报告。
                    // 旧行为：`?` 提前返回，JoinSet 被 drop，所有在跑的兄弟
                    // SOP 随之中止（副作用已提交、无清理、无报告）。
                    failures.push((completed_id.clone(), e.to_string()));
                    failed_ids.insert(completed_id.clone());
                    let mut queue: Vec<String> = composite
                        .dependencies
                        .iter()
                        .filter(|d| d.source_sop_id == completed_id)
                        .map(|d| d.target_sop_id.clone())
                        .collect();
                    while let Some(sid) = queue.pop() {
                        if blocked_ids.contains(&sid)
                            || results.contains_key(&sid)
                            || failed_ids.contains(&sid)
                        {
                            continue;
                        }
                        blocked.push(sid.clone());
                        blocked_ids.insert(sid.clone());
                        queue.extend(
                            composite
                                .dependencies
                                .iter()
                                .filter(|d| d.source_sop_id == sid)
                                .map(|d| d.target_sop_id.clone()),
                        );
                    }
                    continue;
                },
            };

            let report = format!(
                "Converged: {}, Iterations: {}",
                report_obj.converged, report_obj.iterations
            );

            accumulated.insert(completed_id.clone(), node_output.clone());

            results.insert(completed_id.clone(), (node_output, report));

            let ready: Vec<String> = {
                let mut ready = Vec::new();

                for dep in &composite.dependencies {
                    if dep.source_sop_id == completed_id {
                        if let Some(mut d) = in_degree.get_mut(&dep.target_sop_id) {
                            *d -= 1;

                            if *d == 0 {
                                ready.push(dep.target_sop_id.clone());
                            }
                        }
                    }
                }

                ready
            };

            for sid in ready {
                if let Some((graph, _start_node)) = graph_cache.remove(&sid) {
                    let kernel = Arc::clone(&self_arc);

                    let acc = Arc::clone(&accumulated);

                    let composite_ref = Arc::clone(&composite);

                    let tx = event_tx.clone();

                    let pid = project_id_owned.clone();
                    let gate = Arc::clone(&sop_gate);
                    let usage_scope = noema_llm_traits::usage_scope::captured_scope();
                    join_set.spawn(noema_llm_traits::usage_scope::attach_scope(
                        usage_scope,
                        async move {
                            let Ok(_sop_permit) = gate.acquire().await else {
                                return (
                                    sid,
                                    Err(CoreError::Internal(
                                        "SOP concurrency gate closed unexpectedly".into(),
                                    )),
                                );
                            };
                            let dep_ctx = build_dep_ctx_for(&sid, &composite_ref, &acc);

                            let result = kernel
                                .execute_with_cognition(graph, &sid, Some(&pid), dep_ctx, tx, None)
                                .await;

                            (sid, result)
                        },
                    ));
                }
            }
        }

        // P0 修复：调度停摆（依赖指向 execution_order 之外的图等）时
        // in_degree 永不归零、join_set 提前排空 —— 必须显式报错，
        // 不得静默返回部分结果。
        let accounted = results.len() + failures.len() + blocked.len();
        if accounted != order_len {
            return Err(CoreError::Internal(format!(
                "Composite execution stalled: {}/{} SOPs accounted \
                 (check dependencies against the execution set)",
                accounted, order_len
            )));
        }

        // P1 修复：SOP 失败在兄弟跑完后聚合报告（见失败处理分支）。
        if !failures.is_empty() {
            let details = failures
                .iter()
                .map(|(id, err)| format!("{id}: {err}"))
                .collect::<Vec<_>>()
                .join(" | ");
            return Err(CoreError::CompositeExecutionFailed {
                failed: failures.len(),
                blocked: blocked.len(),
                succeeded: results.len(),
                details,
            });
        }

        Ok(CompositeOutput {
            results,

            execution_order: order,
        })
    }
}
