//! CLI 权限规则与审批审计。
//!
//! ## 规则文件
//!
//! 默认按以下顺序解析规则文件（U+2265 表示优先）：显式路径 ≥ 数据目录
//! `<data-dir>/.noema-permissions.json`（存在时）≥ 当前工作目录
//! `./.noema-permissions.json`（兼容旧口径，如 `scripts/l3-dev-permission-check.sh`）。
//! 规则文件不存在时视为空规则（与既有行为一致），不会报错。
//! 格式为数组：
//!
//! ```json
//! [
//!   { "pattern": "exec", "permission": "ask" },
//!   { "pattern": "builtin:*", "permission": "allow" },
//!   { "pattern": "jcode/*", "permission": "deny" }
//! ]
//! ```
//!
//! `pattern` 使用 glob 语法（`*`、`?`、`[...]`），按**声明顺序**匹配，首条命中生效。
//! 语法非法的 pattern 退化为精确字符串比较，不会静默放行。
//!
//! ## 与工具轨的关系（同一规则文件不可两轨等价复用）
//!
//! 还存在工具轨 [`noema_tools_system::permissions`]：其
//! `check_permission` 用子串包含（`tool_name.contains(pattern)`）而非 glob
//! 匹配、首条命中胜出、无命中默认 `Allow`；`Ask` 在该轨无交互通道、按拒绝
//! 处理（`auto_approve` 时除外），危险工具默认是显式 `Deny` 而非本轨的
//! 可交互 `Ask`。[`CliPermission::to_tool_rules`] 只做格式转换（pattern
//! 原样、permission 枚举直映），两轨的匹配口径与 `Ask` 后果、危险默认
//! 仍不同，含 glob 特殊字符的 pattern 在两轨可能判出不同结果。
//!
//! ## 默认判定
//!
//! - 未命中任何规则且工具属于 [`DANGEROUS_TOOLS`] → `ask`（需要人工确认）。
//! - 其余情况 → `allow`（保持既有行为的向后兼容）。
//!
//! ## 审计
//!
//! 每次判定（含交互式确认结果）以 JSONL 追加到
//! `<data-dir>/audit/permissions.jsonl`；可用 `NOEMA_PERMISSION_AUDIT`
//! 指定文件，或用 `noema permission audit` 查看。

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 未显式配置时默认需要人工确认的工具。
pub const DANGEROUS_TOOLS: &[&str] = &["exec", "bash", "bash_exec", "builtin:bash_exec", "shell"];

/// 权限判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// 允许执行。
    Allow,
    /// 拒绝执行。
    Deny,
    /// 需要人工确认。
    Ask,
}

impl Decision {
    /// 用于审计与展示的稳定字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
            Self::Ask => "ask",
        }
    }

    /// 转换为 `Option<bool>` 形式（`Ask` → `None`），兼容既有调用方。
    pub fn as_optional_bool(self) -> Option<bool> {
        match self {
            Self::Allow => Some(true),
            Self::Deny => Some(false),
            Self::Ask => None,
        }
    }
}

/// 判定来源，写入审计便于解释"为什么是这个结果"。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionSource {
    /// 命中规则，附带原始 pattern。
    Rule(String),
    /// 危险工具默认询问。
    DangerousDefault,
    /// 默认允许。
    Default,
}

impl DecisionSource {
    /// 审计中的字符串形式。
    pub fn as_audit_str(&self) -> String {
        match self {
            Self::Rule(pattern) => format!("rule:{pattern}"),
            Self::DangerousDefault => "dangerous-default".to_string(),
            Self::Default => "default".to_string(),
        }
    }
}

/// 一次判定的完整结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDecision {
    /// 判定结果。
    pub decision: Decision,
    /// 判定来源。
    pub source: DecisionSource,
}

impl PermissionDecision {
    /// 兼容既有 `check()` 语义。
    pub fn as_optional_bool(&self) -> Option<bool> {
        self.decision.as_optional_bool()
    }
}

/// 一条权限审计记录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionAuditEntry {
    /// RFC3339 时间戳（UTC）。
    pub ts: String,
    /// 被检查的工具 ID。
    pub tool: String,
    /// 规则判定：`allow` / `deny` / `ask`。
    pub decision: String,
    /// 判定来源：`rule:<pattern>` / `dangerous-default` / `default`。
    pub source: String,
    /// 最终结果：`allowed` / `denied` / `asked-approved` / `asked-denied` / `asked-unanswered`。
    pub resolved: String,
    /// 执行时的工作目录。
    pub cwd: String,
    /// 当前用户（读取 `USER`）。
    pub user: Option<String>,
}

/// 从配置文件加载规则的 CLI 权限存储。
#[derive(Debug, Default, Clone)]
pub struct CliPermission {
    rules: Vec<Rule>,
    audit_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct Rule {
    pattern: String,
    permission: crate::tools::Permission,
    glob: Option<glob::Pattern>,
}

impl CliPermission {
    /// 从 JSON 配置文件加载权限规则。
    ///
    /// `Some(path)` 表示显式指定路径（语义不变：不存在时为空规则）；
    /// `None` 时走默认解析：数据目录未传入时回退当前工作目录
    /// `./.noema-permissions.json`（旧口径）。
    pub fn load(path: Option<PathBuf>) -> Result<Self> {
        let cwd = PathBuf::from(".");
        Self::load_from_path(resolve_permission_config_path(path.as_deref(), None, &cwd))
    }

    /// 带数据目录的加载入口：规则文件解析顺序为
    /// 数据目录下 `.noema-permissions.json`（存在时）优先，
    /// 不存在则回退当前工作目录同名文件（兼容旧脚本口径）。
    /// 两处皆不存在时为空规则，与 [`load`](Self::load) 的 `None` 行为一致。
    pub fn load_with_data_dir(data_dir: &Path) -> Result<Self> {
        let cwd = PathBuf::from(".");
        Self::load_from_path(resolve_permission_config_path(None, Some(data_dir), &cwd))
    }

    fn load_from_path(config_path: PathBuf) -> Result<Self> {
        let mut this = Self {
            rules: Vec::new(),
            audit_path: None,
        };

        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)
                .context("Failed to read permission config")?;
            let raw: Vec<RawRule> =
                serde_json::from_str(&content).context("Failed to parse permission config")?;
            for r in raw {
                let permission = match r.permission.to_lowercase().as_str() {
                    "allow" => crate::tools::Permission::Allow,
                    "deny" => crate::tools::Permission::Deny,
                    "ask" => crate::tools::Permission::Ask,
                    other => anyhow::bail!("Unknown permission value: {other}"),
                };
                let glob = glob::Pattern::new(&r.pattern).ok();
                this.rules.push(Rule {
                    pattern: r.pattern,
                    permission,
                    glob,
                });
            }
        }

        Ok(this)
    }

    /// 指定审计日志文件路径（默认由环境变量或 `.noema/audit` 推导）。
    pub fn with_audit_path(mut self, path: PathBuf) -> Self {
        self.audit_path = Some(path);
        self
    }

    /// 当前审计日志路径。
    pub fn audit_path(&self) -> PathBuf {
        self.audit_path.clone().unwrap_or_else(default_audit_path)
    }

    /// 规则数量（便于诊断输出）。
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// 把已解析规则按原顺序转成工具轨可用的 [`crate::tools::PermissionRules`]。
    ///
    /// pattern 原样保留、permission 枚举直映：两轨的 `Permission` 是同一
    /// 类型（`noema_tools_core::Permission`，经 `crate::tools` 再导出），
    /// 故无需映射层。注意这只是格式转换，判定语义并不等价：工具轨
    /// `check_permission` 用子串匹配而非 glob，`Ask` 后果与危险默认也不同
    /// （见文件头「与工具轨的关系」）。
    pub fn to_tool_rules(&self) -> crate::tools::PermissionRules {
        self.rules.iter().map(|rule| (rule.pattern.clone(), rule.permission.clone())).collect()
    }

    /// 完整判定：规则 → 危险默认 → 默认允许。
    pub fn evaluate(&self, tool_name: &str) -> PermissionDecision {
        for rule in &self.rules {
            let matched = match &rule.glob {
                Some(pattern) => pattern.matches(tool_name),
                // 非法 glob 退化为精确比较，避免"写错的规则等于放行"
                None => rule.pattern == tool_name,
            };
            if matched {
                return PermissionDecision {
                    decision: match rule.permission {
                        crate::tools::Permission::Allow => Decision::Allow,
                        crate::tools::Permission::Deny => Decision::Deny,
                        crate::tools::Permission::Ask => Decision::Ask,
                    },
                    source: DecisionSource::Rule(rule.pattern.clone()),
                };
            }
        }

        if is_dangerous(tool_name) {
            return PermissionDecision {
                decision: Decision::Ask,
                source: DecisionSource::DangerousDefault,
            };
        }

        PermissionDecision {
            decision: Decision::Allow,
            source: DecisionSource::Default,
        }
    }

    /// 检查工具是否被允许。允许时返回 `Some(true)`，拒绝时返回 `Some(false)`，
    /// 需要询问时返回 `None`。
    pub fn check(&self, tool_name: &str) -> Option<bool> {
        self.evaluate(tool_name).as_optional_bool()
    }

    /// 记录一次判定结果（append JSONL）。写入失败只告警，不影响主流程。
    pub fn record_decision(&self, tool: &str, decision: &PermissionDecision, resolved: &str) {
        if let Err(err) = self.append_audit(tool, decision, resolved) {
            eprintln!(
                "warning: 权限审计写入失败（{}）: {err}",
                self.audit_path().display()
            );
        }
    }

    fn append_audit(
        &self,
        tool: &str,
        decision: &PermissionDecision,
        resolved: &str,
    ) -> Result<()> {
        let path = self.audit_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("创建审计目录失败: {}", parent.display()))?;
        }
        let entry = PermissionAuditEntry {
            ts: noema_time::now_iso(),
            tool: tool.to_string(),
            decision: decision.decision.as_str().to_string(),
            source: decision.source.as_audit_str(),
            resolved: resolved.to_string(),
            cwd: std::env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "<unknown>".to_string()),
            user: std::env::var("USER").ok(),
        };
        let line = serde_json::to_string(&entry).context("序列化审计记录失败")?;
        use std::io::Write;
        // 行内容与换行**一次**写出：分两次 write 时，并发追加方可能插在
        // 中间（O_APPEND 只保证单次 write 的原子性），产出
        // `{"a":1}{"b":2}` 这种非法 JSONL 行，审计查询随之失效。
        let mut payload = line.into_bytes();
        payload.push(b'\n');
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("打开审计文件失败: {}", path.display()))?;
        file.write_all(&payload).context("写入审计记录失败")
    }
}

/// 交互式确认：判定 → 记录审计 → `Allow` 静默通过、`Deny` 直接失败、
/// `Ask` 在终端提示 `[Y/n]`（默认同意）。
///
/// CLI 侧所有“可能执行任意命令”的入口都应走这里，保证审计口径一致，
/// 而不是让不同入口各自复制一份提示逻辑。
pub fn require_tool(perms: &CliPermission, tool: &str) -> Result<()> {
    require_tool_with(perms, tool, false)
}

/// shell 工具命令内容护栏（M2.2）：灾难性命令一律拒绝，优先于工具级
/// allow 规则与 `--yes`。通过后委托 [`require_tool_with`] 做工具级判定。
///
/// 审计口径：命中护栏时记录 `decision=deny`、`source=rule:guardrail:<pattern>`、
/// `resolved=guardrail-denied`。
pub fn require_command_with(
    perms: &CliPermission,
    tool: &str,
    command: &str,
    auto_approve: bool,
) -> Result<()> {
    if crate::tools::permissions::is_shell_tool_name(tool) {
        if let Some(hit) = crate::tools::permissions::detect_dangerous_shell_command(command) {
            let decision = PermissionDecision {
                decision: Decision::Deny,
                source: DecisionSource::Rule(format!("guardrail:{}", hit.pattern)),
            };
            perms.record_decision(tool, &decision, "guardrail-denied");
            anyhow::bail!(
                "Permission denied: dangerous shell command blocked by guardrail ({}: {}); \
                 run it manually outside Noema if intended",
                hit.pattern,
                hit.reason
            );
        }
    }
    require_tool_with(perms, tool, auto_approve)
}

/// 同 [`require_tool`]，但可显式自动放行 `Ask` 判定（`--yes`）。
///
/// 非交互场景（脚本 / CI）没有人工确认的渠道：要么显式 `--yes`，要么 fail-safe
/// 拒绝。显式 deny 规则仍然优先，`--yes` 不会绕过它。
pub fn require_tool_with(perms: &CliPermission, tool: &str, auto_approve: bool) -> Result<()> {
    use std::io::Write;

    let decision = perms.evaluate(tool);
    match decision.decision {
        Decision::Allow => {
            perms.record_decision(tool, &decision, "allowed");
            Ok(())
        },
        Decision::Deny => {
            perms.record_decision(tool, &decision, "denied");
            if tool == "exec" {
                anyhow::bail!("Permission denied: shell execution is blocked by config");
            }
            anyhow::bail!("Permission denied: {tool} is blocked by config");
        },
        Decision::Ask => {
            if auto_approve {
                perms.record_decision(tool, &decision, "asked-approved");
                return Ok(());
            }
            let label = if tool == "exec" {
                "shell execution"
            } else {
                tool
            };
            eprint!("⚠  Allow {label}? [Y/n] ");
            let _ = std::io::stderr().flush();
            let mut buf = String::new();
            let read = std::io::stdin().read_line(&mut buf);
            match parse_approval(read, &buf) {
                Approval::Approved => {
                    perms.record_decision(tool, &decision, "asked-approved");
                    Ok(())
                },
                Approval::Denied => {
                    perms.record_decision(tool, &decision, "asked-denied");
                    if tool == "exec" {
                        anyhow::bail!("Shell execution denied by user");
                    }
                    anyhow::bail!("{tool} denied by user");
                },
                Approval::Unanswered => {
                    perms.record_decision(tool, &decision, "asked-unanswered");
                    anyhow::bail!(
                        "No interactive input available to approve {tool} (stdin reached EOF)"
                    );
                },
            }
        },
    }
}

/// 一次审批应答的判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    /// 同意（显式 y/yes，或直接回车 —— 提示是 `[Y/n]`，默认同意）。
    Approved,
    /// 明确拒绝（n / no / 其它文本）。
    Denied,
    /// 没有可用的应答（读取出错，或 stdin 已 EOF）。
    Unanswered,
}

/// 把「读 stdin 的结果 + 读到的内容」解析成审批结论。
///
/// 关键点：**EOF（读到 0 字节）不等于「回车同意」**。stdin 已结束时 `buf` 为空串，
/// 若按「空 = 同意」处理，`noema exec "..." < /dev/null` 这类非交互调用会
/// **静默放行**危险命令。EOF 必须 fail-safe 拒绝。
pub fn parse_approval(read: std::io::Result<usize>, buf: &str) -> Approval {
    match read {
        Err(_) => Approval::Unanswered,
        Ok(0) => Approval::Unanswered,
        Ok(_) => {
            let answer = buf.trim().to_lowercase();
            if answer.is_empty() || answer == "y" || answer == "yes" {
                Approval::Approved
            } else {
                Approval::Denied
            }
        },
    }
}

/// 读取审计日志（最近 `limit` 条，按时间顺序返回）。
pub fn read_audit(path: &Path, limit: usize) -> Result<Vec<PermissionAuditEntry>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("读取审计文件失败: {}", path.display()))?;
    let mut entries: Vec<PermissionAuditEntry> = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let entry: PermissionAuditEntry = serde_json::from_str(line)
            .with_context(|| format!("第 {} 行不是合法审计记录", idx + 1))?;
        entries.push(entry);
    }
    if entries.len() > limit {
        entries.drain(..entries.len() - limit);
    }
    Ok(entries)
}

fn is_dangerous(tool_name: &str) -> bool {
    DANGEROUS_TOOLS.contains(&tool_name)
}

/// 规则文件名（数据目录与当前工作目录共用同一文件名）。
const PERMISSION_FILE_NAME: &str = ".noema-permissions.json";

/// 规则文件路径解析（纯函数，仅依赖入参所指路径是否存在）：
/// 显式路径 ≥ 数据目录下同名文件（存在时）≥ 当前工作目录下同名文件。
/// 无显式路径与数据目录时即旧的当前工作目录口径，保证向后兼容。
fn resolve_permission_config_path(
    explicit: Option<&Path>,
    data_dir: Option<&Path>,
    cwd: &Path,
) -> PathBuf {
    if let Some(path) = explicit {
        return path.to_path_buf();
    }
    if let Some(dir) = data_dir {
        let candidate = dir.join(PERMISSION_FILE_NAME);
        if candidate.exists() {
            return candidate;
        }
    }
    cwd.join(PERMISSION_FILE_NAME)
}

fn default_audit_path() -> PathBuf {
    if let Some(path) = std::env::var_os("NOEMA_PERMISSION_AUDIT") {
        return PathBuf::from(path);
    }
    let base = std::env::var_os("NOEMA_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".noema"));
    base.join("audit").join("permissions.jsonl")
}

#[derive(serde::Deserialize)]
struct RawRule {
    pattern: String,
    permission: String,
}

#[cfg(test)]
mod tests;
