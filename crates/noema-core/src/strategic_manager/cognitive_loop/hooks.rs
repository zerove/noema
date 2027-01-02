//! 认知循环迭代内的副作用钩子：工具缺口自编程与战略转移提案提交。
//!
//! 从 `run_cognitive_loop_with_prepared` 提取，保持主循环编排可读。

use std::sync::Arc;

use tokio::sync::mpsc;

use noema_intel::reflect::ReflectionReport;
use noema_sop_model::{CognitiveEvent, SOPGraph};

use super::super::StrategicManager;

impl StrategicManager {
    /// 检测工具能力缺口；命中时广播 `ToolGapDetected` 并启动自编程循环。
    pub(super) async fn detect_tool_gap_and_self_program(
        &self,
        reflection: &ReflectionReport,
        current_ref: &Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
    ) {
        let Ok(Some(gap)) = self
            .gap_analyzer
            .detect_gap(reflection, current_ref, goal_text.unwrap_or(sop_id))
            .await
        else {
            return;
        };

        tracing::warn!(
            gap_id = %gap.gap_id,
            "Tool gap detected! Capability missing: {}",
            gap.required_capability
        );

        if let Some(tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::ToolGapDetected {
                gap: serde_json::to_value(&gap).unwrap_or_default(),
            });
        }

        // --- 触发自编程循环 ---
        let sp_manager = Arc::clone(&self.sp_manager);
        // 仅在实际启动自编程时绑定事件通道，并由守卫在任务结束时解除绑定，
        // 避免长期持有 sender 克隆导致认知事件流不关闭。
        let event_binding = stream_tx.as_ref().map(|tx| sp_manager.bind_event_sender(tx.clone()));
        // 自编程循环会发起 LLM 调用（生成工具/技能），需继承执行作用域
        // 才能从 token 用量上归因到本次执行。
        noema_llm_traits::usage_scope::spawn_in_scope(async move {
            let _event_binding = event_binding;
            if let Err(e) = sp_manager.resolve_gap(gap).await {
                tracing::error!("Self-programming loop failed: {e}");
            }
        });
    }

    /// 分析语义失败簇，并向路线图提交战略转移提案（失败可见地上报）。
    pub(super) async fn maybe_submit_strategic_shift(
        &self,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
    ) {
        let Ok(Some(cluster)) = self
            .pattern_analyzer
            .analyze_failure_clusters(
                self.experience_bank.as_ref(),
                goal_text.unwrap_or(sop_id),
                project_id,
            )
            .await
        else {
            return;
        };

        if let Some(tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::StrategicShift {
                analysis: serde_json::json!({
                    "cluster": cluster.goal_cluster,
                    "mode": cluster.common_failure_mode,
                    "count": cluster.evidence_count,
                    "suggestion": cluster.suggested_shift
                }),
            });
        }

        // 作为战略提案正式提交给路线图
        match self
            .roadmap_manager
            .submit_strategic_shift(
                project_id.unwrap_or("default"),
                &cluster.common_failure_mode,
                cluster.evidence_count,
                &cluster.suggested_shift,
            )
            .await
        {
            Ok(()) => tracing::warn!(
                cluster = %cluster.goal_cluster,
                mode = %cluster.common_failure_mode,
                "Strategic failure cluster detected! Proposal submitted: {}",
                cluster.suggested_shift
            ),
            // 提案没落库必须可见：此前用 `let _ = ...` 吞掉错误，
            // 日志仍然宣称 “Proposal submitted”，运维完全无法发现
            // 人在回路（human-in-the-loop）的入口已经失效。
            Err(e) => {
                tracing::error!(
                    cluster = %cluster.goal_cluster,
                    mode = %cluster.common_failure_mode,
                    error = %e,
                    "Failed to submit strategic shift proposal"
                );
                if let Some(tx) = stream_tx {
                    let _ = tx.send(CognitiveEvent::CognitiveStep {
                        step: "StrategicShiftSubmitFailed".into(),
                        message: format!(
                            "Proposal for cluster `{}` was not persisted: {e}",
                            cluster.goal_cluster
                        ),
                        metrics: None,
                    });
                }
            },
        }
    }
}
