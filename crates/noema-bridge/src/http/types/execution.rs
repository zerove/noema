//! 执行 / 团队 / 工作区 / 认知追踪相关 DTO。

use async_trait::async_trait;
use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

// ── Response / Request Types ───────────────────────────────────────────────

#[derive(Serialize)]
/// Health Response.
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

// --- Goal Execution Types ---

#[derive(Serialize)]
/// Trace Event Detail.
pub struct TraceEventDetail {
    pub node_id: String,
    pub status: String,
    pub output: Option<String>,
    pub fuel_consumed: i64,
    pub duration_ms: i64,
}

#[derive(Serialize)]
/// Goal Trace Response.
pub struct GoalTraceResponse {
    pub sop_id: String,
    pub events: Vec<TraceEventDetail>,
}

#[derive(Serialize)]
/// Goal Status Response.
pub struct GoalStatusResponse {
    pub status: String,
    pub current_node: Option<String>,
    pub progress: f32,
    pub thought_logs: Vec<String>,
    pub last_updated: u64,
}

#[derive(Serialize, Deserialize)]
/// Goal Execute Request.
pub struct GoalExecuteRequest {
    pub goal: String,
    pub sop_id: String,
    pub project_id: Option<String>,
    pub event_tx: Option<bool>,
}

#[derive(Serialize)]
/// Goal Execute Response.
pub struct GoalExecuteResponse {
    pub output: noema_sop_model::NodeOutput,
    pub report: String,
}

#[derive(Serialize, Deserialize)]
/// Composite Execute Request.
pub struct CompositeExecuteRequest {
    pub goals: Vec<String>,
    pub project_id: Option<String>,
    pub event_tx: Option<bool>,
}

#[derive(Serialize)]
/// Composite Execute Response.
pub struct CompositeExecuteResponse {
    pub results: std::collections::HashMap<String, noema_sop_model::NodeOutput>,
    pub execution_order: Vec<String>,
    /// 本次复合执行在 SSE 中的事件归属标识（`composite-<uuid>`）。
    ///
    /// 复合执行没有单一 sop_id，客户端据此用
    /// `/api/events?sop_id=<本字段值>` 订阅本次执行的实时事件。
    /// 新增字段对既有客户端是兼容的（反序列化不受影响）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sse_sop_id: Option<String>,
}

// --- Team Execution Types ---

/// Team 执行请求（显式计划；bridge 侧 planner LLM 未接线时由客户端提供 DAG）。
#[derive(Debug, Deserialize)]
pub struct TeamExecuteRequest {
    /// 待执行的团队计划（任务 DAG）。
    pub plan: noema_tools_agent::team::TeamPlan,
    /// 项目归属；缺省时回退工作区上下文/`default`。
    pub project_id: Option<String>,
    /// 是否把执行事件转发到 SSE（`None`/`true` 转发，`false` 关闭）。
    pub event_tx: Option<bool>,
    /// 工作区影响自动定向重跑轮次（`0`/缺省关闭）。
    pub impact_retry_rounds: Option<usize>,
    /// 工作区影响策略：`observe` / `record_affected` / `fail_affected_pending`
    /// （其它值返回 400）。缺省：`impact_retry_rounds > 0` 时为
    /// `fail_affected_pending`，否则为 `record_affected`。
    pub impact_policy: Option<String>,
    /// 按失败根因自动定向重跑轮次（M2.1；`0`/缺省关闭）。
    /// 可重试：工作区影响/超时/瞬时/未知；确定性失败不重试。
    /// 与 `impact_retry_rounds` 同时 > 0 时本字段优先。
    pub recovery_retry_rounds: Option<usize>,
    /// LLM 驱动的失败诊断 → 补救任务 → 定向重试轮次（M2.1 修复闭环；`0`/缺省关闭）。
    /// 需要 Bridge 装配 planner LLM；无 LLM 或补救任务为空时安全退化为普通执行。
    /// 与 `recovery_retry_rounds`/`impact_retry_rounds` 同时 > 0 时本字段优先。
    pub llm_remediation_rounds: Option<usize>,
}

/// Team 执行响应。
#[derive(Debug, Serialize)]
pub struct TeamExecuteResponse {
    pub goal_id: String,
    pub success: bool,
    pub report: noema_tools_agent::team::TeamReport,
    /// 本次执行的 SSE 过滤建议（`GET /api/events?goal_id=...&project_id=...`）。
    pub sse_filter: TeamSseFilter,
}

/// 团队执行对应的 SSE 订阅维度。
#[derive(Debug, Serialize)]
pub struct TeamSseFilter {
    pub goal_id: String,
    pub project_id: String,
}

// --- Skill Registry Types ---

#[derive(Serialize)]
/// Remote Skill Entry.
pub struct RemoteSkillEntry {
    pub id: String,
    pub metadata: noema_sop_model::skill::SkillMetadata,
}

#[derive(Deserialize)]
/// Install Skill Request.
pub struct InstallSkillRequest {
    pub skill_id: String,
}

#[derive(Clone, Debug)]
/// Workspace Context.
pub struct WorkspaceContext {
    pub project_id: Option<String>,
}

#[async_trait]
impl<S> FromRequestParts<S> for WorkspaceContext
where
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let header_value = parts.headers.get("X-Noema-Workspace-Id").and_then(|v| v.to_str().ok());

        Ok(WorkspaceContext {
            project_id: header_value.map(|s| s.to_string()),
        })
    }
}

#[derive(Deserialize)]
/// Switch Workspace Request.
pub struct SwitchWorkspaceRequest {
    pub id: String,
}

#[derive(Deserialize)]
/// Create Workspace Request.
pub struct CreateWorkspaceRequest {
    pub name: String,
    pub project_id: String,
    pub root_dir: String,
}

// --- SOP Management Types ---
#[derive(Serialize, Deserialize)]
/// Sop Save Request.
pub struct SopSaveRequest {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub config: noema_sop_model::graph::SOPGraphConfig,
}

#[derive(Serialize)]
/// Sop Detail Response.
pub struct SopDetailResponse {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub config: noema_sop_model::graph::SOPGraphConfig,
}

// --- Cognitive Map Types ---

#[derive(Serialize)]
/// Cog Map Response.
pub struct CogMapResponse {
    pub map: Option<noema_types::CogMap>,
    pub status: String,
}

// --- Cognitive Trace (Explainability) Types ---

#[derive(Deserialize)]
/// Cognitive Trace Query.
pub struct CognitiveTraceQuery {
    /// 最多返回多少条最近决策（默认 100，上限 200）。
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct CognitiveTraceHistoryQuery {
    /// 按 SOP 过滤（可选，缺省返回全部）。
    pub sop_id: Option<String>,
    /// 最多返回多少条（默认 100，上限 1000）。
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct CognitiveTraceSummaryQuery {
    /// 按 SOP 过滤（可选，缺省聚合全部）。
    pub sop_id: Option<String>,
    /// 参与聚合的记录数上限（默认 1000）。
    pub limit: Option<usize>,
}

#[derive(Serialize)]
pub struct CognitiveTraceResponse {
    /// 最近的认知决策链，新→旧排序。
    pub entries: Vec<noema_core::execution_manager::CognitiveTraceEntry>,
}
#[derive(Serialize, Deserialize)]
pub struct ExperienceQueryRequest {
    pub query_text: String,
    pub action_id: Option<String>,
    pub limit: Option<usize>,
    pub project_id: Option<String>,
}

#[derive(Serialize)]
/// Experience Similar Response.
pub struct ExperienceSimilarResponse {
    pub experiences: Vec<noema_types::experience::ExperienceTuple>,
}
