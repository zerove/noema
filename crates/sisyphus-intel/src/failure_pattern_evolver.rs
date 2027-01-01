//! 失败模式演进器 — 基于失败模式库的高级 SOP 演进。
//! 分析历史失败并应用针对性变异以防止复发。

use crate::reflect::ReflectionReport;
use crate::sop_mutation::{FailureEvidence, MutationCandidate};
use crate::topological_evolver::TopologicalSOPEvolver;
use crate::IntelError;
use serde::{Deserialize, Serialize};
use sisyphus_sop_model::StateStore;
use sisyphus_types::EvolutionOp;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

/// 失败模式库的作用域：项目 + SOP（ADR-023）。
///
/// 候选生成只读取同一作用域内的统计，禁止跨项目聚合污染演进方向。
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FailureScope {
    /// 项目命名空间（对应 `StateStore` 的 `project_id`）。
    pub project_id: String,
    /// 所属 SOP 标识。
    pub sop_id: String,
}

impl FailureScope {
    /// 创建新的失败模式作用域。
    pub fn new(project_id: impl Into<String>, sop_id: impl Into<String>) -> Self {
        Self {
            project_id: project_id.into(),
            sop_id: sop_id.into(),
        }
    }
}

/// 失败模式持久化 key 前缀；完整 key 为 `sop_mutation:failure_patterns:{sop_id}`，
/// 项目隔离由 `StateStore` 的 `project_id` 命名空间提供。
pub const FAILURE_PATTERN_KEY_PREFIX: &str = "sop_mutation:failure_patterns";

fn pattern_key(sop_id: &str) -> String {
    format!("{FAILURE_PATTERN_KEY_PREFIX}:{sop_id}")
}

pub(crate) fn unix_now_secs() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// 失败模式的类别
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum FailureCategory {
    /// 节点超出燃料预算
    FuelExhaustion,
    /// 节点产生错误输出类型
    OutputMismatch,
    /// 依赖未满足
    DependencyMissing,
    /// 节点超时
    Timeout,
    /// 外部工具返回错误
    ToolError,
    /// 节点处理中的逻辑错误
    LogicError,
    /// 资源不可用
    ResourceUnavailable,
}

/// 带关联演进策略的已记录失败模式
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailurePattern {
    pub id: String,
    pub category: FailureCategory,
    pub description: String,
    pub affected_node: String,
    pub occurrence_count: usize,
    pub last_seen: u64,
    pub evolution_ops: Vec<EvolutionOp>,
    pub success_rate_after_fix: f64,
}

/// 单个作用域内的失败模式状态。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FailureScopeState {
    #[serde(default)]
    patterns: Vec<FailurePattern>,
    /// 由 `patterns` 派生；不单独持久化，加载后通过 `rebuild_counts` 重建。
    #[serde(skip)]
    node_failure_counts: HashMap<String, HashMap<FailureCategory, usize>>,
}

impl FailureScopeState {
    fn record_failure(&mut self, node_name: &str, category: FailureCategory, description: &str) {
        // 更新计数
        self.node_failure_counts
            .entry(node_name.to_string())
            .or_default()
            .entry(category)
            .and_modify(|c| *c += 1)
            .or_insert(1);

        // 检查模式是否已存在
        let existing = self
            .patterns
            .iter_mut()
            .find(|p| p.affected_node == node_name && p.category == category);

        if let Some(pattern) = existing {
            pattern.occurrence_count += 1;
            pattern.last_seen = unix_now_secs();
        } else {
            let pattern = FailurePattern {
                id: format!("fp_{}_{}", node_name, category as u8),
                category,
                description: description.to_string(),
                affected_node: node_name.to_string(),
                occurrence_count: 1,
                last_seen: unix_now_secs(),
                evolution_ops: Vec::new(),
                success_rate_after_fix: 0.0,
            };
            self.patterns.push(pattern);
        }
    }

    fn rebuild_counts(&mut self) {
        self.node_failure_counts.clear();
        for pattern in &self.patterns {
            self.node_failure_counts
                .entry(pattern.affected_node.clone())
                .or_default()
                .insert(pattern.category, pattern.occurrence_count);
        }
    }
}

/// 跟踪并从过去失败中学习的失败模式库（按 `project_id + sop_id` 分桶）。
///
/// 旧的无作用域 API（[`Self::record_failure`]、[`Self::get_node_patterns`] 等）
/// 操作默认作用域（空 `project_id` 与 `sop_id`），保持既有调用方行为不变；
/// 新调用方应使用 `*_scoped` 方法显式传入 [`FailureScope`]。
pub struct FailurePatternLibrary {
    scopes: HashMap<FailureScope, FailureScopeState>,
}

impl FailurePatternLibrary {
    /// New.
    pub fn new() -> Self {
        Self {
            scopes: HashMap::new(),
        }
    }

    /// 记录新的失败观测（默认作用域，兼容旧调用方）。
    pub fn record_failure(
        &mut self,
        node_name: &str,
        category: FailureCategory,
        description: &str,
    ) {
        self.record_failure_scoped(&FailureScope::default(), node_name, category, description);
    }

    /// 在指定作用域内记录新的失败观测。
    pub fn record_failure_scoped(
        &mut self,
        scope: &FailureScope,
        node_name: &str,
        category: FailureCategory,
        description: &str,
    ) {
        self.scopes.entry(scope.clone()).or_default().record_failure(
            node_name,
            category,
            description,
        );
    }

    /// 获取特定节点的模式（默认作用域）。
    pub fn get_node_patterns(&self, node_name: &str) -> Vec<&FailurePattern> {
        self.get_node_patterns_scoped(&FailureScope::default(), node_name)
    }

    /// 获取指定作用域内特定节点的模式。
    pub fn get_node_patterns_scoped<'a>(
        &'a self,
        scope: &FailureScope,
        node_name: &str,
    ) -> Vec<&'a FailurePattern> {
        self.scopes
            .get(scope)
            .map(|state| state.patterns.iter().filter(|p| p.affected_node == node_name).collect())
            .unwrap_or_default()
    }

    /// 获取节点最常见的失败类别（默认作用域）。
    pub fn most_common_failure(&self, node_name: &str) -> Option<FailureCategory> {
        self.most_common_failure_scoped(&FailureScope::default(), node_name)
    }

    /// 获取指定作用域内节点最常见的失败类别。
    pub fn most_common_failure_scoped(
        &self,
        scope: &FailureScope,
        node_name: &str,
    ) -> Option<FailureCategory> {
        self.scopes
            .get(scope)
            .and_then(|state| state.node_failure_counts.get(node_name))
            .and_then(|counts| counts.iter().max_by_key(|(_, count)| *count).map(|(cat, _)| *cat))
    }

    /// 获取按出现次数排序的所有模式（默认作用域）。
    pub fn get_hotspots(&self) -> Vec<&FailurePattern> {
        self.get_hotspots_scoped(&FailureScope::default())
    }

    /// 获取指定作用域内按出现次数排序的所有模式。
    pub fn get_hotspots_scoped<'a>(&'a self, scope: &FailureScope) -> Vec<&'a FailurePattern> {
        let mut patterns: Vec<_> =
            self.scopes.get(scope).map(|state| state.patterns.iter().collect()).unwrap_or_default();
        patterns.sort_by_key(|b| std::cmp::Reverse(b.occurrence_count));
        patterns
    }

    /// 当前内存中已存在的作用域数量。
    pub fn scope_count(&self) -> usize {
        self.scopes.len()
    }

    /// 持久化单个作用域到 `StateStore`。
    ///
    /// key 为 `sop_mutation:failure_patterns:{sop_id}`，项目隔离由
    /// `StateStore::set_state_json(scope.project_id, ...)` 的命名空间提供。
    pub async fn save_scope(
        &self,
        store: &dyn StateStore,
        scope: &FailureScope,
    ) -> Result<(), IntelError> {
        let state = self.scopes.get(scope).cloned().unwrap_or_default();
        let value = serde_json::to_value(&state)
            .map_err(|e| IntelError::SerializationError(e.to_string()))?;
        store
            .set_state_json(&scope.project_id, &pattern_key(&scope.sop_id), value)
            .await
            .map_err(|e| IntelError::Internal(format!("failed to save failure patterns: {e}")))
    }

    /// 从 `StateStore` 加载单个作用域（覆盖内存中同作用域状态），返回恢复的模式数。
    ///
    /// 存储中没有该作用域时返回 `Ok(0)` 且不创建空桶。
    pub async fn load_scope(
        &mut self,
        store: &dyn StateStore,
        scope: &FailureScope,
    ) -> Result<usize, IntelError> {
        let value = store
            .get_state_json(&scope.project_id, &pattern_key(&scope.sop_id))
            .await
            .map_err(|e| IntelError::Internal(format!("failed to load failure patterns: {e}")))?;
        let Some(value) = value else {
            return Ok(0);
        };
        let mut state: FailureScopeState = serde_json::from_value(value)
            .map_err(|e| IntelError::SerializationError(e.to_string()))?;
        state.rebuild_counts();
        let count = state.patterns.len();
        self.scopes.insert(scope.clone(), state);
        Ok(count)
    }
}

impl Default for FailurePatternLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// 使用失败模式生成针对性变异的高级演进器
pub struct FailurePatternEvolver {
    pattern_library: Arc<parking_lot::RwLock<FailurePatternLibrary>>,
    #[expect(dead_code)]
    base_evolver: TopologicalSOPEvolver,
}

impl FailurePatternEvolver {
    /// New.
    pub fn new(pattern_library: Arc<parking_lot::RwLock<FailurePatternLibrary>>) -> Self {
        Self {
            pattern_library,
            base_evolver: TopologicalSOPEvolver::new(),
        }
    }

    /// 分析反思报告并建议针对性变异（默认作用域，兼容旧调用方）。
    pub fn analyze_and_suggest(&self, report: &ReflectionReport) -> Vec<MutationSuggestion> {
        self.analyze_and_suggest_scoped(&FailureScope::default(), report)
    }

    /// 在指定作用域内分析反思报告并建议针对性变异。
    pub fn analyze_and_suggest_scoped(
        &self,
        scope: &FailureScope,
        report: &ReflectionReport,
    ) -> Vec<MutationSuggestion> {
        let mut suggestions = Vec::new();
        let library = self.pattern_library.read();

        for record in &report.records {
            if record.status == "failed" || record.status == "error" {
                let category = Self::classify_failure(&record.output);

                // 检查此前是否见过该模式（严格限定在同一作用域）
                if let Some(existing_pattern) = library
                    .get_node_patterns_scoped(scope, &record.node)
                    .into_iter()
                    .find(|p| p.category == category)
                {
                    if existing_pattern.occurrence_count >= 3 {
                        suggestions.push(MutationSuggestion {
                            node_name: record.node.clone(),
                            category,
                            description: format!(
                                "Node '{}' has failed {} times with {:?}. Recommend: {}",
                                record.node,
                                existing_pattern.occurrence_count,
                                category,
                                Self::suggest_mutation_for_category(category)
                            ),
                            confidence: (existing_pattern.occurrence_count as f64 / 10.0).min(0.95),
                        });
                    }
                } else {
                    // 首次见到该模式 — 仍建议基础缓解措施
                    suggestions.push(MutationSuggestion {
                        node_name: record.node.clone(),
                        category,
                        description: format!(
                            "New failure pattern detected for node '{}': {:?} - {}",
                            record.node, category, record.output
                        ),
                        confidence: 0.3,
                    });
                }
            }
        }

        suggestions.sort_by(|a, b| {
            b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal)
        });
        suggestions
    }

    /// 基于失败模式生成演进操作（默认作用域，兼容旧调用方）。
    pub fn generate_evolution_ops(&self, report: &ReflectionReport) -> Vec<EvolutionOp> {
        self.generate_evolution_ops_scoped(&FailureScope::default(), report)
    }

    /// 在指定作用域内基于失败模式生成演进操作。
    pub fn generate_evolution_ops_scoped(
        &self,
        scope: &FailureScope,
        report: &ReflectionReport,
    ) -> Vec<EvolutionOp> {
        let suggestions = self.analyze_and_suggest_scoped(scope, report);
        let mut ops = Vec::new();

        for suggestion in &suggestions {
            if suggestion.confidence > 0.5 {
                ops.extend(Self::ops_for_suggestion(
                    suggestion.category,
                    &suggestion.node_name,
                ));
            }
        }

        ops
    }

    /// 按作用域生成可审计的突变候选（ADR-023 Phase 1）。
    ///
    /// 只读取 `scope` 内的失败模式统计；返回的候选默认处于
    /// [`crate::sop_mutation::CandidateState::Candidate`]，尚未经结构/回归/审批门禁。
    pub fn generate_candidates(
        &self,
        scope: &FailureScope,
        report: &ReflectionReport,
        base_graph_hash: &str,
    ) -> Vec<MutationCandidate> {
        let suggestions = self.analyze_and_suggest_scoped(scope, report);
        let library = self.pattern_library.read();
        let mut candidates = Vec::new();

        for suggestion in suggestions.iter().filter(|s| s.confidence > 0.5) {
            let ops = Self::ops_for_suggestion(suggestion.category, &suggestion.node_name);
            if ops.is_empty() {
                continue;
            }
            let pattern = library
                .get_node_patterns_scoped(scope, &suggestion.node_name)
                .into_iter()
                .find(|p| p.category == suggestion.category);
            let occurrence_count = pattern.map(|p| p.occurrence_count).unwrap_or(1);
            let last_seen = pattern.map(|p| p.last_seen).unwrap_or_else(unix_now_secs);
            let sample_errors: Vec<String> = report
                .records
                .iter()
                .filter(|r| {
                    r.node == suggestion.node_name && (r.status == "failed" || r.status == "error")
                })
                .map(|r| r.output.clone())
                .take(3)
                .collect();
            let evidence = FailureEvidence {
                node_name: suggestion.node_name.clone(),
                category: suggestion.category,
                occurrence_count,
                last_seen,
                sample_errors,
            };
            let expected_effect = format!(
                "Reduce recurrence of {:?} failures on node '{}'",
                suggestion.category, suggestion.node_name
            );
            candidates.push(MutationCandidate::new(
                &scope.project_id,
                &scope.sop_id,
                base_graph_hash,
                evidence,
                ops,
                expected_effect,
            ));
        }

        candidates
    }

    fn ops_for_suggestion(category: FailureCategory, node_name: &str) -> Vec<EvolutionOp> {
        match category {
            FailureCategory::FuelExhaustion => vec![EvolutionOp::AdjustFuel {
                node_name: node_name.to_string(),
                delta: 2000,
            }],
            FailureCategory::Timeout => vec![
                EvolutionOp::AdjustFuel {
                    node_name: node_name.to_string(),
                    delta: 5000,
                },
                EvolutionOp::AddRetry {
                    node_name: node_name.to_string(),
                    max_retries: 3,
                },
            ],
            FailureCategory::ToolError | FailureCategory::LogicError => {
                vec![EvolutionOp::AddRetry {
                    node_name: node_name.to_string(),
                    max_retries: 2,
                }]
            },
            _ => vec![EvolutionOp::AddRetry {
                node_name: node_name.to_string(),
                max_retries: 2,
            }],
        }
    }

    fn classify_failure(output: &str) -> FailureCategory {
        let lower = output.to_lowercase();
        if lower.contains("fuel") || lower.contains("budget") {
            FailureCategory::FuelExhaustion
        } else if lower.contains("timeout") || lower.contains("timed out") {
            FailureCategory::Timeout
        } else if lower.contains("not found") || lower.contains("missing") {
            FailureCategory::DependencyMissing
        } else if lower.contains("tool error") || lower.contains("tool failed") {
            FailureCategory::ToolError
        } else if lower.contains("type mismatch") || lower.contains("output") {
            FailureCategory::OutputMismatch
        } else {
            FailureCategory::LogicError
        }
    }

    fn suggest_mutation_for_category(category: FailureCategory) -> &'static str {
        match category {
            FailureCategory::FuelExhaustion => "Increase fuel limit by 50%",
            FailureCategory::Timeout => "Add retry with exponential backoff",
            FailureCategory::OutputMismatch => "Add type validation node before this node",
            FailureCategory::DependencyMissing => "Add dependency check and fallback",
            FailureCategory::ToolError => "Add retry with alternative tool",
            FailureCategory::LogicError => "Refactor node logic with guard clauses",
            FailureCategory::ResourceUnavailable => "Add resource availability check",
        }
    }
}

/// 带置信度分数的变异建议
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MutationSuggestion {
    pub node_name: String,
    pub category: FailureCategory,
    pub description: String,
    pub confidence: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pattern_library() {
        let mut lib = FailurePatternLibrary::new();
        lib.record_failure("node_a", FailureCategory::FuelExhaustion, "out of fuel");
        lib.record_failure("node_a", FailureCategory::FuelExhaustion, "fuel exhausted");
        lib.record_failure("node_b", FailureCategory::Timeout, "timed out");

        assert_eq!(lib.get_node_patterns("node_a").len(), 1);
        assert_eq!(
            lib.most_common_failure("node_a"),
            Some(FailureCategory::FuelExhaustion)
        );
        assert_eq!(lib.get_hotspots().len(), 2);
    }

    #[test]
    fn test_classify_failure() {
        assert_eq!(
            FailurePatternEvolver::classify_failure("fuel budget exceeded"),
            FailureCategory::FuelExhaustion
        );
        assert_eq!(
            FailurePatternEvolver::classify_failure("operation timed out"),
            FailureCategory::Timeout
        );
        assert_eq!(
            FailurePatternEvolver::classify_failure("dependency not found"),
            FailureCategory::DependencyMissing
        );
    }
}
