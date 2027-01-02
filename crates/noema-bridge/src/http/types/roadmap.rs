//! 路线图 / 项目 / 提案相关 DTO。

use noema_roadmap::strategic_reflection::StrategicProposal;
use noema_roadmap::{Bottleneck, DelayAlert, GoalResourceEstimate, ParallelizationOpportunity};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
/// Create Project Request.
pub struct CreateProjectRequest {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Serialize, Deserialize)]
/// Proposal Action Request.
pub struct ProposalActionRequest {
    pub project_id: String,
    pub proposal_id: String,
    pub reviewer: String,
}

#[derive(Serialize)]
/// Proposal List Response.
pub struct ProposalListResponse {
    pub proposals: Vec<StrategicProposal>,
}

#[derive(Serialize, Deserialize)]
/// Predict Completion Request.
pub struct PredictCompletionRequest {
    pub project_id: String,
}

#[derive(Serialize, Deserialize)]
/// Check Delay Alerts Request.
pub struct CheckDelayAlertsRequest {
    pub project_id: String,
    #[serde(default)]
    pub threshold_multiplier: Option<f64>,
}

#[derive(Serialize, Deserialize)]
/// Delay Alerts Response.
pub struct DelayAlertsResponse {
    pub alerts: Vec<DelayAlert>,
}

#[derive(Serialize, Deserialize)]
/// Project Costs Request.
pub struct ProjectCostsRequest {
    pub project_id: String,
    pub total_goals: usize,
    pub completed_goals: usize,
}

#[derive(Serialize, Deserialize)]
/// Find Bottlenecks Request.
pub struct FindBottlenecksRequest {
    pub project_id: String,
}

#[derive(Serialize, Deserialize)]
/// Suggest Parallel Execution Request.
pub struct SuggestParallelExecutionRequest {
    pub project_id: String,
}

#[derive(Serialize, Deserialize)]
/// Estimate Goal Resources Request.
pub struct EstimateGoalResourcesRequest {
    pub project_id: String,
    pub goal_ids: Vec<String>,
}

#[derive(Serialize, Deserialize)]
/// Estimate Goal Resources Response.
pub struct EstimateGoalResourcesResponse {
    pub estimates: Vec<GoalResourceEstimate>,
}

#[derive(Serialize, Deserialize)]
/// Find Bottlenecks Response.
pub struct FindBottlenecksResponse {
    pub bottlenecks: Vec<Bottleneck>,
}

#[derive(Serialize, Deserialize)]
/// Suggest Parallel Execution Response.
pub struct SuggestParallelExecutionResponse {
    pub opportunities: Vec<ParallelizationOpportunity>,
}

#[derive(Serialize, Deserialize)]
/// Update Goal Status Request.
pub struct UpdateGoalStatusRequest {
    pub project_id: String,
    pub milestone_id: String,
    pub phase_id: String,
    pub status: noema_roadmap_types::MilestoneStatus,
}

#[derive(Serialize, Deserialize)]
/// Add Milestone Request.
pub struct AddMilestoneRequest {
    pub project_id: String,
    pub milestone: noema_roadmap_types::Milestone,
}

#[derive(Serialize, Deserialize)]
/// Add Phase Request.
pub struct AddPhaseRequest {
    pub project_id: String,
    pub milestone_id: String,
    pub phase: noema_roadmap_types::Phase,
}

#[derive(Serialize, Deserialize)]
/// Add Goal Request.
pub struct AddGoalRequest {
    pub project_id: String,
    pub milestone_id: String,
    pub phase_id: String,
    pub goal: noema_roadmap_types::GoalRef,
}
