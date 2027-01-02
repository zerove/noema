//! TUI 应用的共享数据类型、状态 DTO 与视图枚举。

use std::time::{Duration, Instant};

use ratatui::style::Color;
use serde::{Deserialize, Serialize};

use crate::tui::theme;

// ── 技能市场 DTO ────────────────────────────────
#[derive(Debug, Clone, Serialize, Deserialize)]
/// Remote Skill Entry.
///
/// 对应桥接 `GET /api/skills/installed` 返回的 `SkillMetadata`。
/// `tags` 参与仪表盘统计：自编程注册的技能带 `self-programming` 与
/// `quality:<0-100>` 标签（见 `SelfProgrammingManager::register_skill`）。
pub struct RemoteSkillEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// 自编程技能的质量标签前缀。
const QUALITY_TAG_PREFIX: &str = "quality:";
/// 自编程注册的技能固定带此标签。
const SELF_PROGRAMMING_TAG: &str = "self-programming";

impl RemoteSkillEntry {
    /// 是否由自我编程循环注册。
    pub fn is_self_programmed(&self) -> bool {
        self.tags.iter().any(|t| t == SELF_PROGRAMMING_TAG)
            || self.author == "noema-self-programming"
    }

    /// 解析 `quality:<n>` 标签（越界值被忽略，返回 None）。
    pub fn quality_score(&self) -> Option<u16> {
        self.tags.iter().find_map(|t| {
            t.strip_prefix(QUALITY_TAG_PREFIX)
                .and_then(|n| n.trim().parse::<u16>().ok())
                .filter(|n| *n <= 100)
        })
    }
}

/// 已安装技能集合的自编程统计快照。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SelfProgrammingStats {
    /// 由自编程循环注册的技能数量。
    pub self_programmed: usize,
    /// 这些技能质量标签的均值（无标签时为 None）。
    pub average_quality: Option<u16>,
}

impl SelfProgrammingStats {
    /// 从已安装技能列表计算统计。
    pub(crate) fn from_skills(skills: &[RemoteSkillEntry]) -> Self {
        let scores: Vec<u16> = skills
            .iter()
            .filter(|s| s.is_self_programmed())
            .filter_map(|s| s.quality_score())
            .collect();
        let self_programmed = skills.iter().filter(|s| s.is_self_programmed()).count();
        let average_quality = if scores.is_empty() {
            None
        } else {
            let sum: u32 = scores.iter().map(|s| u32::from(*s)).sum();
            Some((sum / scores.len() as u32) as u16)
        };
        Self {
            self_programmed,
            average_quality,
        }
    }
}

// ── 工作区 DTO ────────────────────────────────────
#[derive(Debug, Clone, Serialize, Deserialize)]
/// Workspace Entry.
pub struct WorkspaceEntry {
    pub id: String,
    pub name: String,
    pub project_id: String,
}

// ── 日志条目（供后台与 shell 使用） ─────────────

#[derive(Debug, Clone)]
pub(crate) struct TraceEvent {
    pub node_id: String,
    pub status: String,
    pub output: Option<String>,
    pub fuel: i64,
    pub duration: i64,
}

/// 来自桥接的流式执行事件，显示在会话视图中。
#[derive(Debug, Clone)]
pub(crate) struct StreamEvent {
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone)]
/// Log Entry.
pub enum LogEntry {
    Info(String),
    Success(String),
    Warn(String),
    Error(String),
}

impl LogEntry {
    pub(crate) fn entry_text(&self) -> &str {
        match self {
            LogEntry::Info(t) | LogEntry::Success(t) | LogEntry::Warn(t) | LogEntry::Error(t) => {
                t.as_str()
            },
        }
    }
}

// ── Toast 通知 ────────────────────────────────

#[derive(Debug, Clone)]
pub(crate) enum ToastKind {
    Success,
    Info,
}

#[derive(Debug, Clone)]
pub(crate) struct Toast {
    pub kind: ToastKind,
    pub message: String,
    pub created_at: Instant,
}

impl Toast {
    pub(super) fn new(kind: ToastKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            created_at: Instant::now(),
        }
    }

    pub(crate) fn style(&self, theme: &theme::Theme) -> (Color, Color) {
        match self.kind {
            ToastKind::Success => (Color::Black, theme.success),
            ToastKind::Info => (Color::Black, theme.primary),
        }
    }
}

pub(super) const MAX_TOASTS: usize = 5;
pub(super) const TOAST_DURATION: Duration = Duration::from_secs(4);

// ── 视图（路由） ───────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum View {
    Home,
    Session,
    Dashboard,
    Topology,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct BoulderState {
    pub active_session_id: Option<String>,
    pub active_view: View,
    pub session_scroll: usize,
    pub session_filter: String,
    pub lsp_language: String,
    pub lsp_server: String,
    pub theme_mode: theme::ThemeMode,
    pub last_updated: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Input,
    Select,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DevFocus {
    Goal,
    Context,
    VerifyCmd,
    VerifyFixAttempts,
    Parallel,
    Resume,
    Run,
}
