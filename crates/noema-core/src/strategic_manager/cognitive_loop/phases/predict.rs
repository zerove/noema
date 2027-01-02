//! 阶段 1（预测）：路径模拟、逻辑一致性审计与概率规划。

use std::sync::Arc;

use tokio::sync::mpsc;
use tracing::Instrument;

use noema_intel::SimulationResult;
use noema_sop_model::{CognitiveEvent, CognitiveMetrics, SOPGraph};

use crate::{CoreError, ExecutionContext, ExecutionEvent};

use super::super::super::StrategicManager;
use super::super::support::critical_flaw_pivot_reason;

impl StrategicManager {
    /// 阶段 1（预测）：模拟潜在执行路径，审计逻辑
    /// 一致性，用概率规划器对路径排序，并发送事件。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::strategic_manager::cognitive_loop) async fn predict_phase(
        &self,
        current_ref: &Arc<SOPGraph>,
        ctx: &ExecutionContext,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        depth: noema_intel::CognitiveDepth,
        prepared_logic: Option<&noema_intel::simulation::LogicalSimulationResult>,
        iteration: usize,
        max_iterations: usize,
        iter_now: u64,
        broadcast_fn: &impl Fn(&str, ExecutionEvent),
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
    ) -> Result<(SimulationResult, Option<String>), CoreError> {
        // 查询 key 必须与 run_cognitive_loop 插入时一致（即 sop_id）。
        let active_key = sop_id.to_string();

        let mut pivot_reason: Option<String> = None;

        // 1. 预测（Predict）
        tracing::info!(iteration, "phase=predict");
        let prediction = if !depth.should_simulate() {
            tracing::info!(sop_id, "Skipping simulation phase due to low complexity");
            noema_intel::simulation::SimulationResult {
                success_probability: 1.0,
                predicted_stability: 1.0,
                path_id: "default".into(),
                estimated_cost: 0,
                predicted_effort: 0,
                predicted_outcome: "success".into(),
            }
        } else {
            if let Some(mut status) = self.execution_manager.active_executions.get_mut(&active_key)
            {
                status.status = "Predicting".into();
                status.thought_logs.push(format!(
                    "Iteration {}: Simulating potential paths...",
                    iteration
                ));
                status.last_updated = iter_now;
            }
            broadcast_fn(
                sop_id,
                ExecutionEvent::CognitiveStep {
                    step: "Predicting".into(),
                    message: format!("Iteration {}: Simulating potential paths...", iteration),
                    metrics: Some(CognitiveMetrics {
                        iteration,
                        deviation: 0.0,
                        confidence: 0.0,
                        progress: (iteration as f32 / max_iterations as f32) * 100.0,
                        token_cost: 0,
                        stability: 1.0,
                        info_gain: 0.0,
                    }),
                },
            );
            let prediction = self
                .intelligence_manager
                .intel
                .simulator
                .simulate(
                    Arc::clone(current_ref),
                    ctx,
                    project_id.unwrap_or("default"),
                    sop_id,
                    goal_text,
                )
                .instrument(tracing::info_span!("simulate", iteration))
                .await
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            // 仿真内部构造提示词，调用方看不到 payload 大小 → 用固定估算。
            self.record_llm_stage_usage(sop_id, "predict", None);
            prediction
        };

        // 1.5 逻辑仿真（白盒）
        if let Some(mut status) = self.execution_manager.active_executions.get_mut(&active_key) {
            status.status = "Simulating Logic".into();
            status.thought_logs.push(format!(
                "Iteration {}: Auditing logical consistency...",
                iteration
            ));
            status.last_updated = iter_now;
        }
        let log_sim_result = if let Some(prepared) = prepared_logic {
            tracing::debug!(
                sop_id,
                "Reusing prepare-stage logical simulation result for iteration 0"
            );
            Ok(prepared.clone())
        } else {
            self.intelligence_manager
                .intel
                .logical_simulator
                .simulate_logic(Arc::clone(current_ref), ctx, sop_id, goal_text)
                .await
        };

        if let Ok(sim_res) = log_sim_result {
            pivot_reason = critical_flaw_pivot_reason(&sim_res);
        }

        // ── 概率路径排序 ──────────────────────────────────
        // 使用概率规划器对路径排序并选择最优路径
        let ranked_path =
            self.probabilistic_planner.select_optimal_path(std::slice::from_ref(&prediction));
        if let Some(ref rp) = ranked_path {
            tracing::info!(
                sop_id,
                path_id = %rp.path_id,
                composite_score = rp.composite_score,
                risk = ?rp.risk_level,
                "Probabilistic planner: optimal path selected"
            );
            if let Some(ref tx) = stream_tx {
                let _ = tx.send(CognitiveEvent::CognitiveStep {
                    step: "Planning".into(),
                    message: format!(
                        "Optimal path: {} (score: {:.3}, risk: {:?})",
                        rp.path_id, rp.composite_score, rp.risk_level
                    ),
                    metrics: Some(CognitiveMetrics {
                        iteration,
                        deviation: 0.0,
                        confidence: rp.success_probability,
                        progress: (iteration as f32 / max_iterations as f32) * 100.0,
                        token_cost: 0,
                        stability: rp.confidence,
                        info_gain: 0.0,
                    }),
                });
            }
        }
        // ──────────────────────────────────────────────────────────────────

        // 推送预测事件
        if let Some(ref tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::Predict {
                prediction: serde_json::to_value(&prediction).unwrap_or_default(),
            });
        }

        Ok((prediction, pivot_reason))
    }
}
