//! 认知循环纯辅助函数（无状态/可独立测试）。

use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::mpsc;

use noema_mem::MfsStore;

use crate::cognitive_loop_v2::{AnomalyDetector, AnomalyLog};
use crate::ExecutionEvent;

/// 计算认知循环的有效最大迭代次数（评审 A4 遗留缺口修复，275a435）。
///
/// 语义：自适应深度分析只能在用户配置预算内**减少**迭代，
/// 不得突破 `max_iterations` 硬上限。三个输入按优先级取最小值：
/// 1. `adaptive_depth`：复杂度分析得出的动态深度上限；
/// 2. `v2_budget`：深度控制器基于经验库给出的初始预算；
/// 3. `user_cap`：用户显式配置的 `max_iterations`（硬顶，最高优先级约束）。
pub fn effective_max_iterations(adaptive_depth: u32, v2_budget: u32, user_cap: u32) -> u32 {
    adaptive_depth.min(v2_budget).min(user_cap)
}

/// 计算认知循环的有效收敛阈值（`convergence_threshold` 接线修复）。
///
/// **语义**：自适应分析只能在用户配置的包络内**收紧**，不得突破用户的明确设定：
/// 1. 取 `min(adaptive_threshold, user_threshold)`；
/// 2. 用户配置为 `0.0` 时视为「不额外收紧」，完全采用自适应档位。
pub fn effective_convergence_threshold(adaptive_threshold: f64, user_threshold: f64) -> f64 {
    if user_threshold <= 0.0 {
        adaptive_threshold
    } else {
        adaptive_threshold.min(user_threshold)
    }
}

pub(super) fn critical_flaw_pivot_reason(
    sim_res: &noema_intel::simulation::LogicalSimulationResult,
) -> Option<String> {
    sim_res
        .flaws
        .iter()
        .find(|f| matches!(f.severity, noema_intel::simulation::FlawSeverity::Critical))
        .map(|f| format!("Logical Flaw Detected: {}", f.description))
}

/// 当前 Unix 时间戳（秒）。
pub(super) fn iter_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// 启动后台任务，将执行轨迹事件记录到结构化
/// 存储，同时喂给异常检测器，并转发到用户事件流。
///
/// 微反思 (MicroReflection) 事件同时写入认知决策环形缓冲
/// （CognitiveStep 已由 broadcast_event 记录，此处只补充微反思）。
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_trace_recorder(
    mut trace_rx: mpsc::UnboundedReceiver<ExecutionEvent>,
    store_clone: Arc<MfsStore>,
    sop_id_clone: String,
    project_id: String,
    user_event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
    anomaly_det: Arc<Mutex<AnomalyDetector>>,
    anomaly_log: Arc<AnomalyLog>,
    cognitive_trace: Option<Arc<crate::execution_manager::CognitiveTraceBuffer>>,
) {
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        while let Some(event) = trace_rx.recv().await {
            // 0. 喂给 AnomalyDetector 用于 v2 运行时监控
            match &event {
                ExecutionEvent::NodeCompleted {
                    node_name,
                    fuel_consumed,
                    duration_ms,
                    ..
                } => {
                    let anomalies = anomaly_det.lock().observe(
                        node_name,
                        *fuel_consumed as u64,
                        *duration_ms as u64,
                        true,
                    );
                    anomaly_log.record(&anomalies, &sop_id_clone);
                },
                ExecutionEvent::NodeFailed {
                    node_name,
                    fuel_consumed,
                    duration_ms,
                    ..
                } => {
                    let anomalies = anomaly_det.lock().observe(
                        node_name,
                        *fuel_consumed as u64,
                        *duration_ms as u64,
                        false,
                    );
                    anomaly_log.record(&anomalies, &sop_id_clone);
                },
                _ => {},
            }
            // 1. 记录到结构化存储
            match &event {
                ExecutionEvent::NodeCompleted {
                    node_name,
                    output,
                    fuel_consumed,
                    duration_ms,
                } => {
                    if let Err(e) = store_clone
                        .record_trace_event(
                            &project_id,
                            &sop_id_clone,
                            node_name,
                            "ok",
                            Some(output.to_string()),
                            *fuel_consumed,
                            *duration_ms,
                        )
                        .await
                    {
                        tracing::warn!(
                            project_id = %project_id,
                            sop_id = %sop_id_clone,
                            node_name = %node_name,
                            error = %e,
                            "failed to record NodeCompleted trace event; continuing event loop"
                        );
                    }
                },
                ExecutionEvent::NodeFailed {
                    node_name,
                    error,
                    fuel_consumed,
                    duration_ms,
                } => {
                    if let Err(e) = store_clone
                        .record_trace_event(
                            &project_id,
                            &sop_id_clone,
                            node_name,
                            "error",
                            Some(error.clone()),
                            *fuel_consumed,
                            *duration_ms,
                        )
                        .await
                    {
                        tracing::warn!(
                            project_id = %project_id,
                            sop_id = %sop_id_clone,
                            node_name = %node_name,
                            error = %e,
                            "failed to record NodeFailed trace event; continuing event loop"
                        );
                    }
                },
                _ => {},
            }
            // 2. 转发到原始事件流
            if let Some(ref buf) = cognitive_trace {
                if matches!(event, ExecutionEvent::MicroReflection { .. }) {
                    let timestamp_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis();
                    buf.push(crate::execution_manager::CognitiveTraceEntry {
                        timestamp_ms,
                        sop_id: sop_id_clone.clone(),
                        event: event.clone(),
                    });
                }
            }
            if let Some(ref tx) = user_event_tx {
                let _ = tx.send(event);
            }
        }
    });
}
