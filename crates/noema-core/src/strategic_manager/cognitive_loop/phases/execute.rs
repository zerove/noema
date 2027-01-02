//! 阶段 2（执行）：运行 SOP 节点并记录执行轨迹。

use std::sync::Arc;

use parking_lot::Mutex;
use petgraph::graph::NodeIndex;
use serde_json::Value;
use tokio::sync::mpsc;
use tracing::Instrument;

use noema_intel::{NoemaSupervisor, SimulationResult};
use noema_sop_model::{CognitiveEvent, CognitiveMetrics, SOPGraph};

use crate::cognitive_loop_v2::AnomalyDetector;
use crate::{CoreError, ExecutionContext, ExecutionEvent, Executor, NodeOutput};

use super::super::super::StrategicManager;
use super::super::support::{iter_now, spawn_trace_recorder};

impl StrategicManager {
    /// 阶段 2（执行）：运行 SOP 节点，在后台记录执行轨迹，
    /// 并产出本轮迭代结果。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::strategic_manager::cognitive_loop) async fn execute_phase(
        &self,
        executor: &Executor,
        current_ref: &Arc<SOPGraph>,
        current_start: NodeIndex,
        exec_ctx: Option<Arc<ExecutionContext>>,
        prediction: &SimulationResult,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        iteration: usize,
        max_iterations: usize,
        convergence_threshold: f64,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
        event_tx: &Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: &impl Fn(&str, ExecutionEvent),
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
        anomaly_detector: &Arc<Mutex<AnomalyDetector>>,
        pivot_reason: &mut Option<String>,
        exec_pivot: &mut bool,
    ) -> Result<(Arc<ExecutionContext>, NodeOutput), CoreError> {
        // 查询 key 必须与 run_cognitive_loop 插入时一致（即 sop_id）。
        let active_key = sop_id.to_string();

        if let Some(mut status) = self.execution_manager.active_executions.get_mut(&active_key) {
            status.status = "Executing".into();
            status.thought_logs.push(format!("Iteration {}: Executing SOP nodes...", iteration));
            status.last_updated = iter_now();
        }
        broadcast_fn(
            sop_id,
            ExecutionEvent::CognitiveStep {
                step: "Executing".into(),
                message: format!("Iteration {}: Executing SOP nodes...", iteration),
                metrics: Some(CognitiveMetrics {
                    iteration,
                    deviation: 0.0,
                    confidence: prediction.success_probability,
                    progress: ((iteration as f32 + 0.5) / max_iterations as f32) * 100.0,
                    token_cost: 0,
                    stability: prediction.predicted_stability,
                    info_gain: 0.0,
                }),
            },
        );

        // ── 轨迹记录设置 ──────────────────────────────────────
        let (trace_tx, trace_rx) = mpsc::unbounded_channel::<ExecutionEvent>();
        spawn_trace_recorder(
            trace_rx,
            self.execution_manager.state_store.clone(),
            sop_id.to_string(),
            project_id.unwrap_or("default").to_string(),
            event_tx.clone(),
            anomaly_detector.clone(),
            Arc::clone(&self.anomaly_log),
            Some(self.execution_manager.cognitive_trace.clone()),
        );

        // 2. 执行（Execute）
        tracing::info!(iteration, "phase=execute");
        let final_ctx = match executor
            .execute_with_context(
                Arc::clone(current_ref),
                current_start,
                exec_ctx,
                Some(trace_tx),
                self.execution_manager.tool_router.clone(),
                Some(Arc::new(NoemaSupervisor::new(
                    self.intelligence_manager.intel.reflector.clone(),
                    prediction.clone(),
                    Arc::clone(current_ref),
                    convergence_threshold,
                    self.experience_bank.clone(),
                    goal_text.unwrap_or(sop_id).to_string(),
                    project_id.unwrap_or("default").to_string(),
                ))),
                micro_reflector,
                self.visual_manager.clone(),
            )
            .instrument(tracing::info_span!("execute_with_context", iteration))
            .await
        {
            Ok(ctx) => ctx,
            Err(CoreError::StrategicPivot(reason)) => {
                *pivot_reason = Some(reason);
                *exec_pivot = true;
                Arc::new(ExecutionContext::new())
            },
            Err(e) => return Err(e),
        };

        // 占位文本必须以**执行期** pivot 为准，不能看 `pivot_reason`：
        // 后者会被预测阶段的「Logical Flaw Detected」污染（第 723 行），
        // 导致一次执行成功的迭代被替换成 `"Strategic Pivot: ..."` 假结果，
        // 而上层仍会把它当正常结果返回给客户端。
        let result = if *exec_pivot {
            NodeOutput::from(Value::String(format!(
                "Strategic Pivot: {}",
                pivot_reason.as_deref().unwrap_or("unknown")
            )))
        } else {
            let start_name = current_ref
                .graph
                .node_weight(current_start)
                .map(|n| n.name().to_string())
                .ok_or_else(|| CoreError::Internal("Start node not found".into()))?;
            final_ctx.get_result(&start_name).ok_or(CoreError::NoResultProduced)?
        };

        // 推送执行事件
        if let Some(ref tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::Execute {
                node: current_start.index().to_string(),
                result: result.clone(),
            });
        }

        Ok((final_ctx, result))
    }
}
