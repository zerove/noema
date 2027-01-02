// ── 后台操作类型 ──────────────────────────

#[derive(Debug, Clone, serde::Deserialize)]
/// Sop Trace Event.
pub struct SopTraceEvent {
    pub node_id: String,
    pub status: String,
    pub output: Option<String>,
    pub fuel_consumed: i64,
    pub duration_ms: i64,
}

/// REST 认知追踪条目（与 `noema-core::execution_manager::CognitiveTraceEntry` 对齐）。
#[derive(Debug, Clone, serde::Deserialize)]
pub struct CognitiveTraceRow {
    pub timestamp_ms: u128,
    pub sop_id: String,
    pub event: noema_sop_model::ExecutionEvent,
}

/// REST 异常观测条目（与 `noema-bridge` 的 `/api/anomaly` 响应对齐）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct AnomalyRow {
    pub node_name: String,
    pub severity: String,
    pub metric: String,
    pub observed: f64,
    pub expected: f64,
    pub description: String,
    pub timestamp: u64,
}

/// Bridge SSE `team_conflict_detected` 事件（并行写/读写冲突）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamConflictRow {
    pub goal_id: String,
    pub kind: String,
    pub key: String,
    pub task_ids: Vec<String>,
}

/// Bridge SSE `team_workspace_impact` 事件（工作区变更影响评估）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamImpactRow {
    pub goal_id: String,
    pub batch_index: usize,
    pub changed_paths: Vec<String>,
    pub affected_task_ids: Vec<String>,
}

/// Bridge SSE 团队任务状态（M3.1 并行视图）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamTaskRow {
    pub goal_id: String,
    pub task_id: String,
    pub agent_id: String,
    pub tool_id: String,
    pub status: String,
    pub duration_ms: u64,
    pub error: Option<String>,
}

/// Bridge SSE 团队事件日志行（M3.1 并行视图）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamEventRow {
    pub goal_id: String,
    pub event_type: String,
    pub summary: String,
}

/// REST 认知阶段成本快照（与 `/api/cognitive/stage-metrics` 对齐）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CognitiveStageMetricRow {
    pub stage: String,
    pub count: u64,
    pub duration_seconds_total: f64,
    pub tokens_total: u64,
}

/// REST 共享 HTTP 客户端统计（与 `/api/http-client/stats` 对齐）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct HttpClientStatsRow {
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub requests_total: u64,
    #[serde(default)]
    pub errors_total: u64,
    #[serde(default)]
    pub in_flight: u64,
    #[serde(default)]
    pub shutdowns_total: u64,
    #[serde(default)]
    pub uptime_seconds: u64,
}

/// REST 认知决策健康摘要（与 `noema_sop_model::CognitiveTraceSummary` 对齐）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CognitiveSummaryRow {
    pub total_decisions: u64,
    pub step_count: u64,
    pub reflection_count: u64,
    pub avg_deviation: f64,
    pub avg_confidence: f64,
    pub avg_stability: f64,
    pub avg_info_gain: f64,
    pub total_token_cost: u64,
    pub decision_counts: std::collections::HashMap<String, u64>,
    pub first_timestamp_ms: u128,
    pub last_timestamp_ms: u128,
}
