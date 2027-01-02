//! 工具、经验、技能市场、基准、熔断、插件、混沌、拓扑等运维型 DTO。

use serde::{Deserialize, Serialize};

// --- Tool Execution Types ---
#[derive(Deserialize)]
/// Execute Tool Request.
pub struct ExecuteToolRequest {
    pub tool_id: String,
    pub args_json: String,
    pub fuel_limit: Option<u64>,
}

#[derive(Serialize)]
/// Execute Tool Response.
pub struct ExecuteToolResponse {
    pub status: String,
    pub result_json: String,
}

// --- Cognitive Delegation Types ---
#[derive(Deserialize)]
/// Delegate Cognitive Task Request.
pub struct DelegateCognitiveTaskRequest {
    pub goal: String,
    pub context: String,
    /// Optional project ID (default: "default"). Can be overridden by `x-project-id` header.
    pub project_id: Option<String>,
}

#[derive(Serialize)]
pub struct DelegateCognitiveTaskResponse {
    pub success: bool,
    pub error: String,
    pub plan_json: String,
}

// --- Feedback Types ---
#[derive(Deserialize)]
/// Submit Feedback Request.
pub struct SubmitFeedbackRequest {
    pub feedback_json: String,
    /// Optional project ID (default: "default"). Can be overridden by `x-project-id` header.
    pub project_id: Option<String>,
}

#[derive(Serialize)]
pub struct SubmitFeedbackResponse {
    pub success: bool,
    pub error: String,
    pub evolution_json: String,
}

// --- Experience Capture Types ---
#[derive(Deserialize)]
/// Capture Experience Request.
pub struct CaptureExperienceRequest {
    pub plan_id: String,
    pub plan_json: String,
    /// Optional project ID (default: "default"). Can be overridden by `x-project-id` header.
    pub project_id: Option<String>,
}

#[derive(Serialize)]
pub struct CaptureExperienceResponse {
    pub success: bool,
    pub error: String,
}

// --- Experience Sharing Types (multi-workspace knowledge transfer) ---
#[derive(Deserialize)]
/// Share Experience Request.
pub struct ShareExperienceRequest {
    /// Storage key of the experience, e.g. "exp:1700000000".
    pub exp_key: String,
    /// Target project for unshare; ignored when sharing.
    pub project_id: Option<String>,
}

#[derive(Serialize)]
pub struct ShareExperienceResponse {
    pub success: bool,
    pub error: String,
}

#[derive(Serialize)]
/// Shared Experiences Response.
pub struct SharedExperiencesResponse {
    pub experiences: Vec<noema_types::experience::ExperienceTuple>,
}

// --- Skill Detail Types ---
#[derive(Serialize)]
/// Skill Detail Response.
pub struct SkillDetailResponse {
    pub found: bool,
    pub skill: Option<noema_sop_model::skill::SkillMetadata>,
}

// --- Skill Market / Peer Registry Types ---
#[derive(Deserialize)]
/// Publish Skill Request.
pub struct PublishSkillRequest {
    /// Remote registry base URL, e.g. "https://registry.noema.ai".
    pub registry_url: String,
    /// ID of the locally installed skill to publish.
    pub skill_id: String,
}

#[derive(Serialize)]
pub struct PublishSkillResponse {
    pub success: bool,
    pub entry: Option<noema_mem::skill_market::SkillRegistryEntry>,
    pub error: String,
}

#[derive(Serialize)]
/// Skill Search Response.
pub struct SkillSearchResponse {
    pub results: Vec<noema_mem::skill_market::SkillRegistryEntry>,
}

/// Response for the peer protocol used by other Noema instances.
#[derive(Serialize)]
pub struct PeerSkillListResponse {
    pub skills: Vec<noema_sop_model::skill::SkillMetadata>,
}

#[derive(Deserialize)]
/// Search Skills Request.
pub struct SearchSkillsRequest {
    pub q: String,
}

// --- Benchmark Types ---
#[derive(Serialize)]
/// Benchmark Entry.
pub struct BenchmarkEntry {
    pub name: String,
    pub duration_secs: f64,
    pub timestamp: u64,
    pub success: bool,
    pub metrics_json: String,
}

#[derive(Deserialize)]
/// List Benchmarks Request.
pub struct ListBenchmarksRequest {
    pub name_filter: Option<String>,
}

#[derive(Serialize)]
/// List Benchmarks Response.
pub struct ListBenchmarksResponse {
    pub benchmarks: Vec<BenchmarkEntry>,
}

// --- Circuit Breaker Types ---
#[derive(Serialize)]
/// Breaker Status.
pub struct BreakerStatus {
    pub model_name: String,
    pub state: String,
    pub failure_count: u32,
    pub success_count: u32,
}

#[derive(Deserialize)]
/// Breaker Metrics Request.
pub struct BreakerMetricsRequest {
    pub model_name: Option<String>,
}

#[derive(Serialize)]
/// Breaker Metrics Response.
pub struct BreakerMetricsResponse {
    pub breakers: Vec<BreakerStatus>,
}

// --- Learning Insights Types ---
#[derive(Deserialize)]
/// Learning Insights Request.
pub struct LearningInsightsRequest {
    pub strategy_filter: Option<String>,
}

#[derive(Serialize)]
/// Strategy Insight.
pub struct StrategyInsight {
    pub strategy: String,
    pub total_uses: u64,
    pub successes: u64,
    pub failures: u64,
    pub avg_duration_secs: f64,
    pub success_rate: f64,
}

#[derive(Serialize)]
/// Learning Insights Response.
pub struct LearningInsightsResponse {
    pub total_samples: u64,
    pub overall_success_rate: f64,
    pub strategies: Vec<StrategyInsight>,
}

// --- Plugin Types ---
#[derive(Serialize)]
/// Plugin Descriptor.
pub struct PluginDescriptor {
    pub name: String,
    pub version: String,
    pub wasm_path: String,
    pub tool_id: String,
    pub fuel_limit: u64,
    pub checksum: String,
}

#[derive(Deserialize)]
/// Load Plugin Request.
pub struct LoadPluginRequest {
    pub name: String,
    pub version: String,
    pub wasm_path: String,
    pub tool_id: String,
    pub fuel_limit: Option<u64>,
}

#[derive(Serialize)]
/// Load Plugin Response.
pub struct LoadPluginResponse {
    pub success: bool,
    pub error: String,
}

#[derive(Deserialize)]
/// Unload Plugin Request.
pub struct UnloadPluginRequest {
    pub name: String,
}

#[derive(Serialize)]
/// Unload Plugin Response.
pub struct UnloadPluginResponse {
    pub success: bool,
    pub error: String,
}

// --- JCode Call Types ---
#[derive(Deserialize)]
/// Call Jcode Request.
pub struct CallJcodeRequest {
    pub task_id: String,
    pub goal: String,
    pub context_json: String,
}

#[derive(Serialize)]
/// Call Jcode Response.
pub struct CallJcodeResponse {
    pub success: bool,
    pub result: String,
    pub error: String,
}

// --- Chaos Types ---
#[derive(Deserialize)]
/// Chaos Start Request.
pub struct ChaosStartRequest {
    pub name: String,
    pub fault_types: Vec<String>,
    pub fault_probability: f64,
    pub duration_seconds: u64,
    pub target_operations: Vec<String>,
}

#[derive(Serialize)]
/// Chaos Start Response.
pub struct ChaosStartResponse {
    pub success: bool,
    pub experiment_id: String,
    pub error: String,
}

#[derive(Deserialize)]
/// Chaos Stop Request.
pub struct ChaosStopRequest {
    pub experiment_id: String,
}

#[derive(Serialize)]
/// Chaos Experiment Result.
pub struct ChaosExperimentResult {
    pub name: String,
    pub operations_attempted: u64,
    pub operations_succeeded: u64,
    pub operations_failed: u64,
    pub faults_injected: u64,
    pub success_rate: f64,
}

#[derive(Serialize)]
/// Chaos Stop Response.
pub struct ChaosStopResponse {
    pub success: bool,
    pub result: ChaosExperimentResult,
    pub error: String,
}

#[derive(Deserialize)]
/// Chaos Status Request.
pub struct ChaosStatusRequest {
    pub experiment_id: String,
}

#[derive(Serialize)]
/// Chaos Status Response.
pub struct ChaosStatusResponse {
    pub running: bool,
    pub result: ChaosExperimentResult,
}

// --- Anomaly Types ---
#[derive(Serialize)]
/// Anomaly Report.
pub struct AnomalyReport {
    pub node_name: String,
    pub severity: String,
    pub metric: String,
    pub observed: f64,
    pub expected: f64,
    pub description: String,
    pub timestamp: u64,
}

#[derive(Deserialize)]
/// Anomaly Request.
pub struct AnomalyRequest {
    pub sop_id: String,
}

// --- Topology Visualization Types ---
/// 单个拓扑节点（供 TUI 拓扑视图消费）。
#[derive(Serialize)]
pub struct TopologyNodeResponse {
    pub id: String,
    pub name: String,
    pub status: String,
    pub role: String,
    pub children: Vec<String>,
}

/// 拓扑列表响应。
#[derive(Serialize)]
pub struct TopologyListResponse {
    pub nodes: Vec<TopologyNodeResponse>,
    pub updated_at: u64,
}

// --- Delete Workspace ---
#[derive(Deserialize)]
/// Delete Workspace Request.
pub struct DeleteWorkspaceRequest {
    pub workspace_id: String,
}

#[derive(Serialize)]
/// Delete Workspace Response.
pub struct DeleteWorkspaceResponse {
    pub success: bool,
    pub error: String,
}
