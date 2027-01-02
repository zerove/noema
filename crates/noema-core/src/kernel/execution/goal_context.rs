//! 带项目上下文的目标执行入口（从 `execution.rs` 拆分）。

use tokio::sync::mpsc;

use crate::{CoreError, ExecutionContext, ExecutionEvent, NodeOutput, NoemaKernel};

impl NoemaKernel {
    /// Execute goal with project context.
    pub async fn execute_goal_with_project_context(
        &self,

        goal: &str,

        sop_id: &str,

        project_id: &str,

        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
    ) -> Result<(NodeOutput, String), CoreError> {
        let ctx_string =
            self.roadmap_manager.synthesize_project_context(project_id).await.map_err(|e| {
                CoreError::Internal(format!("Failed to synthesize project context: {}", e))
            })?;

        let augmented_goal = format!("{}\n\n---\nCurrent project context:\n{}", goal, ctx_string);

        self.execute_goal(&augmented_goal, sop_id, project_id, event_tx, None).await
    }

    /// Execute with project context, returning the structured cognitive
    /// report so callers can persist real metrics instead of parsing
    /// display strings (P2-2).
    pub async fn execute_goal_with_context_structured(
        &self,
        goal: &str,
        sop_id: &str,
        project_id: &str,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
    ) -> Result<
        (
            NodeOutput,
            String,
            crate::strategic_manager::CognitiveReport,
        ),
        CoreError,
    > {
        let ctx_string =
            self.roadmap_manager.synthesize_project_context(project_id).await.map_err(|e| {
                CoreError::Internal(format!("Failed to synthesize project context: {}", e))
            })?;

        let augmented_goal = format!("{}\n\n---\nCurrent project context:\n{}", goal, ctx_string);
        let ctx = ExecutionContext::new();

        let (graph, plan_desc, prepared_logic) =
            self.prepare_goal_execution(&augmented_goal, sop_id, project_id, &ctx).await?;

        let (res, report_obj, _) = self
            .execute_with_cognition_resolved(
                graph,
                sop_id,
                Some(&augmented_goal),
                Some(project_id),
                None,
                event_tx,
                None,
                prepared_logic,
            )
            .await?;

        let report_str = format!(
            "Plan: {} | Report: {} iterations, converged={}",
            plan_desc, report_obj.iterations, report_obj.converged
        );
        let report_str = format!(
            "{report_str}\n\n### Execution Trace\n```mermaid\n{}```",
            report_obj.to_mermaid()
        );

        Ok((res, report_str, report_obj))
    }
}
