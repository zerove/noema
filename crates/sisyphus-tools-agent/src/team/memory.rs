//! 团队失败经验记忆（M2.3 最小闭环）：失败根因沉淀与执行前回注。
//!
//! ## 背景
//!
//! [super::recovery] 已经把「失败根因 → 恢复动作」收敛为纯函数决策表，但该判定
//! 只服务于当次执行：同一 `agent_id:tool_id` 在后续任务/后续运行中仍会以完全
//! 相同的方式失败。本模块把根因分类沉淀为按任务签名聚合的经验，并在下次执行
//! 前通过 `args["_failure_hints"]` 回注给执行方（避免重复错误）。
//!
//! ## 组成
//!
//! - [`FailureExperience`]：一次失败经验（任务签名 `agent_id:tool_id`、根因标签、
//!   恢复动作、错误摘要、累计次数等）。
//! - [`TeamMemory`]：异步记忆接口（`record_failure` / `recall`）。
//! - 实现：
//!   - [`InMemoryTeamMemory`]：进程内聚合（单次运行内/测试）。
//!   - [`JsonFileTeamMemory`]：单文件 JSON（原子写），跨运行复用（CLI
//!     `Config.team.experience_file`）。
//!   - [`ExperienceBankTeamMemory`]：适配 `sisyphus-types::experience::ExperienceBank`
//!     （`sisyphus-mem::VectorExperienceBank` 实现），复用既有经验库/向量检索。
//!
//! ## 召回口径
//!
//! 按任务签名精确匹配（`agent_id:tool_id`），按累计失败次数降序、任务签名升序
//! 排序后截断到上限（默认 [`DEFAULT_RECALL_LIMIT`]）。建议文本由根因分类确定性
//! 映射（[`advice_for`]），不调用 LLM，保证离线可复现。

use super::error::TeamError;
use super::recovery::{classify_failure, recovery_action};
use super::TaskResult;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// 注入到任务参数中的失败经验提示键（`args["_failure_hints"]`）。
pub const FAILURE_HINTS_ARG_KEY: &str = "_failure_hints";

/// 单次召回返回的默认上限。
pub const DEFAULT_RECALL_LIMIT: usize = 3;

/// 错误摘要最大字符数（避免记忆文件无限膨胀）。
const MAX_ERROR_CHARS: usize = 240;

/// 记忆文件格式版本。
const MEMORY_FILE_SCHEMA_VERSION: u32 = 1;

fn default_occurrences() -> u32 {
    1
}

fn default_schema_version() -> u32 {
    MEMORY_FILE_SCHEMA_VERSION
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 失败经验条目的稳定主键：`agent_id:tool_id`。
pub fn task_key(agent_id: &str, tool_id: &str) -> String {
    format!("{agent_id}:{tool_id}")
}

/// 截断并规范化错误摘要（按字符边界截断，超长追加省略号）。
fn truncate_error(message: &str) -> String {
    let trimmed = message.trim();
    let mut out = String::new();
    for (idx, ch) in trimmed.chars().enumerate() {
        if idx >= MAX_ERROR_CHARS {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// 根因标签 → 确定性建议文本（不调用 LLM）。
///
/// 未知标签（例如手写/旧版本数据）落到兜底建议，不 panic。
pub fn advice_for(failure_kind: &str) -> &'static str {
    match failure_kind {
        "workspace_impact" => {
            "上次因工作区变更被判失效；执行前先复核输入/依赖文件是否已更新，必要时缩小重跑范围。"
        },
        "timeout" => "上次执行超时；缩小任务范围或拆分后再执行，避免同样的大范围调用。",
        "transient" => "上次为瞬时故障；可重试，建议退避后再执行并保持幂等假设。",
        "deterministic" => {
            "上次为确定性失败（权限/参数/工具不存在等）；不要盲目重试，先修正参数/权限或改派其他 agent/tool。"
        },
        _ => "上次失败根因未识别；先查看错误摘要再决定是否重试。",
    }
}

/// 一条失败经验（按任务签名聚合）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureExperience {
    /// 任务签名：`agent_id:tool_id`（召回匹配键）。
    pub task_key: String,
    /// 执行方 agent id。
    pub agent_id: String,
    /// 工具 id。
    pub tool_id: String,
    /// 根因分类标签（[`super::FailureKind::label`]）。
    pub failure_kind: String,
    /// 标准化恢复动作标签（[`super::RecoveryAction::label`]）。
    pub recovery_action: String,
    /// 最后一次失败的错误摘要（截断）。
    pub error: String,
    /// 累计失败次数。
    #[serde(default = "default_occurrences")]
    pub occurrences: u32,
    /// 最后一次失败所在任务 id。
    #[serde(default)]
    pub task_id: String,
    /// 最后一次失败所属 goal id。
    #[serde(default)]
    pub goal_id: String,
    /// 最后一次记录时间（毫秒，UNIX epoch）。
    #[serde(default)]
    pub timestamp_ms: u64,
}

impl FailureExperience {
    /// 从失败任务结果构造经验（成功结果或无法分类时返回 `None`）。
    ///
    /// 根因分类复用 [super::recovery::classify_failure]，与恢复决策表同一口径。
    pub fn from_result(goal_id: &str, tool_id: &str, result: &TaskResult) -> Option<Self> {
        let kind = classify_failure(result)?;
        let action = recovery_action(kind);
        Some(Self {
            task_key: task_key(&result.agent_id, tool_id),
            agent_id: result.agent_id.clone(),
            tool_id: tool_id.to_string(),
            failure_kind: kind.label().to_string(),
            recovery_action: action.label().to_string(),
            error: truncate_error(result.error.as_deref().unwrap_or_default()),
            occurrences: 1,
            task_id: result.task_id.clone(),
            goal_id: goal_id.to_string(),
            timestamp_ms: now_ms(),
        })
    }
}

/// 召回并注入给任务的失败经验提示（`args["_failure_hints"]` 的元素）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureHint {
    /// 任务签名：`agent_id:tool_id`。
    pub task_key: String,
    /// 根因分类标签。
    pub failure_kind: String,
    /// 标准化恢复动作标签。
    pub recovery_action: String,
    /// 最近一次失败的错误摘要。
    pub error: String,
    /// 累计失败次数。
    pub occurrences: u32,
    /// 面向执行方的确定性建议。
    pub advice: String,
}

impl FailureHint {
    /// 由聚合后的经验生成提示。
    pub fn from_experience(exp: &FailureExperience) -> Self {
        Self {
            task_key: exp.task_key.clone(),
            failure_kind: exp.failure_kind.clone(),
            recovery_action: exp.recovery_action.clone(),
            error: exp.error.clone(),
            occurrences: exp.occurrences,
            advice: advice_for(&exp.failure_kind).to_string(),
        }
    }
}

/// 记忆召回查询：按任务签名精确匹配。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureQuery {
    pub agent_id: String,
    pub tool_id: String,
    pub limit: usize,
}

impl FailureQuery {
    pub fn new(agent_id: impl Into<String>, tool_id: impl Into<String>) -> Self {
        Self {
            agent_id: agent_id.into(),
            tool_id: tool_id.into(),
            limit: DEFAULT_RECALL_LIMIT,
        }
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// 查询对应的任务签名。
    pub fn key(&self) -> String {
        task_key(&self.agent_id, &self.tool_id)
    }
}

/// 团队失败经验记忆接口（M2.3）。
#[async_trait]
pub trait TeamMemory: Send + Sync {
    /// 记录一条失败经验；同任务签名按累计次数聚合。
    async fn record_failure(&self, experience: FailureExperience) -> Result<(), TeamError>;

    /// 召回与查询任务签名匹配的历史失败经验（按累计次数降序、签名升序）。
    async fn recall(&self, query: &FailureQuery) -> Result<Vec<FailureHint>, TeamError>;
}

type ExperienceMap = HashMap<String, FailureExperience>;

/// 把新经验合并进按任务签名索引的表：已存在则累计次数并覆盖最新错误/根因。
fn merge_experience(map: &mut ExperienceMap, incoming: FailureExperience) {
    let added = incoming.occurrences.max(1);
    match map.get_mut(&incoming.task_key) {
        Some(existing) => {
            existing.agent_id = incoming.agent_id;
            existing.tool_id = incoming.tool_id;
            existing.failure_kind = incoming.failure_kind;
            existing.recovery_action = incoming.recovery_action;
            existing.error = incoming.error;
            existing.occurrences = existing.occurrences.saturating_add(added);
            existing.task_id = incoming.task_id;
            existing.goal_id = incoming.goal_id;
            existing.timestamp_ms = incoming.timestamp_ms;
        },
        None => {
            let mut exp = incoming;
            exp.occurrences = added;
            map.insert(exp.task_key.clone(), exp);
        },
    }
}

/// 从经验表生成召回提示：签名精确匹配 → 次数降序/签名升序 → 截断。
fn hints_from_map(map: &ExperienceMap, query: &FailureQuery) -> Vec<FailureHint> {
    let key = query.key();
    let mut hints: Vec<FailureHint> =
        map.values().filter(|e| e.task_key == key).map(FailureHint::from_experience).collect();
    hints.sort_by(|a, b| {
        b.occurrences.cmp(&a.occurrences).then_with(|| a.task_key.cmp(&b.task_key))
    });
    let limit = query.limit.max(1);
    hints.truncate(limit);
    hints
}

/// 进程内失败经验记忆（单次运行内复用 / 测试用）。
#[derive(Debug, Default)]
pub struct InMemoryTeamMemory {
    experiences: RwLock<ExperienceMap>,
}

impl InMemoryTeamMemory {
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前经验快照（按任务签名排序，便于测试与审计）。
    pub fn snapshot(&self) -> Vec<FailureExperience> {
        let map = self.experiences.read().unwrap_or_else(PoisonError::into_inner);
        let mut all: Vec<FailureExperience> = map.values().cloned().collect();
        all.sort_by(|a, b| a.task_key.cmp(&b.task_key));
        all
    }
}

#[async_trait]
impl TeamMemory for InMemoryTeamMemory {
    async fn record_failure(&self, experience: FailureExperience) -> Result<(), TeamError> {
        let mut map = self.experiences.write().unwrap_or_else(PoisonError::into_inner);
        merge_experience(&mut map, experience);
        Ok(())
    }

    async fn recall(&self, query: &FailureQuery) -> Result<Vec<FailureHint>, TeamError> {
        let map = self.experiences.read().unwrap_or_else(PoisonError::into_inner);
        Ok(hints_from_map(&map, query))
    }
}

/// 记忆文件 JSON 结构。
#[derive(Debug, Serialize, Deserialize)]
struct TeamMemoryFile {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    experiences: Vec<FailureExperience>,
}

/// 单文件 JSON 失败经验记忆（跨运行复用；写入使用原子替换）。
#[derive(Debug)]
pub struct JsonFileTeamMemory {
    path: PathBuf,
    experiences: Mutex<ExperienceMap>,
}

impl JsonFileTeamMemory {
    /// 打开（或初始化）记忆文件。
    ///
    /// - 文件不存在：以空记忆启动（首次 `record_failure` 时创建）。
    /// - 文件损坏/不可读：返回 [`TeamError::Memory`]，由调用方决定是否降级（不静默重置）。
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, TeamError> {
        let path = path.into();
        let map = match std::fs::read(&path) {
            Ok(bytes) => {
                let file: TeamMemoryFile = serde_json::from_slice(&bytes).map_err(|e| {
                    TeamError::Memory(format!(
                        "failed to parse team memory file '{}': {e}",
                        path.display()
                    ))
                })?;
                file.experiences.into_iter().map(|e| (e.task_key.clone(), e)).collect()
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ExperienceMap::new(),
            Err(e) => {
                return Err(TeamError::Memory(format!(
                    "failed to read team memory file '{}': {e}",
                    path.display()
                )));
            },
        };
        Ok(Self {
            path,
            experiences: Mutex::new(map),
        })
    }

    /// 记忆文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 当前经验快照（按任务签名排序）。
    pub fn snapshot(&self) -> Vec<FailureExperience> {
        let map = self.experiences.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all: Vec<FailureExperience> = map.values().cloned().collect();
        all.sort_by(|a, b| a.task_key.cmp(&b.task_key));
        all
    }

    fn persist_locked(&self, map: &ExperienceMap) -> Result<(), TeamError> {
        let mut experiences: Vec<FailureExperience> = map.values().cloned().collect();
        experiences.sort_by(|a, b| a.task_key.cmp(&b.task_key));
        let file = TeamMemoryFile {
            schema_version: MEMORY_FILE_SCHEMA_VERSION,
            experiences,
        };
        let bytes = serde_json::to_vec_pretty(&file)
            .map_err(|e| TeamError::Memory(format!("failed to serialize team memory: {e}")))?;
        sisyphus_types::atomic_write::write_atomic(&self.path, &bytes).map_err(|e| {
            TeamError::Memory(format!(
                "failed to write team memory file '{}': {e}",
                self.path.display()
            ))
        })
    }
}

#[async_trait]
impl TeamMemory for JsonFileTeamMemory {
    async fn record_failure(&self, experience: FailureExperience) -> Result<(), TeamError> {
        let mut map = self.experiences.lock().unwrap_or_else(PoisonError::into_inner);
        merge_experience(&mut map, experience);
        self.persist_locked(&map)
    }

    async fn recall(&self, query: &FailureQuery) -> Result<Vec<FailureHint>, TeamError> {
        let map = self.experiences.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(hints_from_map(&map, query))
    }
}

/// 适配 `sisyphus_types::experience::ExperienceBank` 的团队记忆。
///
/// 每条经验写入为一条 `ExperienceTuple`：
/// `context_text` / `context_hash` / `action_id` 均为任务签名
/// `agent_id:tool_id`，`insight` 存 [`FailureExperience`] 的 JSON。
/// 召回时经 `ExperienceBank::query_similar` 检索后解码并本地聚合。
pub struct ExperienceBankTeamMemory {
    bank: Arc<dyn sisyphus_types::experience::ExperienceBank>,
    project_id: Option<String>,
}

impl ExperienceBankTeamMemory {
    pub fn new(
        bank: Arc<dyn sisyphus_types::experience::ExperienceBank>,
        project_id: Option<String>,
    ) -> Self {
        Self { bank, project_id }
    }

    /// 把经验映射为经验库元组（纯函数，便于单测）。
    pub fn tuple_from_experience(
        experience: &FailureExperience,
        project_id: Option<String>,
    ) -> serde_json::Result<sisyphus_types::experience::ExperienceTuple> {
        let insight = serde_json::to_string(experience)?;
        Ok(sisyphus_types::experience::ExperienceTuple {
            context_text: experience.task_key.clone(),
            context_hash: experience.task_key.clone(),
            action_id: experience.task_key.clone(),
            project_id,
            outcome_success: false,
            deviation_score: 1.0,
            cost: 0,
            timestamp: now_secs(),
            embedding: None,
            visual_embedding: None,
            insight: Some(insight),
            version: 0,
            vector_clock: Default::default(),
        })
    }

    /// 查询对象（纯函数，便于单测）。
    pub fn query_from_query(
        query: &FailureQuery,
        project_id: Option<String>,
    ) -> sisyphus_types::experience::ExperienceQuery {
        let key = query.key();
        sisyphus_types::experience::ExperienceQuery {
            query_text: key.clone(),
            context_hash: key.clone(),
            project_id,
            action_id: Some(key),
            visual_embedding: None,
            limit: query.limit.saturating_mul(4).max(query.limit),
        }
    }
}

#[async_trait]
impl TeamMemory for ExperienceBankTeamMemory {
    async fn record_failure(&self, experience: FailureExperience) -> Result<(), TeamError> {
        let tuple = Self::tuple_from_experience(&experience, self.project_id.clone())
            .map_err(|e| TeamError::Memory(format!("failed to encode failure experience: {e}")))?;
        self.bank
            .record(tuple)
            .await
            .map_err(|e| TeamError::Memory(format!("experience bank record failed: {e}")))
    }

    async fn recall(&self, query: &FailureQuery) -> Result<Vec<FailureHint>, TeamError> {
        let key = query.key();
        let bank_query = Self::query_from_query(query, self.project_id.clone());
        let results = self
            .bank
            .query_similar(bank_query)
            .await
            .map_err(|e| TeamError::Memory(format!("experience bank query failed: {e}")))?;

        let mut map: ExperienceMap = HashMap::new();
        for tuple in results {
            let Some(insight) = tuple.insight.as_deref() else {
                continue;
            };
            let Ok(exp) = serde_json::from_str::<FailureExperience>(insight) else {
                continue;
            };
            if exp.task_key != key {
                continue;
            }
            merge_experience(&mut map, exp);
        }
        Ok(hints_from_map(&map, query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn failed_result(task_id: &str, agent_id: &str, error: &str) -> TaskResult {
        TaskResult {
            task_id: task_id.into(),
            agent_id: agent_id.into(),
            success: false,
            output: None,
            error: Some(error.into()),
            duration_ms: 1,
        }
    }

    fn experience(agent: &str, tool: &str, kind: &str) -> FailureExperience {
        FailureExperience {
            task_key: task_key(agent, tool),
            agent_id: agent.into(),
            tool_id: tool.into(),
            failure_kind: kind.into(),
            recovery_action: recovery_action(match kind {
                "deterministic" => super::super::FailureKind::Deterministic,
                "timeout" => super::super::FailureKind::Timeout,
                "transient" => super::super::FailureKind::Transient,
                "workspace_impact" => super::super::FailureKind::WorkspaceImpact,
                _ => super::super::FailureKind::Unknown,
            })
            .label()
            .to_string(),
            error: "boom".into(),
            occurrences: 1,
            task_id: "t1".into(),
            goal_id: "g1".into(),
            timestamp_ms: 1,
        }
    }

    #[test]
    fn from_result_maps_root_cause_and_skips_success() {
        let failed = failed_result("t1", "coder", "permission denied for path");
        let exp = FailureExperience::from_result("g1", "builtin:file_write", &failed)
            .expect("failure should record");
        assert_eq!(exp.task_key, "coder:builtin:file_write");
        assert_eq!(exp.failure_kind, "deterministic");
        assert_eq!(exp.recovery_action, "give_up");
        assert_eq!(exp.occurrences, 1);

        let ok = TaskResult {
            task_id: "t2".into(),
            agent_id: "coder".into(),
            success: true,
            output: Some(json!({"ok": true})),
            error: None,
            duration_ms: 1,
        };
        assert!(FailureExperience::from_result("g1", "builtin:file_write", &ok).is_none());
    }

    #[test]
    fn error_summary_is_truncated_on_char_boundary() {
        let long = "错".repeat(MAX_ERROR_CHARS + 50);
        let failed = failed_result("t1", "coder", &long);
        let exp = FailureExperience::from_result("g1", "tool", &failed).expect("failure");
        let chars = exp.error.chars().count();
        assert_eq!(chars, MAX_ERROR_CHARS + 1, "240 字符 + 省略号");
        assert!(exp.error.ends_with('…'));
    }

    #[test]
    fn advice_is_deterministic_per_root_cause() {
        assert!(advice_for("deterministic").contains("不要盲目重试"));
        assert!(advice_for("timeout").contains("超时"));
        assert!(advice_for("transient").contains("重试"));
        assert!(advice_for("workspace_impact").contains("工作区变更"));
        assert!(advice_for("unknown").contains("未识别"));
        assert_eq!(advice_for("legacy-label"), advice_for("unknown"));
    }

    #[tokio::test]
    async fn in_memory_aggregates_and_recalls_exact_signature_only() {
        let memory = InMemoryTeamMemory::new();
        memory
            .record_failure(experience("coder", "builtin:file_write", "deterministic"))
            .await
            .expect("record 1");
        memory
            .record_failure(experience("coder", "builtin:file_write", "timeout"))
            .await
            .expect("record 2");
        memory
            .record_failure(experience("tester", "builtin:file_write", "transient"))
            .await
            .expect("record other agent");

        let hints =
            memory.recall(&FailureQuery::new("coder", "builtin:file_write")).await.expect("recall");
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].task_key, "coder:builtin:file_write");
        assert_eq!(hints[0].occurrences, 2, "同签名失败累计");
        assert_eq!(hints[0].failure_kind, "timeout", "保留最新根因");
        assert_eq!(hints[0].recovery_action, "retry");
        assert!(hints[0].advice.contains("超时"));

        let other = memory
            .recall(&FailureQuery::new("coder", "builtin:other_tool"))
            .await
            .expect("recall miss");
        assert!(other.is_empty(), "不同 tool 不应命中");

        let snap = memory.snapshot();
        assert_eq!(snap.len(), 2);
        assert!(snap.iter().any(|e| e.task_key == "tester:builtin:file_write"));
    }

    #[tokio::test]
    async fn json_file_memory_roundtrips_across_open() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("team-memory.json");

        {
            let memory = JsonFileTeamMemory::open(&path).expect("open empty");
            assert!(memory.snapshot().is_empty(), "文件不存在时为空记忆");
            memory
                .record_failure(experience("coder", "builtin:file_write", "transient"))
                .await
                .expect("record 1");
            memory
                .record_failure(experience("coder", "builtin:file_write", "transient"))
                .await
                .expect("record 2");
        }

        assert!(path.exists(), "记录后应落盘");
        let reopened = JsonFileTeamMemory::open(&path).expect("reopen");
        assert_eq!(reopened.snapshot().len(), 1);
        let hints = reopened
            .recall(&FailureQuery::new("coder", "builtin:file_write"))
            .await
            .expect("recall");
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].occurrences, 2, "跨 open 保留累计次数");

        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).expect("read file")).expect("json");
        assert_eq!(raw["schema_version"], 1);
        assert_eq!(raw["experiences"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn json_file_memory_reports_corrupt_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("broken.json");
        std::fs::write(&path, b"{not json").expect("write corrupt fixture");
        let err = JsonFileTeamMemory::open(&path).expect_err("corrupt file must error");
        assert!(
            err.to_string().contains("failed to parse team memory file"),
            "err={err}"
        );
    }

    /// 只存在于内存中的最小 ExperienceBank，用于验证适配层映射而不依赖数据库。
    #[derive(Default)]
    struct FakeBank {
        tuples: Mutex<Vec<sisyphus_types::experience::ExperienceTuple>>,
        last_query: Mutex<Option<sisyphus_types::experience::ExperienceQuery>>,
    }

    #[async_trait]
    impl sisyphus_types::experience::ExperienceBank for FakeBank {
        async fn record(
            &self,
            exp: sisyphus_types::experience::ExperienceTuple,
        ) -> Result<(), sisyphus_types::TypesError> {
            self.tuples.lock().unwrap_or_else(PoisonError::into_inner).push(exp);
            Ok(())
        }

        async fn query_similar(
            &self,
            query: sisyphus_types::experience::ExperienceQuery,
        ) -> Result<Vec<sisyphus_types::experience::ExperienceTuple>, sisyphus_types::TypesError>
        {
            let key = query.action_id.clone().unwrap_or_default();
            let hits: Vec<_> = self
                .tuples
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .filter(|t| t.action_id == key)
                .cloned()
                .collect();
            *self.last_query.lock().unwrap_or_else(PoisonError::into_inner) = Some(query);
            Ok(hits)
        }

        async fn export_version_vector(
            &self,
        ) -> Result<sisyphus_types::experience::ExperienceDigest, sisyphus_types::TypesError>
        {
            Ok(Default::default())
        }
    }

    #[tokio::test]
    async fn experience_bank_adapter_roundtrips_and_aggregates() {
        use sisyphus_types::experience::ExperienceBank as _;

        let bank = Arc::new(FakeBank::default());
        let memory = ExperienceBankTeamMemory::new(bank.clone(), Some("proj".into()));

        memory
            .record_failure(experience("coder", "builtin:file_write", "transient"))
            .await
            .expect("record 1");
        memory
            .record_failure(experience("coder", "builtin:file_write", "deterministic"))
            .await
            .expect("record 2");
        // 非团队经验（insight 非 FailureExperience JSON）应被忽略。
        let mut foreign = ExperienceBankTeamMemory::tuple_from_experience(
            &experience("coder", "builtin:file_write", "transient"),
            Some("proj".into()),
        )
        .expect("tuple");
        foreign.insight = Some("not-json".into());
        bank.record(foreign).await.expect("foreign record");

        let hints =
            memory.recall(&FailureQuery::new("coder", "builtin:file_write")).await.expect("recall");
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].occurrences, 2, "适配层按经验库条目累计");
        assert_eq!(hints[0].failure_kind, "deterministic");

        let last_query = bank
            .last_query
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .expect("query recorded");
        assert_eq!(
            last_query.action_id.as_deref(),
            Some("coder:builtin:file_write")
        );
        assert_eq!(last_query.project_id.as_deref(), Some("proj"));
        assert_eq!(last_query.query_text, "coder:builtin:file_write");
    }
}
