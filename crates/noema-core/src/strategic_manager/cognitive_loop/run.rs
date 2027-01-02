//! 认知循环编排：`run_cognitive_loop` 与 `run_cognitive_loop_with_prepared`。

use std::sync::Arc;
use std::time::{Instant, SystemTime};

use parking_lot::Mutex;
use tokio::sync::mpsc;
use tracing::{instrument, Instrument};

use noema_metrics::observability::{cognitive_loop_span, evolution_span, reflection_span};
use noema_sop_model::{CognitiveEvent, CognitiveMetrics, SOPGraph};

use crate::cognitive_loop_v2::{AdaptiveDepthController, AnomalyDetector};
use crate::{CoreError, ExecutionContext, ExecutionEvent, ExecutionStatus, Executor, NodeOutput};

use super::super::{CognitiveIteration, CognitiveReport, StrategicManager};
use super::engine::PreparedLogicalSimulation;
use super::guards::{stage_cost_guard, ActiveExecutionGuard};
use super::support::{effective_convergence_threshold, effective_max_iterations};

impl StrategicManager {
    /// Run the full cognitive loop: predict → execute → reflect → evolve.
    ///
    /// Iterates the SOP graph until all nodes complete or a stop condition fires.
    /// Each iteration uses the LLM-driven predictor to choose the next node,
    /// executes it via the tool registry, reflects on the outcome through the
    /// configured [`MicroReflector`], and applies any graph evolution produced
    /// by the evolver before the next iteration.
    ///
    /// # Arguments
    /// * `sop_graph` - The cognitive DAG to execute (shared, may be cloned)
    /// * `sop_id` - Identifier of the SOP definition being run
    /// * `goal_text` - Optional user-facing goal that seeded this SOP
    /// * `project_id` - Optional project scope for outcome persistence
    /// * `initial_ctx` - Optional pre-populated execution context
    /// * `event_tx` - Optional channel for [`ExecutionEvent`]s (for TUI/SSE)
    /// * `broadcast_fn` - Synchronous broadcast hook (e.g. metrics emission)
    /// * `stream_tx` - Optional channel for [`CognitiveEvent`] streaming
    /// * `micro_reflector` - Optional custom reflection strategy
    ///
    /// # Returns
    /// The final node output, the cognitive report (reflections + evolution),
    /// and an optional updated graph if the evolver produced structural changes.
    #[allow(clippy::too_many_arguments)]
    pub async fn run_cognitive_loop(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: impl Fn(&str, ExecutionEvent),
        stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError> {
        self.run_cognitive_loop_with_prepared(
            sop_graph,
            sop_id,
            goal_text,
            project_id,
            initial_ctx,
            event_tx,
            broadcast_fn,
            stream_tx,
            micro_reflector,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    #[instrument(skip_all, fields(sop_id = %sop_id, graph_nodes = sop_graph.graph.node_count()))]
    pub(super) async fn run_cognitive_loop_with_prepared(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: impl Fn(&str, ExecutionEvent),
        stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
        prepared_logic: Option<PreparedLogicalSimulation>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError> {
        let _start_time = std::time::Instant::now();

        // P0-1：每次运行使用独立的控制器与检测器实例（从共享配置模板
        // 继承参数），不再触碰 StrategicManager 上的共享实例。并发运行
        // 的置信度历史/异常基线互不污染，也无需在启动时 reset（reset
        // 会清掉其他并发运行的状态）。
        let depth_controller = {
            let shared = &self.depth_controller;
            let local = AdaptiveDepthController::new(
                *shared.target_confidence.read(),
                *shared.min_improvement.read(),
                shared.max_iterations,
                shared.min_iterations,
            );
            local
        };
        let anomaly_detector = {
            let shared = self.anomaly_detector.lock();
            Arc::new(Mutex::new(AnomalyDetector::new(
                shared.fuel_threshold,
                shared.duration_threshold,
                shared.error_rate_threshold,
            )))
        };

        // active_executions 以 sop_id 为 key：bridge 的 status/abort/pause/
        // resume/redirect 以及下面三个 phase 函数都按 sop_id 查询。早期版本
        // 曾用 `sop_id@纳秒` 做 key，但查询端仍是 sop_id，导致状态更新与
        // 中断全部命中不到，且条目永不回收（每次执行泄漏一条）。
        let active_key = sop_id.to_string();

        // --- 热启动阶段（HOT START） ---
        let (mut current_ref, hot_start_active) =
            self.hot_start_phase(&sop_graph, goal_text, project_id, &stream_tx).await;

        let (_current_strategy, _current_params) = {
            let context = serde_json::json!({
                "sop_id": sop_id,
                "node_count": current_ref.graph.node_count(),
            });
            let ml = self.meta_learner.lock();
            ml.best_strategy_params(&context)
                .unwrap_or_else(|| ("balanced".to_string(), serde_json::json!({})))
        };

        // iteration 0 的预测阶段复用本处复杂度分析结果：两者输入（热启动后的
        // current_ref、goal_text、project_id）完全一致，且期间没有经验写入或
        // 图变更。iteration > 0 时图可能已经被演进改写，届时再重新分析。
        let initial_depth = noema_intel::ComplexityAnalyzer::analyze(
            self.experience_bank.clone(),
            &current_ref,
            goal_text.unwrap_or(sop_id),
            project_id,
        )
        .await;

        let (max_iterations, convergence_threshold) = {
            // --- 动态深度调整（P1-4 去重：单一 ComplexityAnalyzer 分析）---
            // 此前这里与 AdaptiveDepthController::initial_budget 内部对同一输入
            // 各做一次 ComplexityAnalyzer::analyze，调参面翻倍；现在只分析一次，
            // 控制器预算经 budget_from_depth 复用本处结果。
            let depth = initial_depth;

            let (mut d_max, d_thresh) = depth.to_config();

            // v2：控制器初始预算，复用上方分析结果（热启动减半前计算，
            // 与原 initial_budget 行为等价——其内部分析同样不含热启动逻辑）
            let v2_budget = depth_controller.budget_from_depth(d_max) as u32;

            // 如果热启动生效，可以大幅减少迭代次数
            if hot_start_active {
                d_max = (d_max / 2).max(2);
            }

            // 用户显式配置的 max_iterations 是硬上限（评审 A4 遗留缺口修复）：
            // 自适应深度只能在预算内减少迭代，不得突破用户设置的上限。
            let final_max =
                effective_max_iterations(d_max, v2_budget, self.config.read().max_iterations);

            // 基线仅用于日志对比；动态结果不写回共享 config（见 dbc2f7a）。
            // 此前的写回-读回模式会让并发执行的循环互相覆盖 max_iterations/convergence_threshold
            // （写回值只有本运行读一次，其余全是污染）。行为与原先完全等价：
            // 本轮实际生效的就是下方局部返回的 final_max/eff_threshold。
            // 完整背景见 docs/work-summaries/2026-08-26_architecture-review.md P0-1。
            let baseline = self.config.read();
            let user_threshold = baseline.convergence_threshold;
            // 自适应阈值只能在用户包络内收紧（见 effective_convergence_threshold）。
            // 接线修复：此前 d_thresh 直接生效，cognitive_loop.convergence_threshold
            // 只被 apply_cognitive_loop_config 写进日志，从不影响循环行为。
            let eff_threshold = effective_convergence_threshold(d_thresh, user_threshold);
            tracing::info!(
                "Loop parameters: baseline max_iterations {}, effective {} (v2 budget {}), \
                 threshold adaptive {} -> effective {} (user {})",
                baseline.max_iterations,
                final_max,
                v2_budget,
                d_thresh,
                eff_threshold,
                user_threshold
            );

            (final_max as usize, eff_threshold)
        };

        let span = tracing::info_span!("strategic.run_cognitive_loop", sop_id = %sop_id, graph_nodes = sop_graph.graph.node_count());
        let _enter = span.enter();

        let now =
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
        self.execution_manager.active_executions.insert(
            active_key.clone(),
            ExecutionStatus {
                goal_id: sop_id.to_string(),
                status: "Initializing".into(),
                current_node: None,
                thought_logs: vec!["Starting cognitive loop...".into()],
                progress: 0.0,
                last_updated: now,
            },
        );

        // 用 Drop guard 兜住所有退出路径（含 `?` 提前返回与 panic），
        // 否则 active_executions 会随每次执行泄漏一条。
        let _active_exec_guard = ActiveExecutionGuard {
            map: self.execution_manager.active_executions.clone(),
            key: active_key.clone(),
        };

        broadcast_fn(
            sop_id,
            ExecutionEvent::CognitiveStep {
                step: "Initializing".into(),
                message: "Starting cognitive loop...".into(),
                metrics: Some(CognitiveMetrics {
                    iteration: 0,
                    deviation: 0.0,
                    confidence: 0.0,
                    progress: 0.0,
                    token_cost: 0,
                    stability: 1.0,
                    info_gain: 0.0,
                }),
            },
        );

        let executor = Executor::new(
            self.test_executor.clone(),
            self.intervention_manager.clone(),
            self.internalization_manager.clone(),
            self.visual_manager.clone(),
        );
        let mut current_start = sop_graph.start_node;
        let mut iterations: Vec<CognitiveIteration> = Vec::with_capacity(max_iterations);
        let mut final_result = NodeOutput::default();
        let mut final_evolved: Option<Arc<SOPGraph>> = None;
        let initial_ctx_for_iter = initial_ctx;
        // 统计「本轮产出的是真实执行结果」而非 StrategicPivot 占位文本的次数。
        //
        // 背景：`execute_phase` 捕获 `CoreError::StrategicPivot` 后不向上报错，
        // 而是构造 `"Strategic Pivot: ..."` 文本当作节点输出（见 execute_phase
        // 内的 result 分支）。若不做区分，一轮里所有节点都失败的情况会被
        // 伪装成正常执行，最终 `run_cognitive_loop` 无条件 `Ok`，桥接层再
        // 硬编码 status="SUCCESS"，调用方将无法分辨「执行成功」与「一执行就崩」。
        //
        // 语义边界：**只有当全部迭代都只产出 pivot 占位文本、零真实执行结果时**
        // 才判定为失败；只要有任意一轮拿到了真实执行结果，就仍然视为成功
        // （中途 pivot 后恢复是合法路径）。
        //
        // 关键：统计依据是 `exec_pivot`（执行期 pivot 信号）而**不是**
        // `pivot_reason`。后者有两个来源——预测阶段的「Logical Flaw Detected」
        // 与执行阶段的 StrategicPivot——前者并不代表本轮没执行。
        let mut real_result_iterations: usize = 0;

        for iteration in 0..max_iterations {
            let iter_start = Instant::now();
            let iter_span = tracing::info_span!("cognitive_iteration", iteration, sop_id = %sop_id);
            let _iter_enter = iter_span.enter();

            let ctx = ExecutionContext::with_capacity(current_ref.graph.node_count());
            let iter_now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();

            // 1. 预测（Predict）
            let predict_span = cognitive_loop_span(sop_id, iteration);
            // `exec_pivot` 只标记**执行阶段**发生的 StrategicPivot，与
            // `pivot_reason` 的预测期赋值（Logical Flaw）严格区分。
            let mut exec_pivot = false;
            let predict_depth = if iteration == 0 {
                initial_depth
            } else {
                noema_intel::ComplexityAnalyzer::analyze(
                    self.experience_bank.clone(),
                    &current_ref,
                    goal_text.unwrap_or(sop_id),
                    project_id,
                )
                .await
            };
            // prepare 阶段刚对同一张图/同一目标做过白盒逻辑仿真；仅当热启动
            // 没有替换图且处于 iteration 0 时复用，其他情况必须重新仿真。
            let prepared_logic_for_predict = if iteration == 0 {
                prepared_logic
                    .as_ref()
                    .filter(|prepared| prepared.matches(&current_ref, sop_id, goal_text))
                    .map(PreparedLogicalSimulation::result)
            } else {
                None
            };
            let (prediction, mut pivot_reason) = {
                let _stage_guard = stage_cost_guard(sop_id, iteration, "predict");
                self.predict_phase(
                    &current_ref,
                    &ctx,
                    sop_id,
                    goal_text,
                    project_id,
                    predict_depth,
                    prepared_logic_for_predict,
                    iteration,
                    max_iterations,
                    iter_now,
                    &broadcast_fn,
                    &stream_tx,
                )
                .instrument(predict_span)
                .await?
            };

            let exec_ctx = if iteration == 0 {
                initial_ctx_for_iter.clone()
            } else {
                None
            };

            // 2. 执行（Execute）
            let exec_span = tracing::info_span!("execute_phase", sop_id = %sop_id, iteration);
            let (final_ctx, result) = {
                let _stage_guard = stage_cost_guard(sop_id, iteration, "execute");
                self.execute_phase(
                    &executor,
                    &current_ref,
                    current_start,
                    exec_ctx,
                    &prediction,
                    sop_id,
                    goal_text,
                    project_id,
                    iteration,
                    max_iterations,
                    convergence_threshold,
                    micro_reflector.clone(),
                    &event_tx,
                    &broadcast_fn,
                    &stream_tx,
                    &anomaly_detector,
                    &mut pivot_reason,
                    &mut exec_pivot,
                )
                .instrument(exec_span)
                .await?
            };

            final_result = result.clone();
            if !exec_pivot {
                real_result_iterations += 1;
            }

            // 3. 反思（Reflect）
            let reflect_span = reflection_span(sop_id, iteration);
            let reflection = {
                let _stage_guard = stage_cost_guard(sop_id, iteration, "reflect");
                self.reflect_phase(
                    &current_ref,
                    &final_ctx,
                    &prediction,
                    &pivot_reason,
                    sop_id,
                    iteration,
                    max_iterations,
                    convergence_threshold,
                    goal_text,
                    project_id,
                    &stream_tx,
                )
                .instrument(reflect_span)
                .await?
            };

            // 4. 演进（Evolve）
            let evolve_span = evolution_span(sop_id, iteration);
            let evolved_graph = {
                let _stage_guard = stage_cost_guard(sop_id, iteration, "evolve");
                self.evolve_phase(
                    &ctx,
                    &current_ref,
                    &reflection,
                    &prediction,
                    sop_id,
                    goal_text,
                    project_id,
                )
                .instrument(evolve_span)
                .await
            };

            // 4.5 在采纳演进结果之前先做验证
            let final_evolved_graph = if let Some(eg) = evolved_graph {
                self.verify_evolution(
                    eg,
                    &ctx,
                    &prediction,
                    sop_id,
                    project_id,
                    goal_text,
                    iteration,
                    &stream_tx,
                )
                .await
            } else {
                None
            };

            let has_evolved = final_evolved_graph.is_some();
            let _iter_duration = iter_start.elapsed();
            let confidence = 1.0 - reflection.deviation_score.min(1.0);
            iterations.push(CognitiveIteration {
                iteration,
                prediction: prediction.clone(),
                deviation_score: reflection.deviation_score,
                suggestions: reflection.suggested_improvements.clone(),
                evolved: has_evolved,
            });

            // v2：将置信度反馈给 AdaptiveDepthController
            let should_continue = depth_controller.observe_iteration(confidence);

            // v2：检查异常报告是否触发额外反思
            let anomaly_report = anomaly_detector.lock().generate_report();
            if anomaly_report.should_extra_reflect {
                tracing::warn!(
                    anomalies = anomaly_report.anomalies.len(),
                    severity = ?anomaly_report.overall_severity,
                    "V2 AnomalyDetector triggered extra reflection"
                );
                if let Some(ref tx) = stream_tx {
                    let _ = tx.send(CognitiveEvent::CognitiveStep {
                        step: "AnomalyDetected".into(),
                        message: format!(
                            "{} anomalies (severity: {:?})",
                            anomaly_report.anomalies.len(),
                            anomaly_report.overall_severity,
                        ),
                        metrics: Some(CognitiveMetrics {
                            iteration,
                            deviation: reflection.deviation_score,
                            confidence,
                            progress: (iteration as f32 / max_iterations as f32) * 100.0,
                            token_cost: 0,
                            stability: prediction.predicted_stability,
                            info_gain: 0.0,
                        }),
                    });
                }
            }

            if (reflection.deviation_score < convergence_threshold || !has_evolved)
                && !anomaly_report.should_extra_reflect
            {
                if !has_evolved && reflection.deviation_score >= convergence_threshold {
                    self.detect_tool_gap_and_self_program(
                        &reflection,
                        &current_ref,
                        sop_id,
                        goal_text,
                        &stream_tx,
                    )
                    .await;
                }
                final_evolved = final_evolved_graph;
                break;
            }

            // v2：深度控制器建议停止时也跳出循环
            if !should_continue && reflection.deviation_score < convergence_threshold * 1.5 {
                tracing::info!(
                    iteration,
                    confidence,
                    "AdaptiveDepthController: stopping early (convergence plateau)"
                );
                final_evolved = final_evolved_graph;
                break;
            }

            if let Some(eg) = final_evolved_graph {
                current_start = eg.start_node;
                current_ref = eg;
            } else {
                break;
            }

            // 更新认知图谱（Cognitive Map）用于可视化
            let cog_map = Self::build_cog_map(
                sop_id,
                goal_text.unwrap_or(sop_id),
                &current_ref,
                &final_ctx,
                iteration,
                None, // Active node would be the one currently being executed
            )?;
            self.execution_manager.cognitive_maps.insert(sop_id.to_string(), cog_map);

            // 战略转移分析：检查语义失败簇
            self.maybe_submit_strategic_shift(sop_id, goal_text, project_id, &stream_tx).await;
        }

        let converged =
            iterations.last().map(|i| i.deviation_score < convergence_threshold).unwrap_or(false);

        // 零真实产出的硬失败：每一轮都以 StrategicPivot 收场。
        //
        // 若不加拦截，`final_result` 会是 `"Strategic Pivot: ..."` 占位文本，
        // 上层（run_execution → execute_sop_impl）会把它当作正常结果，
        // 最终向客户端返回 status="SUCCESS"，把「所有节点都执行失败」
        // 伪装成成功。有了这个分支，客户端会收到真正的错误。
        //
        // 判定条件用「零真实结果」而非「converged」：中途 pivot 后恢复是
        // 合法路径，不应被误判为失败。
        if real_result_iterations == 0 {
            // `final_result` 此时就是占位文本，取其字符串作为 pivot 原因。
            let last_pivot = final_result.as_value().as_str().unwrap_or("unknown").to_string();
            return Err(CoreError::AllIterationsPivoted(
                iterations.len(),
                last_pivot,
            ));
        }

        // 推送完成事件
        if let Some(ref tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::Complete {
                final_result: final_result.clone(),
                converged,
            });
        }

        let report_obj = CognitiveReport {
            iterations: iterations.len(),
            converged,
            final_deviation: iterations.last().map(|i| i.deviation_score).unwrap_or(0.0),
            history: iterations,
            traces: vec![], // Simplified for rewrite
        };

        Ok((final_result, report_obj, final_evolved))
    }
}
