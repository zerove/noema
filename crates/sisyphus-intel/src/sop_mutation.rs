//! ADR-023 Phase 1：SOP 突变候选与结构门禁。
//!
//! 本模块只提供纯类型与纯函数，不改变认知循环默认行为：
//! - [`MutationCandidate`]：一次可审计的图突变候选（作用域、证据、操作、风险、状态）。
//! - [`validate_structure`]：离线可测的结构门禁，模拟操作序列并检查图不变量。
//! - [`graph_config_hash`] / [`dedupe_key`]：基线与去重键。

use crate::failure_pattern_evolver::{unix_now_secs, FailureCategory, FailureScope};
use crate::IntelError;
use petgraph::algo::is_cyclic_directed;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::Direction;
use serde::{Deserialize, Serialize};
use sisyphus_sop_model::{NodeKind, SOPGraphConfig};
use sisyphus_types::EvolutionOp;
use std::collections::HashSet;

/// 节点燃料上限（结构门禁用）。
pub const MAX_FUEL_LIMIT: u64 = 10_000_000;
/// 重试次数上限（结构门禁用）。
pub const MAX_RETRIES_LIMIT: u32 = 5;
/// 单图节点数上限（结构门禁用）。
pub const MAX_NODE_COUNT: usize = 256;
/// `InsertNode` 新建节点的默认燃料（与 `TopologicalSOPEvolver::apply_ops` 对齐）。
pub const INSERT_NODE_DEFAULT_FUEL: u64 = 1_000_000;

/// 生产路径禁止使用的占位工具 ID（大小写不敏感）。
pub const PLACEHOLDER_TOOL_IDS: &[&str] = &[
    "generic_processor",
    "placeholder",
    "todo",
    "tbd",
    "unknown",
    "internal_handler",
];

/// 突变风险分级。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MutationRisk {
    /// 仅局部属性变化（`AdjustFuel` / `AddRetry`）。
    Low,
    /// 拓扑变化（`InsertNode` / `RemoveNode` / `SwapNodes`）。
    High,
}

impl MutationRisk {
    /// 按操作集合分级：涉及拓扑变化即 `High`。
    pub fn classify(ops: &[EvolutionOp]) -> Self {
        if ops.iter().any(|op| {
            matches!(
                op,
                EvolutionOp::InsertNode { .. }
                    | EvolutionOp::RemoveNode { .. }
                    | EvolutionOp::SwapNodes { .. }
            )
        }) {
            Self::High
        } else {
            Self::Low
        }
    }
}

/// 突变候选的证据：失败模式键、出现次数与代表 trace 摘要。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FailureEvidence {
    /// 失败节点名。
    pub node_name: String,
    /// 失败类别。
    pub category: FailureCategory,
    /// 统计窗口内该 `(node, category)` 的出现次数。
    pub occurrence_count: usize,
    /// 最近一次出现时间（Unix 秒）。
    pub last_seen: u64,
    /// 代表 trace 的错误摘要（至少包含失败节点与错误摘要）。
    pub sample_errors: Vec<String>,
}

/// 突变候选生命周期状态（ADR-023）。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CandidateState {
    /// 已生成，尚未通过结构门禁。
    Candidate,
    /// 已通过结构门禁。
    Validated,
    /// 等待人工审批（高风险变更）。
    PendingApproval,
    /// 已批准（高风险经人工批准，或低风险自动准入）。
    Approved,
    /// 已应用到图。
    Applied,
    /// 审批或门禁拒绝。
    Rejected,
    /// 已回滚。
    RolledBack,
    /// 被更新的候选取代。
    Superseded,
    /// 冷却/窗口过期。
    Expired,
}

impl CandidateState {
    /// 终态不可再转换（回滚以独立状态记录）。
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Rejected | Self::RolledBack | Self::Superseded | Self::Expired
        )
    }

    /// 单向前进的合法状态转换。
    pub fn can_transition_to(self, next: Self) -> bool {
        if self == next {
            return false;
        }
        match self {
            Self::Candidate => matches!(
                next,
                Self::Validated | Self::Rejected | Self::Expired | Self::Superseded
            ),
            Self::Validated => matches!(
                next,
                Self::PendingApproval
                    | Self::Approved
                    | Self::Rejected
                    | Self::Expired
                    | Self::Superseded
            ),
            Self::PendingApproval => matches!(
                next,
                Self::Approved | Self::Rejected | Self::Expired | Self::Superseded
            ),
            Self::Approved => matches!(
                next,
                Self::Applied | Self::Rejected | Self::Expired | Self::Superseded
            ),
            Self::Applied => matches!(next, Self::RolledBack),
            Self::Rejected | Self::RolledBack | Self::Superseded | Self::Expired => false,
        }
    }
}

/// 非法状态转换错误（保留 from/to 供审计与指标使用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCandidateTransition {
    /// 当前状态。
    pub from: CandidateState,
    /// 请求转换到的状态。
    pub to: CandidateState,
}

/// 可审计的图突变候选对象（ADR-023 §1）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MutationCandidate {
    /// 候选唯一标识。
    pub candidate_id: String,
    /// 项目作用域。
    pub project_id: String,
    /// SOP 作用域。
    pub sop_id: String,
    /// 生成候选时的基线图哈希（防止对旧基线重复应用）。
    pub base_graph_hash: String,
    /// 创建时间（Unix 秒）。
    pub created_at: u64,
    /// 触发该候选的失败模式证据。
    pub evidence: FailureEvidence,
    /// 待应用的图变更操作。
    pub ops: Vec<EvolutionOp>,
    /// 预期效果描述。
    pub expected_effect: String,
    /// 风险分级。
    pub risk: MutationRisk,
    /// 生命周期状态。
    pub state: CandidateState,
}

impl MutationCandidate {
    /// 创建新候选（状态为 [`CandidateState::Candidate`]）。
    pub fn new(
        project_id: impl Into<String>,
        sop_id: impl Into<String>,
        base_graph_hash: impl Into<String>,
        evidence: FailureEvidence,
        ops: Vec<EvolutionOp>,
        expected_effect: impl Into<String>,
    ) -> Self {
        let risk = MutationRisk::classify(&ops);
        Self {
            candidate_id: format!("mutation_{}", uuid::Uuid::new_v4()),
            project_id: project_id.into(),
            sop_id: sop_id.into(),
            base_graph_hash: base_graph_hash.into(),
            created_at: unix_now_secs(),
            evidence,
            ops,
            expected_effect: expected_effect.into(),
            risk,
            state: CandidateState::Candidate,
        }
    }

    /// 候选所属作用域。
    pub fn scope(&self) -> FailureScope {
        FailureScope::new(self.project_id.clone(), self.sop_id.clone())
    }

    /// 尝试推进生命周期状态；非法转换不改变状态。
    pub fn try_transition(
        &mut self,
        next: CandidateState,
    ) -> Result<(), InvalidCandidateTransition> {
        if self.state.can_transition_to(next) {
            self.state = next;
            Ok(())
        } else {
            Err(InvalidCandidateTransition {
                from: self.state,
                to: next,
            })
        }
    }

    /// 对候选操作运行结构门禁。
    pub fn validate_structure(&self, graph: &SOPGraphConfig) -> Result<(), GateRejection> {
        validate_structure(graph, &self.ops)
    }

    /// 去重键：`(sop_id, base_graph_hash, canonical_ops)`。
    pub fn dedupe_key(&self) -> String {
        dedupe_key(&self.sop_id, &self.base_graph_hash, &self.ops)
    }
}

/// 结构门禁拒绝原因。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateRejection {
    /// 操作列表为空。
    EmptyOps,
    /// 基线图没有节点。
    EmptyGraph,
    /// 目标节点不存在。
    NodeNotFound { node_name: String },
    /// 节点类型不匹配（例如对非 Wasm 节点调整燃料）。
    NodeTypeMismatch { node_name: String },
    /// 节点名为空。
    InvalidNodeName { node_name: String },
    /// 节点名重复。
    DuplicateNodeName { node_name: String },
    /// 图（基线或操作后）存在环。
    CycleDetected,
    /// 边端点越界。
    InvalidEdge { source: usize, target: usize },
    /// 节点数超过上限。
    NodeCountLimitExceeded { limit: usize },
    /// 调整后燃料不在 `[0, MAX_FUEL_LIMIT]`。
    FuelOutOfBounds {
        node_name: String,
        current_fuel: u64,
        delta: i64,
    },
    /// 重试次数越界。
    RetryCountOutOfBounds { node_name: String, max_retries: u32 },
    /// 对已有重试包装节点再次包裹。
    DuplicateRetryWrapper { node_name: String },
    /// 使用了占位 `tool_id`。
    PlaceholderTool { tool_id: String },
    /// `InsertNode` 锚点为空或为猜测式 `"start"`。
    InvalidInsertAnchor { after_node: String },
    /// `SwapNodes` 指向同一节点。
    SwapSameNode { node_name: String },
    /// `SwapNodes` 的两个节点不相邻。
    SwapNodesNotAdjacent { node_a: String, node_b: String },
    /// `SwapNodes` 节点类型/数据映射不兼容。
    SwapIncompatibleNodes { node_a: String, node_b: String },
    /// `RemoveNode` 删除唯一节点。
    RemoveOnlyNode { node_name: String },
    /// `RemoveNode` 删除入口节点。
    RemoveEntryNode { node_name: String },
    /// `RemoveNode` 删除出口节点。
    RemoveExitNode { node_name: String },
}

impl GateRejection {
    /// 稳定的原因码，用于拒绝原因分布指标。
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::EmptyOps => "empty_ops",
            Self::EmptyGraph => "empty_graph",
            Self::NodeNotFound { .. } => "node_not_found",
            Self::NodeTypeMismatch { .. } => "node_type_mismatch",
            Self::InvalidNodeName { .. } => "invalid_node_name",
            Self::DuplicateNodeName { .. } => "duplicate_node_name",
            Self::CycleDetected => "cycle_detected",
            Self::InvalidEdge { .. } => "invalid_edge",
            Self::NodeCountLimitExceeded { .. } => "node_count_limit",
            Self::FuelOutOfBounds { .. } => "fuel_out_of_bounds",
            Self::RetryCountOutOfBounds { .. } => "retry_count_out_of_bounds",
            Self::DuplicateRetryWrapper { .. } => "duplicate_retry_wrapper",
            Self::PlaceholderTool { .. } => "placeholder_tool",
            Self::InvalidInsertAnchor { .. } => "invalid_insert_anchor",
            Self::SwapSameNode { .. } => "swap_same_node",
            Self::SwapNodesNotAdjacent { .. } => "swap_not_adjacent",
            Self::SwapIncompatibleNodes { .. } => "swap_incompatible",
            Self::RemoveOnlyNode { .. } => "remove_only_node",
            Self::RemoveEntryNode { .. } => "remove_entry_node",
            Self::RemoveExitNode { .. } => "remove_exit_node",
        }
    }
}

/// 基线图哈希（对 `SOPGraphConfig` 的稳定 JSON 序列化做 MD5）。
///
/// `SOPGraphConfig` 不含执行器句柄，因此可离线计算并写入候选记录。
pub fn graph_config_hash(config: &SOPGraphConfig) -> Result<String, IntelError> {
    let value =
        serde_json::to_value(config).map_err(|e| IntelError::SerializationError(e.to_string()))?;
    Ok(format!("{:x}", md5::compute(value.to_string())))
}

fn canonical_op(op: &EvolutionOp) -> String {
    match op {
        EvolutionOp::AdjustFuel { node_name, delta } => {
            serde_json::json!(["adjust_fuel", node_name, delta]).to_string()
        },
        EvolutionOp::AddRetry {
            node_name,
            max_retries,
        } => serde_json::json!(["add_retry", node_name, max_retries]).to_string(),
        EvolutionOp::InsertNode {
            after_node,
            new_name,
            tool_id,
        } => serde_json::json!(["insert_node", after_node, new_name, tool_id]).to_string(),
        EvolutionOp::RemoveNode { node_name } => {
            serde_json::json!(["remove_node", node_name]).to_string()
        },
        EvolutionOp::SwapNodes { node_a, node_b } => {
            let (first, second) = if node_a <= node_b {
                (node_a, node_b)
            } else {
                (node_b, node_a)
            };
            serde_json::json!(["swap_nodes", first, second]).to_string()
        },
    }
}

/// 规范化操作序列键：对每条操作编码后排序，忽略操作顺序。
pub fn canonical_ops_key(ops: &[EvolutionOp]) -> String {
    let mut encoded: Vec<String> = ops.iter().map(canonical_op).collect();
    encoded.sort();
    encoded.join("\n")
}

/// 去重键：`(sop_id, base_graph_hash, canonical_ops)`。
pub fn dedupe_key(sop_id: &str, base_graph_hash: &str, ops: &[EvolutionOp]) -> String {
    format!("{sop_id}|{base_graph_hash}|{}", canonical_ops_key(ops))
}

fn is_placeholder_tool(tool_id: &str) -> bool {
    let normalized = tool_id.trim().to_ascii_lowercase();
    normalized.is_empty()
        || PLACEHOLDER_TOOL_IDS.iter().any(|placeholder| *placeholder == normalized)
}

fn validate_node_name(name: &str) -> Result<(), GateRejection> {
    if name.trim().is_empty() {
        return Err(GateRejection::InvalidNodeName {
            node_name: name.to_string(),
        });
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SimKind {
    Wasm { tool_id: String, fuel_limit: u64 },
    Retry { max_retries: u32 },
    Other { tag: &'static str },
}

impl SimKind {
    fn from_kind(kind: &NodeKind) -> Self {
        match kind {
            NodeKind::Wasm {
                tool_id,
                fuel_limit,
                ..
            } => Self::Wasm {
                tool_id: tool_id.clone(),
                fuel_limit: *fuel_limit,
            },
            NodeKind::Retry { max_retries, .. } => Self::Retry {
                max_retries: *max_retries,
            },
            NodeKind::Branch { .. } => Self::Other { tag: "branch" },
            NodeKind::SubGraph { .. } => Self::Other { tag: "subgraph" },
            NodeKind::Test { .. } => Self::Other { tag: "test" },
            NodeKind::VisualAnalysis { .. } => Self::Other {
                tag: "visual_analysis",
            },
            NodeKind::VisualAction { .. } => Self::Other {
                tag: "visual_action",
            },
            NodeKind::HumanIntervention { .. } => Self::Other {
                tag: "human_intervention",
            },
        }
    }
}

#[derive(Debug, Clone)]
struct SimNode {
    name: String,
    kind: SimKind,
}

/// 结构门禁内部的可变图快照。
struct SimGraph {
    graph: DiGraph<SimNode, ()>,
}

impl SimGraph {
    fn from_config(config: &SOPGraphConfig) -> Result<Self, GateRejection> {
        if config.nodes.is_empty() {
            return Err(GateRejection::EmptyGraph);
        }
        if config.nodes.len() > MAX_NODE_COUNT {
            return Err(GateRejection::NodeCountLimitExceeded {
                limit: MAX_NODE_COUNT,
            });
        }
        let mut graph = DiGraph::new();
        let mut names = HashSet::new();
        for node_cfg in &config.nodes {
            validate_node_name(&node_cfg.name)?;
            if !names.insert(node_cfg.name.clone()) {
                return Err(GateRejection::DuplicateNodeName {
                    node_name: node_cfg.name.clone(),
                });
            }
            graph.add_node(SimNode {
                name: node_cfg.name.clone(),
                kind: SimKind::from_kind(&node_cfg.kind),
            });
        }
        let node_count = config.nodes.len();
        for &(source, target) in &config.edges {
            if source >= node_count || target >= node_count {
                return Err(GateRejection::InvalidEdge { source, target });
            }
            graph.add_edge(NodeIndex::new(source), NodeIndex::new(target), ());
        }
        if is_cyclic_directed(&graph) {
            return Err(GateRejection::CycleDetected);
        }
        Ok(Self { graph })
    }

    fn find_node(&self, name: &str) -> Option<NodeIndex> {
        self.graph
            .node_indices()
            .find(|&idx| self.graph.node_weight(idx).map(|node| node.name == name).unwrap_or(false))
    }
}

fn apply_adjust_fuel(sim: &mut SimGraph, node_name: &str, delta: i64) -> Result<(), GateRejection> {
    let idx = sim.find_node(node_name).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_name.to_string(),
    })?;
    let node = sim.graph.node_weight_mut(idx).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_name.to_string(),
    })?;
    match &mut node.kind {
        SimKind::Wasm { fuel_limit, .. } => {
            let current_fuel = *fuel_limit;
            let new_fuel = current_fuel as i128 + delta as i128;
            if new_fuel < 0 || new_fuel > MAX_FUEL_LIMIT as i128 {
                return Err(GateRejection::FuelOutOfBounds {
                    node_name: node_name.to_string(),
                    current_fuel,
                    delta,
                });
            }
            *fuel_limit = new_fuel as u64;
            Ok(())
        },
        _ => Err(GateRejection::NodeTypeMismatch {
            node_name: node_name.to_string(),
        }),
    }
}

fn apply_add_retry(
    sim: &mut SimGraph,
    node_name: &str,
    max_retries: u32,
) -> Result<(), GateRejection> {
    let idx = sim.find_node(node_name).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_name.to_string(),
    })?;
    if max_retries == 0 || max_retries > MAX_RETRIES_LIMIT {
        return Err(GateRejection::RetryCountOutOfBounds {
            node_name: node_name.to_string(),
            max_retries,
        });
    }
    {
        let node = sim.graph.node_weight(idx).ok_or_else(|| GateRejection::NodeNotFound {
            node_name: node_name.to_string(),
        })?;
        if matches!(node.kind, SimKind::Retry { .. }) {
            return Err(GateRejection::DuplicateRetryWrapper {
                node_name: node_name.to_string(),
            });
        }
    }
    // `TopologicalSOPEvolver::apply_ops` 在包裹时把节点名改为 `{name}_retry`；
    // 门禁按同样语义模拟并拒绝命名冲突。
    let wrapped_name = format!("{node_name}_retry");
    if sim.find_node(&wrapped_name).is_some() {
        return Err(GateRejection::DuplicateNodeName {
            node_name: wrapped_name,
        });
    }
    let node = sim.graph.node_weight_mut(idx).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_name.to_string(),
    })?;
    node.name = wrapped_name;
    node.kind = SimKind::Retry { max_retries };
    Ok(())
}

fn apply_insert_node(
    sim: &mut SimGraph,
    after_node: &str,
    new_name: &str,
    tool_id: &str,
) -> Result<(), GateRejection> {
    validate_node_name(new_name)?;
    if after_node.trim().is_empty() || after_node == "start" {
        return Err(GateRejection::InvalidInsertAnchor {
            after_node: after_node.to_string(),
        });
    }
    if is_placeholder_tool(tool_id) {
        return Err(GateRejection::PlaceholderTool {
            tool_id: tool_id.to_string(),
        });
    }
    if sim.find_node(new_name).is_some() {
        return Err(GateRejection::DuplicateNodeName {
            node_name: new_name.to_string(),
        });
    }
    let after_idx = sim.find_node(after_node).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: after_node.to_string(),
    })?;
    if sim.graph.node_count() + 1 > MAX_NODE_COUNT {
        return Err(GateRejection::NodeCountLimitExceeded {
            limit: MAX_NODE_COUNT,
        });
    }

    let new_idx = sim.graph.add_node(SimNode {
        name: new_name.to_string(),
        kind: SimKind::Wasm {
            tool_id: tool_id.to_string(),
            fuel_limit: INSERT_NODE_DEFAULT_FUEL,
        },
    });
    let mut successors: Vec<NodeIndex> = sim.graph.neighbors(after_idx).collect();
    successors.sort_by_key(|idx| idx.index());
    for succ in &successors {
        if let Some(edge_idx) = sim.graph.find_edge(after_idx, *succ) {
            sim.graph.remove_edge(edge_idx);
        }
    }
    sim.graph.add_edge(after_idx, new_idx, ());
    for succ in successors {
        sim.graph.add_edge(new_idx, succ, ());
    }
    Ok(())
}

fn apply_remove_node(sim: &mut SimGraph, node_name: &str) -> Result<(), GateRejection> {
    let idx = sim.find_node(node_name).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_name.to_string(),
    })?;
    if sim.graph.node_count() <= 1 {
        return Err(GateRejection::RemoveOnlyNode {
            node_name: node_name.to_string(),
        });
    }
    let in_degree = sim.graph.edges_directed(idx, Direction::Incoming).count();
    let out_degree = sim.graph.edges_directed(idx, Direction::Outgoing).count();
    if in_degree == 0 {
        return Err(GateRejection::RemoveEntryNode {
            node_name: node_name.to_string(),
        });
    }
    if out_degree == 0 {
        return Err(GateRejection::RemoveExitNode {
            node_name: node_name.to_string(),
        });
    }

    let predecessors: Vec<NodeIndex> =
        sim.graph.neighbors_directed(idx, Direction::Incoming).collect();
    let successors: Vec<NodeIndex> = sim.graph.neighbors(idx).collect();
    for pred in predecessors {
        for succ in &successors {
            sim.graph.add_edge(pred, *succ, ());
        }
    }
    sim.graph.remove_node(idx);
    Ok(())
}

fn apply_swap_nodes(sim: &mut SimGraph, node_a: &str, node_b: &str) -> Result<(), GateRejection> {
    let idx_a = sim.find_node(node_a).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_a.to_string(),
    })?;
    let idx_b = sim.find_node(node_b).ok_or_else(|| GateRejection::NodeNotFound {
        node_name: node_b.to_string(),
    })?;
    if idx_a == idx_b {
        return Err(GateRejection::SwapSameNode {
            node_name: node_a.to_string(),
        });
    }
    let a_to_b = sim.graph.contains_edge(idx_a, idx_b);
    let b_to_a = sim.graph.contains_edge(idx_b, idx_a);
    if !a_to_b && !b_to_a {
        return Err(GateRejection::SwapNodesNotAdjacent {
            node_a: node_a.to_string(),
            node_b: node_b.to_string(),
        });
    }

    // `SOPGraphConfig` 不携带节点级数据映射；当前以「均为非占位 Wasm 节点」
    // 作为可验证的兼容性前置条件，其它节点类型（含索引映射的 Branch/SubGraph 等）
    // 无法证明重排安全，一律拒绝。
    let compatible = [idx_a, idx_b].iter().all(|&idx| {
        sim.graph
            .node_weight(idx)
            .map(|node| {
                matches!(&node.kind, SimKind::Wasm { tool_id, .. } if !is_placeholder_tool(tool_id))
            })
            .unwrap_or(false)
    });
    if !compatible {
        return Err(GateRejection::SwapIncompatibleNodes {
            node_a: node_a.to_string(),
            node_b: node_b.to_string(),
        });
    }

    let preds_a: Vec<NodeIndex> =
        sim.graph.neighbors_directed(idx_a, Direction::Incoming).collect();
    let succs_a: Vec<NodeIndex> = sim.graph.neighbors(idx_a).collect();
    let preds_b: Vec<NodeIndex> =
        sim.graph.neighbors_directed(idx_b, Direction::Incoming).collect();
    let succs_b: Vec<NodeIndex> = sim.graph.neighbors(idx_b).collect();

    for pred in &preds_a {
        if let Some(edge_idx) = sim.graph.find_edge(*pred, idx_a) {
            sim.graph.remove_edge(edge_idx);
        }
    }
    for succ in &succs_a {
        if let Some(edge_idx) = sim.graph.find_edge(idx_a, *succ) {
            sim.graph.remove_edge(edge_idx);
        }
    }
    for pred in &preds_b {
        if let Some(edge_idx) = sim.graph.find_edge(*pred, idx_b) {
            sim.graph.remove_edge(edge_idx);
        }
    }
    for succ in &succs_b {
        if let Some(edge_idx) = sim.graph.find_edge(idx_b, *succ) {
            sim.graph.remove_edge(edge_idx);
        }
    }

    for pred in preds_a {
        if pred != idx_b {
            sim.graph.add_edge(pred, idx_b, ());
        }
    }
    for succ in succs_b {
        if succ != idx_a {
            sim.graph.add_edge(idx_a, succ, ());
        }
    }
    for pred in preds_b {
        if pred != idx_a {
            sim.graph.add_edge(pred, idx_a, ());
        }
    }
    for succ in succs_a {
        if succ != idx_b {
            sim.graph.add_edge(idx_b, succ, ());
        }
    }
    if a_to_b {
        sim.graph.add_edge(idx_b, idx_a, ());
    }
    if b_to_a {
        sim.graph.add_edge(idx_a, idx_b, ());
    }
    Ok(())
}

/// 结构门禁（纯函数）：校验基线图不变量并按顺序模拟 `ops`。
///
/// 不修改传入的 `config`，不依赖执行器、存储或网络；
/// 返回第一个拒绝原因（[`GateRejection::reason_code`] 可用于拒绝分布统计）。
pub fn validate_structure(
    config: &SOPGraphConfig,
    ops: &[EvolutionOp],
) -> Result<(), GateRejection> {
    if ops.is_empty() {
        return Err(GateRejection::EmptyOps);
    }
    let mut sim = SimGraph::from_config(config)?;
    for op in ops {
        match op {
            EvolutionOp::AdjustFuel { node_name, delta } => {
                apply_adjust_fuel(&mut sim, node_name, *delta)?;
            },
            EvolutionOp::AddRetry {
                node_name,
                max_retries,
            } => {
                apply_add_retry(&mut sim, node_name, *max_retries)?;
            },
            EvolutionOp::InsertNode {
                after_node,
                new_name,
                tool_id,
            } => {
                apply_insert_node(&mut sim, after_node, new_name, tool_id)?;
            },
            EvolutionOp::RemoveNode { node_name } => {
                apply_remove_node(&mut sim, node_name)?;
            },
            EvolutionOp::SwapNodes { node_a, node_b } => {
                apply_swap_nodes(&mut sim, node_a, node_b)?;
            },
        }
    }
    if is_cyclic_directed(&sim.graph) {
        return Err(GateRejection::CycleDetected);
    }
    Ok(())
}
