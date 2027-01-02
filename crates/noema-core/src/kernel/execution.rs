//! 内核执行：目标驱动的 SOP 执行与记录。
//!
//! `NoemaKernel` 实现的一部分，为可读性从 `kernel.rs` 拆出。
//! 通过 `pub use kernel::*` 重新导出。

use std::sync::Arc;

use tokio::sync::mpsc;

use crate::*;

mod composite;
mod goal_context;
mod prepare_metrics;
mod record;
use prepare_metrics::{
    record_prepare_call, record_prepare_mode_call, record_prepare_seen, PREPARE_STRICT_CALLS,
    PREPARE_STRICT_REPEAT_CALLS, PREPARE_STRICT_SEEN,
};

/// prepare 阶段的逻辑仿真上下文是否与 iteration 0 的空上下文等价。
///
/// `LlmLogicalSimulator` 目前忽略 `ExecutionContext`，但 trait 并未承诺这一点；
/// 仅在上下文完全为空时才复用 prepare 阶段的仿真结果，避免依赖实现巧合。
fn execution_context_is_empty(ctx: &ExecutionContext) -> bool {
    ctx.results.is_empty()
        && ctx.measurements.is_empty()
        && ctx.trace.read().map(|trace| trace.is_empty()).unwrap_or(false)
        && ctx.notepad.read().map(|notepad| notepad.sections.is_empty()).unwrap_or(false)
        && ctx.modified_files.read().map(|files| files.is_empty()).unwrap_or(false)
        && ctx.last_node_completed.read().map(|last| last.is_none()).unwrap_or(false)
}

impl NoemaKernel {
    /// Execute goals.
    pub async fn execute_goals(
        &self,
        goals: &[&str],
        project_id: &str,
    ) -> Result<CompositeOutput, CoreError> {
        self.execute_goals_with_events(goals, project_id, None).await
    }

    /// Execute goals, forwarding every subgraph's events to `event_tx`.
    ///
    /// [`Self::execute_goals`] is the fire-and-forget form: it hardcodes
    /// `None` for the event sink, so subscribers see nothing. REST clients
    /// that need live progress must use this variant.
    pub async fn execute_goals_with_events(
        &self,
        goals: &[&str],
        project_id: &str,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
    ) -> Result<CompositeOutput, CoreError> {
        let ctx = ExecutionContext::new();

        let composite = noema_intel::synthesize_composite(
            goals,
            &*self.intelligence_manager.synthesizer,
            &ctx,
            project_id,
        )
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?;

        self.execute_composite(&composite, event_tx, project_id).await
    }

    /// 共同准备阶段：意图分析 → 经验检索 → 合成 → Swarm 审计 → 逻辑仿真门禁。
    /// 流式与非流式入口共享此管线（P0-2）。
    async fn prepare_goal_execution(
        &self,
        goal: &str,
        sop_id: &str,
        project_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<
        (
            Arc<SOPGraph>,
            String,
            Option<crate::strategic_manager::PreparedLogicalSimulation>,
        ),
        CoreError,
    > {
        tracing::debug!(
            "[execute_goal] Analyzing intent and searching for successful experiences for goal: {goal}"
        );

        let context_hash = format!("{:x}", md5::compute(goal));
        let seen_key = format!("{project_id}:{sop_id}:{context_hash}");
        let (cfg_max_iterations, cfg_convergence_threshold) = {
            let c = self.strategic_manager.config.read();
            (c.max_iterations, c.convergence_threshold)
        };
        let strict_key =
            format!("{seen_key}:maxi={cfg_max_iterations}:conv={cfg_convergence_threshold:.6}");
        let (prepare_calls, repeated_prepare, repeated_prepare_calls) =
            record_prepare_call(&seen_key);
        let (strict_prepare_calls, repeated_strict_prepare, repeated_strict_prepare_calls) =
            record_prepare_seen(
                &strict_key,
                &PREPARE_STRICT_CALLS,
                &PREPARE_STRICT_REPEAT_CALLS,
                &PREPARE_STRICT_SEEN,
            );
        tracing::debug!(
            prepare_key = %seen_key,
            prepare_calls,
            repeated_prepare,
            repeated_prepare_calls,
            strict_prepare_key = %strict_key,
            strict_prepare_calls,
            repeated_strict_prepare,
            repeated_strict_prepare_calls,
            "[execute_goal] Prepare cacheability signal (observe-only)"
        );
        let query = noema_types::experience::ExperienceQuery {
            query_text: goal.to_string(),
            context_hash,
            action_id: None,
            project_id: Some(project_id.to_string()),
            visual_embedding: None,
            limit: 5,
        };

        // 意图分类（LLM）与经验检索（存储/向量）互不依赖，并行以减少准备阶段墙钟时间。
        // 两者都只读且结果在 synthesize_goal 前汇合，语义与原串行版本一致。
        let prepare_started = std::time::Instant::now();
        let intent_fut = IntentGate::analyze(goal, &self.intelligence_manager.llm_client);
        let exp_fut = async {
            let mut insights: Option<String> = None;
            if let Ok(exps) = self.experience_bank.query_similar(query).await {
                let best_exp = exps.into_iter().filter(|e| e.outcome_success).min_by(|a, b| {
                    a.deviation_score
                        .partial_cmp(&b.deviation_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });

                if let Some(exp) = best_exp {
                    if let Ok(graph) = self.load_sop(&exp.action_id, project_id).await {
                        insights = Some(format!(
                            "Found highly relevant successful experience (SOP: {}). Nodes: {}. Deviation: {:.4}", 
                            exp.action_id,
                            graph.graph.node_indices().count(),
                            exp.deviation_score
                        ));

                        tracing::debug!(
                            "[execute_goal] Found and injecting most relevant experience: {}",
                            exp.action_id
                        );
                    }
                }
            }
            insights
        };

        let (mode, insights) = tokio::join!(intent_fut, exp_fut);
        let mode_key = format!("{seen_key}:{mode:?}");
        let (mode_prepare_calls, repeated_mode_prepare, repeated_mode_prepare_calls) =
            record_prepare_mode_call(&mode_key);
        tracing::debug!(
            elapsed_ms = prepare_started.elapsed().as_millis() as u64,
            mode_prepare_key = %mode_key,
            mode_prepare_calls,
            repeated_mode_prepare,
            repeated_mode_prepare_calls,
            "[execute_goal] Intent+experience ready. Mode: {mode:?}"
        );

        tracing::debug!("[execute_goal] Synthesizing SOP...");
        let synthesis_started = std::time::Instant::now();

        let synthesis = self
            .intelligence_manager
            .synthesize_goal(goal, ctx, project_id, mode, insights.as_deref())
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))?;

        tracing::debug!(
            elapsed_ms = synthesis_started.elapsed().as_millis() as u64,
            "[execute_goal] Synthesis complete. Plan: {}",
            synthesis.plan_description
        );

        // --- Swarm 审计与逻辑仿真循环 ---
        tracing::debug!("[prepare] Entering refinement loop (Swarm Audit + Logical Simulation)...");
        let refine_started = std::time::Instant::now();
        let mut current_config = noema_sop_model::SOPGraphConfig::from_graph(&synthesis.graph)
            .map_err(|e| CoreError::Internal(e.to_string()))?;
        let mut simulation_attempts = 0;
        let max_simulation_attempts = 3;

        // P1-1：仿真检出的 Critical 缺陷回灌给下一轮 Swarm 审计，
        // 并在重试耗尽后阻断执行（此前为静默放行）。
        let mut flaw_feedback: Option<String> = None;

        // 通过仿真门禁的图与其仿真结果一起返回：返回的最终图就是仿真时
        // 用的那张 Arc，iteration 0 才能用指针相等确认输入完全一致。
        let (graph, final_sim_result) = loop {
            // 1. Swarm 审计用于高层优化
            let audit_goal = match flaw_feedback.as_deref() {
                Some(flaws) => format!(
                    "{goal}\n\nKnown critical flaws from logical simulation (must be fixed):\n{flaws}"
                ),
                None => goal.to_string(),
            };
            let evolved_config = self
                .swarm_coordinator
                .coordinate_evolution(&audit_goal, &current_config)
                .await
                .map_err(|e| CoreError::Internal(format!("Swarm audit failed: {}", e)))?;

            // 2. 逻辑仿真用于深层缺陷检测
            let sim_graph = noema_sop_model::SOPGraph::from_config(
                &evolved_config,
                self.execution_manager.tool_router.clone(),
                self.test_executor.clone(),
            )
            .map_err(|e| {
                CoreError::Internal(format!("Failed to rebuild graph for simulation: {}", e))
            })?;

            let sim_result = self
                .logical_simulator
                .simulate_logic(Arc::clone(&sim_graph), ctx, sop_id, Some(goal))
                .await
                .map_err(|e| CoreError::Internal(format!("Logical simulation failed: {}", e)))?;

            let critical_flaws: Vec<String> = sim_result
                .flaws
                .iter()
                .filter(|f| matches!(f.severity, noema_intel::simulation::FlawSeverity::Critical))
                .map(|f| format!("[{}] {}", f.node_name, f.description))
                .collect();

            if sim_result.is_valid {
                tracing::debug!(
                    "[execute_goal] SOP passed logical simulation. Proceeding to execution."
                );
                break (sim_graph, sim_result);
            }

            simulation_attempts += 1;
            if simulation_attempts >= max_simulation_attempts {
                if critical_flaws.is_empty() {
                    tracing::debug!("[execute_goal] Max simulation attempts reached with warnings only. Proceeding with best available.");
                    break (sim_graph, sim_result);
                }
                // P1-1 门禁：Critical 缺陷重试耗尽后阻断，不得静默执行。
                return Err(CoreError::Internal(format!(
                    "Logical simulation still reports {} critical flaw(s) after {max_simulation_attempts} refinement attempts; execution blocked: {}",
                    critical_flaws.len(),
                    critical_flaws.join("; ")
                )));
            }

            tracing::debug!(
                "[execute_goal] Simulation detected {critical_flaws_len} critical flaws. Triggering re-evolution...",
                critical_flaws_len = critical_flaws.len()
            );

            // 将缺陷描述注入下一轮审计目标，使架构师针对性修复。
            flaw_feedback = Some(critical_flaws.join("\n"));
            current_config = evolved_config;
        };

        // prepare 用 `self.logical_simulator`，predict 用
        // `intelligence_manager.intel.logical_simulator`；两者通常指向同一实例，
        // 但字段可被单独替换。只有同一实例且上下文为空时，复用才等价。
        let simulator_is_shared = Arc::ptr_eq(
            &self.logical_simulator,
            &self.intelligence_manager.intel.logical_simulator,
        );
        let prepared_logic = if simulator_is_shared && execution_context_is_empty(ctx) {
            Some(crate::strategic_manager::PreparedLogicalSimulation::new(
                Arc::clone(&graph),
                sop_id,
                goal,
                final_sim_result,
            ))
        } else {
            None
        };
        tracing::debug!(
            elapsed_ms = refine_started.elapsed().as_millis() as u64,
            total_prepare_ms = prepare_started.elapsed().as_millis() as u64,
            attempts = simulation_attempts,
            has_prepared_logic_seed = prepared_logic.is_some(),
            "[prepare] Refinement loop complete. SOP ready for execution."
        );

        Ok((graph, synthesis.plan_description, prepared_logic))
    }

    /// Execute goal.
    pub async fn execute_goal(
        &self,
        goal: &str,
        sop_id: &str,
        project_id: &str,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        context_json: Option<&str>,
    ) -> Result<(NodeOutput, String), CoreError> {
        let ctx = ExecutionContext::new();

        let has_context_json = context_json.is_some();
        tracing::debug!(
            goal_len = goal.len(),
            sop_id = %sop_id,
            project_id = %project_id,
            has_context_json,
            "[execute_goal] Request received (cache-candidate observe-only)"
        );

        if let Some(ctx_str) = context_json {
            ctx.notepad
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .write_section("context".into(), ctx_str.into());
        }

        let (graph, plan_desc, prepared_logic) =
            self.prepare_goal_execution(goal, sop_id, project_id, &ctx).await?;

        tracing::debug!("[execute_goal] Entering cognitive loop...");

        let (res, report_obj, _) = self
            .execute_with_cognition_resolved(
                graph,
                sop_id,
                Some(goal),
                Some(project_id),
                None,
                event_tx,
                None,
                prepared_logic,
            )
            .await?;

        tracing::debug!("[execute_goal] Cognitive loop completed.");

        let report_str = format!(
            "Plan: {} | Report: {} iterations, converged={}",
            plan_desc, report_obj.iterations, report_obj.converged
        );

        let mermaid_graph = report_obj.to_mermaid();

        Ok((
            res,
            format!(
                "{}\n\n### Execution Trace\n```mermaid\n{}```",
                report_str, mermaid_graph
            ),
        ))
    }

    /// Execute goal streaming.
    pub async fn execute_goal_streaming(
        &self,
        goal: &str,
        sop_id: &str,
        project_id: &str,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        stream_tx: Option<mpsc::UnboundedSender<noema_sop_model::CognitiveEvent>>,
    ) -> Result<(NodeOutput, String), CoreError> {
        let ctx = ExecutionContext::new();

        // P0-2：与非流式入口共享同一准备管线（意图 → 经验 → 合成 →
        // Swarm 审计 → 逻辑仿真门禁），仅事件交付方式不同。
        let (graph, plan_desc, prepared_logic) =
            self.prepare_goal_execution(goal, sop_id, project_id, &ctx).await?;

        let (res, report_obj, _) = self
            .execute_with_cognition_resolved(
                graph,
                sop_id,
                Some(goal),
                Some(project_id),
                None,
                event_tx,
                stream_tx,
                prepared_logic,
            )
            .await?;

        let report_str = format!(
            "Plan: {} | Report: {} iterations, converged={}",
            plan_desc, report_obj.iterations, report_obj.converged
        );

        let mermaid_graph = report_obj.to_mermaid();

        Ok((
            res,
            format!(
                "{}\n\n### Execution Trace\n```mermaid\n{}```",
                report_str, mermaid_graph
            ),
        ))
    }
}
