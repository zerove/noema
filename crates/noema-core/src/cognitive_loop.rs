//! 认知执行入口（兼容薄层）— 将 `NoemaKernel` 的认知执行委托给战略层编排器。
//!
//! 本模块**不是**认知循环算法本体；它只做桥接：
//! - 对外保持 `NoemaKernel::execute_with_cognition*` 入口稳定；
//! - 实际循环编排在 [`crate::strategic_manager::cognitive_loop`]（`CognitiveEngine` 实现）；
//! - 自适应深度/异常检测等控制组件在 [`crate::cognitive_loop_v2`]。
//!
//! 新增循环阶段/编排逻辑时，请落在 `strategic_manager::cognitive_loop`；
//! 新增控制信号/检测器时，请落在 `cognitive_loop_v2`（或按职责重命名后的模块）。

use std::sync::Arc;
use tokio::sync::mpsc;

use crate::{CoreError, ExecutionContext, ExecutionEvent, NodeOutput, NoemaKernel, SOPGraph};

// ---------------------------------------------------------------------------
// NoemaKernel — 认知循环委托
// ---------------------------------------------------------------------------

impl NoemaKernel {
    /// 以递归认知反馈执行 SOP 图谱。
    /// 委托给 StrategicManager 执行。
    pub async fn execute_with_cognition(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        stream_tx: Option<mpsc::UnboundedSender<noema_sop_model::CognitiveEvent>>,
    ) -> Result<
        (
            NodeOutput,
            crate::strategic_manager::CognitiveReport,
            Option<Arc<SOPGraph>>,
        ),
        CoreError,
    > {
        let goal_text = self
            .roadmap_manager
            .get_goal_description(project_id.unwrap_or("default"), sop_id)
            .await
            .ok()
            .flatten();

        self.execute_with_cognition_resolved(
            sop_graph,
            sop_id,
            goal_text.as_deref(),
            project_id,
            initial_ctx,
            event_tx,
            stream_tx,
            None,
        )
        .await
    }

    /// 以已解析好的 `goal_text` 执行认知循环（`None` 时由循环按 `sop_id` 回退），
    /// 并可选携带 prepare 阶段产生的逻辑仿真结果用于 iteration 0 去重。
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn execute_with_cognition_resolved(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        stream_tx: Option<mpsc::UnboundedSender<noema_sop_model::CognitiveEvent>>,
        prepared_logic: Option<crate::strategic_manager::PreparedLogicalSimulation>,
    ) -> Result<
        (
            NodeOutput,
            crate::strategic_manager::CognitiveReport,
            Option<Arc<SOPGraph>>,
        ),
        CoreError,
    > {
        crate::strategic_manager::CognitiveEngine::run_with_prepared_simulation(
            self.strategic_manager.as_ref(),
            sop_graph,
            sop_id,
            goal_text,
            project_id,
            initial_ctx,
            event_tx,
            |sid, event| self.broadcast_event(sid, event),
            stream_tx,
            self.micro_reflector.clone(),
            prepared_logic,
        )
        .await
    }
}
