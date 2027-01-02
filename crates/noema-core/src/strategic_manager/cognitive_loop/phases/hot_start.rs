//! 热启动阶段：检索历史经验图谱作为认知循环起点。

use std::sync::Arc;

use tokio::sync::mpsc;

use noema_sop_model::{CognitiveEvent, SOPGraph};

use super::super::super::StrategicManager;

impl StrategicManager {
    /// 热启动阶段：从多模态经验库中检索相关历史图谱，
    /// 作为认知循环的起始点。
    pub(in crate::strategic_manager::cognitive_loop) async fn hot_start_phase(
        &self,
        sop_graph: &Arc<SOPGraph>,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
    ) -> (Arc<SOPGraph>, bool) {
        let mut current_ref = Arc::clone(sop_graph);
        let mut hot_start_active = false;

        if let Some(goal) = goal_text {
            // 1. 视觉嵌入检索
            let visual_embedding = None;
            if let Some(ref _v_manager) = self.visual_manager {
                // 在真实系统中，我们会从执行器/操作系统捕获当前截图。
                // 目前我们用基于目标派生的确定性视觉状态来模拟，
                // 使不同目标映射到不同的状态。
                // 暂时注释掉视觉管理器调用，修复未定义方法错误
                // let dummy_image = noema_visual::simulated_visual_state(goal);
                // if let Ok(emb) = v_manager.get_embedding(&dummy_image).await {
                //     visual_embedding = Some(emb);
                // }
            }

            let query = noema_types::experience::ExperienceQuery {
                query_text: goal.to_string(),
                context_hash: format!("{:x}", md5::compute(goal)),
                project_id: project_id.map(|s| s.to_string()),
                action_id: None,
                visual_embedding,
                limit: 5,
            };

            // 直接进行多模态经验检索（此前这里还会调用一次
            // `knowledge_manager.find_best_asset` 并丢弃返回值：结果从未被使用，
            // 却会在知识图谱非空时发起一次无意义的 LLM 请求）。
            if let Ok(exps) = self.experience_bank.query_similar(query).await {
                if let Some(best_exp) = exps.into_iter().min_by(|a, b| {
                    a.deviation_score
                        .partial_cmp(&b.deviation_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                }) {
                    tracing::info!(goal = %goal, asset_id = %best_exp.action_id, "Multi-modal hot-start match found!");
                    if let Ok(graph) = self
                        .execution_manager
                        .load_sop(
                            &best_exp.action_id,
                            best_exp.project_id.as_deref().unwrap_or("default"),
                        )
                        .await
                    {
                        current_ref = graph;
                        hot_start_active = true;
                    }
                }
            }

            if let Some(ref tx) = stream_tx {
                let _ = tx.send(CognitiveEvent::HotStart {
                    asset_id: "multi-modal-bank".into(),
                    confidence: 1.0,
                });
            }

            // 自编程事件通道在真正触发 resolve_gap 时绑定（见下方 gap 分支）；
            // 这里不持有 sender 克隆，否则认知事件流在运行结束后永不关闭。
            // -----------------------
        }
        // -----------------------

        (current_ref, hot_start_active)
    }
}
