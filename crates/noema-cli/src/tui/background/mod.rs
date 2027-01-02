use crate::bridge::SopInfo;
use crate::tui::app::{RemoteSkillEntry, WorkspaceEntry};

mod types;
pub use types::*;

mod dev;
mod health;
mod skills;
mod sops;
mod traces;
mod workspaces;

pub use dev::*;
pub use health::*;
pub use skills::*;
pub use sops::*;
pub use traces::*;
pub use workspaces::*;

mod health_parse;
mod team_sse;
mod topology;

pub(crate) use health_parse::{parse_cognitive_stage_metrics_response, parse_health_deep_response};
#[cfg(test)]
pub(crate) use team_sse::parse_team_sse_data;
pub use team_sse::spawn_team_event_stream;
pub use topology::spawn_fetch_topology;

#[derive(Debug)]
/// Bg Op.
pub enum BgOp {
    SopsListed {
        count: usize,
        sops: Vec<SopInfo>,
    },
    SopsFailed(String),
    SopExecuted {
        sop_id: String,
        result: String,
    },
    SopExecuteFailed {
        sop_id: String,
        error: String,
    },
    SopTraceFetched {
        sop_id: String,
        trace: Vec<SopTraceEvent>,
    },
    SopTraceFailed(String),
    /// 认知决策链（可解释性）拉取结果。
    CognitiveTraceFetched {
        rows: Vec<CognitiveTraceRow>,
        stage_metrics: Vec<CognitiveStageMetricRow>,
    },
    /// 认知决策历史（SQL 持久化）拉取结果。
    CognitiveTraceHistoryFetched {
        rows: Vec<CognitiveTraceRow>,
        stage_metrics: Vec<CognitiveStageMetricRow>,
    },
    /// 认知决策健康摘要（跨会话聚合）拉取结果。
    CognitiveSummaryFetched {
        summary: CognitiveSummaryRow,
        stage_metrics: Vec<CognitiveStageMetricRow>,
    },
    CognitiveSummaryFailed(String),
    CognitiveTraceFailed(String),
    /// 仪表盘异常明细（REST `/api/anomaly`）拉取结果。
    AnomalyReportFetched {
        rows: Vec<AnomalyRow>,
    },
    AnomalyReportFailed(String),
    /// 来自 bridge SSE 的并行冲突事件。
    TeamConflictDetected(TeamConflictRow),
    /// 来自 bridge SSE 的工作区影响事件。
    TeamWorkspaceImpact(TeamImpactRow),
    /// 来自 bridge SSE 的团队任务状态更新（started/completed）。
    TeamTaskUpdated(TeamTaskRow),
    /// 来自 bridge SSE 的团队通用事件日志。
    TeamEventLogged(TeamEventRow),
    TopologyFetched {
        nodes: Vec<crate::tui::topology::TopologyNode>,
    },
    TopologyFailed(String),
    RoadmapFetched {
        projection: String,
        bottlenecks: String,
    },
    RoadmapFailed(String),
    BridgeCmd {
        entries: Vec<super::LogEntry>,
    },
    SessionUpdated {
        session_id: String,
        errors: Vec<super::LogEntry>,
    },
    TodoUpdated,
    DevResult {
        goal: String,
        report: String,
        success: bool,
    },
    /// 开发 Agent 等待用户审批的工具调用（T2.1 MVP）。
    DevAsk {
        tool_id: String,
    },
    SkillsAvailable {
        skills: Vec<RemoteSkillEntry>,
    },
    SkillsInstalled {
        skills: Vec<RemoteSkillEntry>,
    },
    SkillOpResult {
        success: bool,
        message: String,
    },
    WorkspacesListed {
        workspaces: Vec<WorkspaceEntry>,
    },
    WorkspaceSwitched {
        id: String,
    },
    WorkspaceOpResult {
        success: bool,
        message: String,
    },
    /// 删除工作区的结果。
    WorkspaceDeleted {
        id: String,
    },
    /// 来自桥接的通用操作状态更新（例如 anomaly_detector、chaos_engine）。
    OpUpdate {
        op_id: String,
        status: String,
        result: String,
    },
    /// bridge `/health/deep` 拉取结果。
    HealthDeepFetched {
        /// 整体 ok 标志（与 HTTP 200/207 一致）
        all_ok: bool,
        /// 组件级状态 map
        components: serde_json::Map<String, serde_json::Value>,
        /// 原始 JSON（便于渲染全部字段）
        raw: serde_json::Value,
        /// 认知阶段成本快照（可选，接口不存在时为空）
        stage_metrics: Vec<CognitiveStageMetricRow>,
        /// 共享 HTTP 客户端运行时统计（可选，接口不存在时为 None）
        http_client_stats: Option<HttpClientStatsRow>,
    },
    HealthDeepFailed(String),
}

#[cfg(test)]
mod tests;
