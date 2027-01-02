//! 认知循环引擎接口（`CognitiveEngine`）与准备阶段逻辑仿真结果。

use std::sync::Arc;

use tokio::sync::mpsc;

use noema_sop_model::CognitiveEvent;
use noema_sop_model::SOPGraph;

use crate::{CoreError, ExecutionContext, ExecutionEvent, NodeOutput};

use super::super::{CognitiveReport, StrategicManager};

/// 认知循环引擎（deepening seam）。
///
/// 把「预测 → 执行 → 反思 → 演进」的循环主体收敛为一个可替换的执行引擎
/// 接口；[`StrategicManager`] 作为 adapter 实现本 trait，而调用方（
/// `NoemaKernel`）只依赖 trait，便于未来以第二个 adapter 替换而不改调用方。
#[async_trait::async_trait]
pub trait CognitiveEngine: Send + Sync {
    /// Run the full cognitive loop: predict → execute → reflect → evolve.
    #[allow(clippy::too_many_arguments)]
    async fn run<F>(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: F,
        stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError>
    where
        F: Fn(&str, ExecutionEvent) + Send + Sync;

    /// 与 [`Self::run`] 相同，但额外携带准备阶段对最终 SOP 图执行过的白盒
    /// 逻辑仿真结果。实现可在输入完全一致时复用该结果、跳过重复审计；
    /// 默认实现忽略提示并回退到 [`Self::run`]（语义等价，只是少一次去重）。
    #[allow(clippy::too_many_arguments)]
    async fn run_with_prepared_simulation<F>(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: F,
        stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
        _prepared_logic: Option<PreparedLogicalSimulation>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError>
    where
        F: Fn(&str, ExecutionEvent) + Send + Sync,
    {
        self.run(
            sop_graph,
            sop_id,
            goal_text,
            project_id,
            initial_ctx,
            event_tx,
            broadcast_fn,
            stream_tx,
            micro_reflector,
        )
        .await
    }
}

/// 准备阶段对最终 SOP 图执行过的白盒逻辑仿真结果。
///
/// `prepare_goal_execution` 在返回最终图之前已经调用过
/// [`LogicalSimulator::simulate_logic`](noema_intel::simulation::LogicalSimulator::simulate_logic)。
/// 认知循环 iteration 0 的 predict 阶段若面对完全相同的输入（同一张图、
/// 同一 `sop_id`、同一 `goal_text`，且热启动没有替换图），可直接复用该结果，
/// 避免对同一输入重复审计；图被替换、经过演进、进入后续迭代或目标文本不
/// 一致时必须重新仿真。
#[derive(Clone)]
pub struct PreparedLogicalSimulation {
    graph: Arc<SOPGraph>,
    sop_id: String,
    goal_text: String,
    result: noema_intel::simulation::LogicalSimulationResult,
}

impl PreparedLogicalSimulation {
    pub(crate) fn new(
        graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: &str,
        result: noema_intel::simulation::LogicalSimulationResult,
    ) -> Self {
        Self {
            graph,
            sop_id: sop_id.to_string(),
            goal_text: goal_text.to_string(),
            result,
        }
    }

    /// 仅当输入与准备阶段仿真时完全一致才返回 true。
    pub(crate) fn matches(
        &self,
        graph: &Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
    ) -> bool {
        Arc::ptr_eq(&self.graph, graph)
            && self.sop_id == sop_id
            && goal_text == Some(self.goal_text.as_str())
    }

    pub(crate) fn result(&self) -> &noema_intel::simulation::LogicalSimulationResult {
        &self.result
    }
}

#[async_trait::async_trait]
impl CognitiveEngine for StrategicManager {
    #[allow(clippy::too_many_arguments)]
    async fn run<F>(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: F,
        stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError>
    where
        F: Fn(&str, ExecutionEvent) + Send + Sync,
    {
        self.run_cognitive_loop(
            sop_graph,
            sop_id,
            goal_text,
            project_id,
            initial_ctx,
            event_tx,
            broadcast_fn,
            stream_tx,
            micro_reflector,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_with_prepared_simulation<F>(
        &self,
        sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        initial_ctx: Option<Arc<ExecutionContext>>,
        event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        broadcast_fn: F,
        stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
        prepared_logic: Option<PreparedLogicalSimulation>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError>
    where
        F: Fn(&str, ExecutionEvent) + Send + Sync,
    {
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
            prepared_logic,
        )
        .await
    }
}
