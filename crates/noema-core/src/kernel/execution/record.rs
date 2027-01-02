//! `execute_and_record`：目标执行、路线图结果与经验记录。

use tokio::sync::mpsc;

use crate::*;

impl NoemaKernel {
    #[allow(clippy::too_many_arguments)]
    /// Execute and record.
    pub async fn execute_and_record(
        &self,

        goal: &str,

        sop_id: &str,

        project_id: &str,

        milestone_id: &str,

        phase_id: &str,

        goal_id: &str,

        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
    ) -> Result<(NodeOutput, String, Option<noema_roadmap::RoadmapHealth>), CoreError> {
        let start = std::time::Instant::now();

        // P2-2：改走结构化路径，用 CognitiveReport.final_deviation 记录
        // 真实偏差，取代对展示串的关键词猜测（旧逻辑恒为 None 或 0.5）。
        let result =
            self.execute_goal_with_context_structured(goal, sop_id, project_id, event_tx).await;

        let (success, deviation, error) = match &result {
            Ok((_output, _report_str, structured)) => {
                (true, Some(structured.final_deviation.clamp(0.0, 1.0)), None)
            },

            Err(e) => (false, None, Some(e.to_string())),
        };

        let elapsed = start.elapsed();

        // P2-1：timestamp 必须是墙钟时间；elapsed 只进 duration_secs。
        let wall_now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let outcome = noema_roadmap::ExecutionOutcome {
            goal_id: goal_id.to_string(),

            project_id: project_id.to_string(),

            milestone_id: milestone_id.to_string(),

            phase_id: phase_id.to_string(),

            success,

            deviation_score: deviation,

            error,

            timestamp: wall_now,

            actual_cost: 0.0, // actual cost tracking TBD at this layer

            duration_secs: elapsed.as_secs_f64(),
        };

        if let Err(e) = self.roadmap_manager.record_outcome(&outcome).await {
            tracing::warn!(
                project_id,
                goal_id,
                error = %e,
                "Failed to persist execution outcome; health evaluation will use stale data"
            );
        }

        // 记录结构化经验用于蒙特卡洛偏置
        let experience = noema_types::experience::ExperienceTuple {
            context_text: goal.to_string(),
            context_hash: format!("{:x}", md5::compute(goal)),
            action_id: sop_id.to_string(),
            project_id: Some(project_id.to_string()),
            outcome_success: success,
            deviation_score: deviation.unwrap_or(0.0),
            cost: 0, // Actual cost tracking TBD
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            embedding: None,
            visual_embedding: None,
            insight: None,
            version: 0,
            vector_clock: std::collections::BTreeMap::new(),
        };

        // 成功后捕获视觉经验
        if success {
            if let Some(ref _v_manager) = self.strategic_manager.visual_manager {
                // 在真实系统中，我们会捕获当前截图。
                // 目前我们用基于目标派生的确定性视觉状态来模拟，
                // 使不同目标映射到不同的状态。
                // 暂时注释掉视觉管理器调用，修复未定义方法错误
                // let dummy_image = noema_visual::simulated_visual_state(goal);
                // if let Ok(vis_emb) = v_manager.get_embedding(&dummy_image).await {
                //     experience.visual_embedding = Some(vis_emb);
                // }
            }
        }

        if let Err(e) = self.experience_bank.record(experience).await {
            tracing::warn!(project_id, error = %e, "Failed to record experience");
        }

        if !success {
            let health = self.roadmap_manager.apply_blocking(project_id).await.ok();

            return result.map(|(o, r, _structured)| (o, r, health));
        }

        let health = self.roadmap_manager.evaluate_health(project_id).await.ok();

        // 自动触发战略反思，分析路线图轨迹并提出转向建议。

        self.strategic_reflect(project_id).await;

        result.map(|(o, r, _structured)| (o, r, health))
    }
}
