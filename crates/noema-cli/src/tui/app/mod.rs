use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::bridge::SopInfo;
use crate::tui::dialog::Dialog;

use super::helpers;
use super::theme;

mod actions;
mod boulder;
mod events;
mod palette;
mod types;

pub(crate) use palette::*;
pub(crate) use types::*;

// ── 应用状态 ────────────────────────────────────────────

pub(crate) struct App {
    // 同步
    pub(crate) data_dir: PathBuf,
    pub(crate) boulder_path: PathBuf,
    pub(crate) boulder_loaded: bool,
    pub(crate) boulder_dirty: bool,
    pub(crate) boulder_save_tick: u32,
    pub(crate) bridge_address: String,
    /// Base URL for the bridge's REST API. Distinct from `bridge_address`,
    /// which is the gRPC endpoint (different port, and already carries a
    /// scheme — prefixing it again produced `http://http://...`).
    pub(crate) rest_base: String,
    pub(crate) bridge_client: Option<crate::bridge::BridgeClient>,

    // 路由
    pub(crate) view: View,

    // 主页
    pub(crate) home_input: String,
    pub(crate) home_cursor: usize,
    pub(crate) home_placeholder_idx: usize,

    // 会话
    pub(crate) sessions: Vec<crate::tools::Session>,
    pub(crate) session_filter: String,
    pub(crate) session_sel: usize,
    pub(crate) session_detail: Option<crate::tools::Session>,
    /// 续接时读回的检查点摘要（如实呈现，无检查点也写明）；会话变更时清空防残留。
    pub(crate) session_checkpoint_summary: Option<String>,
    pub(crate) session_detail_scroll: usize,
    pub(crate) session_dirty: bool,
    pub(crate) session_input: String,
    pub(crate) session_cursor: usize,
    pub(crate) session_mode: Mode,
    pub(crate) session_suggestions: Vec<String>,

    // 共享日志 / 命令历史
    pub(crate) log: Vec<LogEntry>,
    pub(crate) scroll: usize,
    pub(crate) notification: Option<(String, Instant)>,
    pub(crate) history: Vec<String>,
    pub(crate) history_idx: Option<usize>,
    pub(crate) exit_requested: bool,
    pub(crate) exit_immediately: bool,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) dialog_sel: usize,
    pub(crate) dialog_query: String,
    pub(crate) help_scroll: usize,

    // 待办数据（对话框状态）
    pub(crate) todo_items: Vec<crate::tools::TodoItem>,
    pub(crate) todo_sel: usize,
    pub(crate) todo_dirty: bool,
    pub(crate) todo_adding: String,

    // LSP 数据（对话框状态）
    pub(crate) lsp_diagnostics: Vec<crate::tools::lsp::LspDiagnostic>,
    pub(crate) lsp_status: String,
    pub(crate) lsp_language: String,
    pub(crate) lsp_server: String,
    pub(crate) lsp_scroll: usize,

    // SOP 数据（对话框状态）
    pub(crate) sop_sops: Vec<SopInfo>,
    pub(crate) sop_sel: usize,
    pub(crate) sop_status: String,
    pub(crate) sop_result: Option<String>,
    pub(crate) sop_trace: Vec<TraceEvent>,
    pub(crate) sop_trace_scroll: usize,
    pub(crate) sop_trace_detail: Option<String>,
    pub(crate) sop_query: String,

    // 认知追踪（可解释性）数据
    pub(crate) cog_trace: Vec<super::background::CognitiveTraceRow>,
    pub(crate) cog_trace_scroll: usize,
    pub(crate) cog_trace_detail: Option<String>,
    pub(crate) cog_trace_status: String,
    /// true = SQL 持久化历史（跨会话），false = 内存热缓冲。
    pub(crate) cog_trace_history_mode: bool,
    // 认知决策健康摘要（跨会话聚合）
    pub(crate) cog_summary: Option<super::background::CognitiveSummaryRow>,
    pub(crate) cog_summary_status: String,

    // bridge `/health/deep` 启动健康度数据（阶段 7.1）
    pub(crate) health_all_ok: bool,
    pub(crate) health_components: serde_json::Map<String, serde_json::Value>,
    pub(crate) health_status: String,
    pub(crate) health_scroll: usize,
    pub(crate) health_last_refresh: Option<std::time::Instant>,
    /// 认知阶段成本快照（/api/cognitive/stage-metrics，P1 可观测）
    pub(crate) cognitive_stage_metrics: Vec<super::background::CognitiveStageMetricRow>,
    /// 共享 HTTP 客户端运行时统计（/api/http-client/stats）
    pub(crate) http_client_stats: Option<super::background::HttpClientStatsRow>,
    pub(crate) http_client_stats_status: String,

    // 路线图数据（对话框状态）
    pub(crate) roadmap_projection: Option<String>,
    pub(crate) roadmap_bottlenecks: Option<String>,
    pub(crate) roadmap_status: String,
    pub(crate) roadmap_scroll: usize,
    #[expect(dead_code)]
    pub(crate) roadmap_sel: usize,
    #[expect(dead_code)]
    pub(crate) proposal_sel: usize,
    pub(crate) skill_market_available: Vec<RemoteSkillEntry>,
    pub(crate) skill_market_installed: Vec<RemoteSkillEntry>,
    pub(crate) skill_market_sel: usize,
    pub(crate) skill_market_status: String,
    pub(crate) workspaces: Vec<WorkspaceEntry>,
    pub(crate) workspace_sel: usize,
    pub(crate) workspace_status: String,
    pub(crate) pending_op: Option<tokio::sync::oneshot::Receiver<crate::tui::background::BgOp>>,
    /// 开发 Agent 运行句柄（T2.1 MVP）：结果接收 + 审批队列 + 应答通道。
    pub(crate) pending_dev: Option<crate::tui::background::DevRunHandle>,
    /// 待审批的工具调用（T2.2）：来自审批 broker 的请求（含应答通道）。
    pub(crate) pending_tool_approval: Option<crate::approval::ApprovalRequest>,

    // 命令面板
    pub(crate) palette_open: bool,
    pub(crate) palette_query: String,
    pub(crate) palette_sel: usize,

    // 斜杠命令补全
    pub(crate) slash_completion_open: bool,
    pub(crate) slash_completion_sel: usize,

    // 自动刷新
    #[expect(dead_code)]
    pub(crate) last_refresh: Instant,
    pub(crate) event_rx: Option<tokio::sync::mpsc::Receiver<crate::tui::background::BgOp>>,
    pub(crate) is_pending: bool,
    pub(crate) pending_spin: u8,

    // 其他
    pub(crate) confirm_delete: Option<String>,
    pub(crate) expanded_thoughts: HashSet<usize>,
    pub(crate) last_detail_area: std::cell::Cell<ratatui::layout::Rect>,
    pub(crate) last_effective_scroll: std::cell::Cell<usize>,
    pub(crate) last_detail_max_scroll: std::cell::Cell<usize>,
    pub(crate) create_buf: String,
    /// 当前为剪贴板操作选中/高亮的消息。
    pub(crate) selected_msg: Option<usize>,

    // 会话消息搜索
    pub(crate) search_active: bool,
    pub(crate) search_query: String,
    pub(crate) search_results: Vec<usize>,
    pub(crate) search_idx: usize,

    /// Toast 通知覆盖层
    pub(crate) toasts: Vec<Toast>,

    /// 渲染脏标记：主循环据此决定是否重绘（#03 异步渲染重构）。
    /// 初始为 true 保证首帧必绘；任何状态变更路径应调用 `mark_dirty()`。
    /// 主循环在绘制后经 `take_dirty()` 清除；轮询超时时若仍干净则跳过绘制，
    /// 消除空闲期 10fps 全量重绘的无谓开销。
    pub(crate) needs_redraw: bool,

    /// 消息行计数缓存（#03）：按消息下标缓存 `count_message_lines` 结果，
    /// 键含内容哈希与展开态，避免每次渲染/点击定位都对全文消息重复拆分扫描。
    /// 会话切换时整表清空（下标语义随会话而变）。
    pub(crate) msg_line_cache: std::collections::HashMap<usize, (u64, bool, usize)>,

    pub(crate) theme_mode: theme::ThemeMode,
    pub(crate) model_name: String,
    pub(crate) leader_mode: bool,
    pub(crate) ralph_enabled: bool,
    pub(crate) ralph_idle_cycles: u32,
    pub(crate) ralph_continue_pending: bool,

    // 开发代理对话框
    pub(crate) dev_goal: String,
    pub(crate) dev_context: String,
    pub(crate) dev_parallel: bool,
    pub(crate) dev_resume: bool,
    pub(crate) dev_verify_cmd: String,
    pub(crate) dev_verify_fix_attempts: String,
    pub(crate) dev_report: Option<String>,
    pub(crate) dev_status: String,
    pub(crate) dev_focus: DevFocus,
    /// 待审批的工具调用（T2.1 MVP）：`BgOp::DevAsk` 到达时置位，
    /// 用户 `y`/`n` 应答后清空。
    pub(crate) dev_ask: Option<String>,

    // 仪表盘状态
    pub(crate) dashboard_anomaly_count: usize,
    /// 异常明细（来自 REST `/api/anomaly`），驱动仪表盘异常表。
    pub(crate) dashboard_anomalies: Vec<crate::tui::background::AnomalyRow>,
    /// 异常明细拉取状态（idle / loading / 错误信息）。
    pub(crate) dashboard_anomaly_status: String,
    /// 仪表盘专用的后台拉取通道，避免与 `pending_op` 争用同一槽位。
    pub(crate) pending_dashboard_op:
        Option<tokio::sync::oneshot::Receiver<crate::tui::background::BgOp>>,
    pub(crate) dashboard_chaos_running: bool,
    pub(crate) dashboard_cog_active: bool,
    /// 已安装技能中的自编程统计（驱动仪表盘 Self-Programming / Quality 卡片）。
    pub(crate) dashboard_sp_stats: SelfProgrammingStats,

    // 团队协作可观测（bridge SSE team_* 事件）
    pub(crate) team_conflicts: Vec<super::background::TeamConflictRow>,
    pub(crate) team_impacts: Vec<super::background::TeamImpactRow>,
    pub(crate) team_tasks: Vec<super::background::TeamTaskRow>,
    pub(crate) team_events: Vec<super::background::TeamEventRow>,
    pub(crate) team_event_status: String,
    /// bridge SSE 团队事件流通道（`spawn_team_event_stream`），由 `process_events` 轮询。
    pub(crate) team_event_rx: Option<tokio::sync::mpsc::Receiver<super::background::BgOp>>,

    // 流式事件缓冲区
    pub(crate) stream_events: Vec<StreamEvent>,
    pub(crate) stream_show: bool,
    pub(crate) stream_scroll: usize,

    // 拓扑视图状态
    pub(crate) topology_sel: usize,
    pub(crate) topology_nodes: Vec<crate::tui::topology::TopologyNode>,
}

const MAX_LOG_ENTRIES: usize = 1000;
#[expect(dead_code)]
pub(crate) const AUTO_REFRESH_INTERVAL: Duration = Duration::from_secs(5);
pub(crate) const RALPH_IDLE_THRESHOLD: u32 = 50;

impl App {
    pub(crate) fn new(data_dir: PathBuf, bridge_address: String, http_address: String) -> Self {
        let rest_base = crate::tui::rest_base_from(&http_address);
        let boulder_path = data_dir.join(".omo").join("boulder.json");
        // 尝试初始连接到桥接
        let bridge_client =
            futures::executor::block_on(crate::bridge::BridgeClient::connect(&bridge_address)).ok();
        Self {
            data_dir,
            boulder_path,
            boulder_loaded: false,
            boulder_dirty: false,
            boulder_save_tick: 0,
            bridge_address,
            rest_base,
            bridge_client,
            view: View::Home,
            home_input: String::new(),
            home_cursor: 0,
            home_placeholder_idx: 0,
            sessions: Vec::new(),
            session_filter: String::new(),
            session_sel: 0,
            session_detail: None,
            session_checkpoint_summary: None,
            session_detail_scroll: 0,
            session_dirty: true,
            session_input: String::new(),
            session_cursor: 0,
            session_mode: Mode::Select,
            session_suggestions: vec![
                "Type /help for keyboard shortcuts".into(),
                "Type /dev to open dev dialog".into(),
                "Try Ctrl+U/W/A/E for input editing".into(),
            ],
            log: vec![LogEntry::Info(
                "Noema — Ctrl+K: Palette | /help: shortcuts | Type / in input for commands".into(),
            )],
            scroll: 0,
            history: Vec::new(),
            history_idx: None,
            exit_requested: false,
            exit_immediately: false,
            dialog: None,
            dialog_sel: 0,
            dialog_query: String::new(),
            help_scroll: 0,
            todo_items: Vec::new(),
            todo_sel: 0,
            todo_dirty: true,
            todo_adding: String::new(),
            lsp_diagnostics: Vec::new(),
            lsp_status: "idle".into(),
            lsp_language: "rust".into(),
            lsp_server: "rust-analyzer".into(),
            lsp_scroll: 0,
            sop_sops: Vec::new(),
            sop_sel: 0,
            sop_status: "disconnected".into(),
            sop_result: None,
            sop_trace: Vec::new(),
            sop_trace_scroll: 0,
            sop_trace_detail: None,
            sop_query: String::new(),
            cog_trace: Vec::new(),
            cog_trace_scroll: 0,
            cog_trace_detail: None,
            cog_trace_status: "idle".into(),
            cog_trace_history_mode: false,
            cog_summary: None,
            cog_summary_status: "idle".into(),
            health_all_ok: false,
            health_components: serde_json::Map::new(),
            health_status: "idle".into(),
            health_scroll: 0,
            health_last_refresh: None,
            cognitive_stage_metrics: Vec::new(),
            http_client_stats: None,
            http_client_stats_status: "idle".into(),
            roadmap_projection: None,
            roadmap_bottlenecks: None,
            roadmap_status: "disconnected".into(),
            roadmap_scroll: 0,
            roadmap_sel: 0,
            proposal_sel: 0,
            skill_market_available: Vec::new(),
            skill_market_installed: Vec::new(),
            skill_market_sel: 0,
            skill_market_status: "idle".into(),
            workspaces: Vec::new(),
            workspace_sel: 0,
            workspace_status: "idle".into(),
            pending_op: None,
            pending_dev: None,
            pending_tool_approval: None,
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            slash_completion_open: false,
            slash_completion_sel: 0,
            last_refresh: Instant::now(),
            event_rx: None,
            is_pending: false,
            pending_spin: 0,
            confirm_delete: None,
            create_buf: String::new(),
            expanded_thoughts: HashSet::new(),
            last_detail_max_scroll: std::cell::Cell::new(0),
            last_detail_area: std::cell::Cell::new(ratatui::layout::Rect::default()),
            last_effective_scroll: std::cell::Cell::new(0),
            notification: None,
            selected_msg: None,
            search_active: false,
            search_query: String::new(),
            search_results: Vec::new(),
            search_idx: 0,
            toasts: Vec::new(),
            needs_redraw: true,
            msg_line_cache: std::collections::HashMap::new(),
            theme_mode: theme::ThemeMode::Dark,
            model_name: "unknown".into(),
            leader_mode: false,
            ralph_enabled: false,
            ralph_idle_cycles: 0,
            ralph_continue_pending: false,

            dev_goal: String::new(),
            dev_context: String::new(),
            dev_parallel: false,
            dev_resume: false,
            dev_verify_cmd: {
                let mut cfg = if let Ok(p) = std::env::var("NOEMA_CONFIG") {
                    noema_config::Config::from_file(&p).unwrap_or_default()
                } else {
                    noema_config::Config::default()
                };
                cfg.apply_env_overrides();
                cfg.dev.verify_cmd.trim().to_string()
            },
            dev_verify_fix_attempts: {
                let mut cfg = if let Ok(p) = std::env::var("NOEMA_CONFIG") {
                    noema_config::Config::from_file(&p).unwrap_or_default()
                } else {
                    noema_config::Config::default()
                };
                cfg.apply_env_overrides();
                cfg.dev.verify_fix_attempts.to_string()
            },
            dev_report: None,
            dev_status: "idle".into(),
            dev_focus: DevFocus::Goal,
            dev_ask: None,

            dashboard_anomaly_count: 0,
            dashboard_anomalies: Vec::new(),
            dashboard_anomaly_status: "idle".into(),
            pending_dashboard_op: None,
            dashboard_chaos_running: false,
            dashboard_cog_active: false,
            dashboard_sp_stats: SelfProgrammingStats::default(),

            team_conflicts: Vec::new(),
            team_impacts: Vec::new(),
            team_tasks: Vec::new(),
            team_events: Vec::new(),
            team_event_status: "idle".into(),
            team_event_rx: None,

            stream_events: Vec::new(),
            stream_show: false,
            stream_scroll: 0,
            topology_sel: 0,
            topology_nodes: Vec::new(),
        }
    }

    /// 会话详情变更的统一收尾（#03）：行数缓存随会话语义变化整表失效。
    /// 所有给 `session_detail` 赋新值的路径都应走这里，避免下标错位读到旧计数。
    pub(crate) fn set_session_detail(&mut self, session: Option<crate::tools::Session>) {
        let changed = match (&self.session_detail, &session) {
            (Some(a), Some(b)) => a.id != b.id || a.messages.len() != b.messages.len(),
            (None, None) => false,
            _ => true,
        };
        self.session_detail = session;
        if changed {
            self.msg_line_cache.clear();
            // 会话或消息数已变：旧检查点摘要可能已失效，必须清掉，
            // 由续接路径（set_continued_session）在赋值后重新置入。
            self.session_checkpoint_summary = None;
        }
    }

    /// 续接恢复：先走统一详情收尾，再置入如实读回的检查点摘要与底部滚动。
    pub(crate) fn set_continued_session(
        &mut self,
        session: crate::tools::Session,
        checkpoint_summary: String,
    ) {
        self.set_session_detail(Some(session));
        self.session_checkpoint_summary = Some(checkpoint_summary);
        self.session_detail_scroll = usize::MAX;
    }

    pub(crate) fn theme(&self) -> theme::Theme {
        match self.theme_mode {
            theme::ThemeMode::Dark => theme::Theme::dark(),
            theme::ThemeMode::Light => theme::Theme::light(),
        }
    }

    pub(crate) fn toggle_theme(&mut self) {
        self.theme_mode = match self.theme_mode {
            theme::ThemeMode::Dark => theme::ThemeMode::Light,
            theme::ThemeMode::Light => theme::ThemeMode::Dark,
        };
        self.boulder_dirty = true;
    }

    pub(crate) fn last_detail_area_set(&self, area: ratatui::layout::Rect) {
        self.last_detail_area.set(area);
    }

    pub(crate) fn last_effective_scroll_set(&self, scroll: usize) {
        self.last_effective_scroll.set(scroll);
    }

    pub(crate) fn last_detail_max_scroll_set(&self, max: usize) {
        self.last_detail_max_scroll.set(max);
    }

    pub(crate) fn is_thought_expanded(&self, msg_idx: usize) -> bool {
        self.expanded_thoughts.contains(&msg_idx)
    }

    /// 消息内容哈希（#03 缓存键）：FNV-1a 64 位，只需区分消息变更，不需抗碰撞安全。
    fn msg_content_hash(content: &str) -> u64 {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        let mut h = OFFSET;
        for b in content.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(PRIME);
        }
        h
    }

    /// 带缓存的消息行数（#03）：底层 `count_message_lines` 每次都会对全文做
    /// `split_thought_and_answer` 拆分扫描；点击定位、滚动钳制、渲染估算在
    /// 同一消息上重复调用。命中条件 = 内容哈希 + 展开态均未变。
    /// 注意：`toggle_message_thoughts` 需要新旧两态计数——这两个键互不覆盖，
    /// 缓存各存一份，切换后立刻可复用。
    pub(crate) fn cached_msg_lines(&mut self, idx: usize, content: &str, expanded: bool) -> usize {
        let hash = Self::msg_content_hash(content);
        if let Some(&(h, e, n)) = self.msg_line_cache.get(&idx) {
            if h == hash && e == expanded {
                return n;
            }
        }
        let n = helpers::count_message_lines(content, expanded);
        self.msg_line_cache.insert(idx, (hash, expanded, n));
        n
    }

    pub(crate) fn msg_start_line(&mut self, msg_idx: usize) -> usize {
        // 先收集 (idx, 内容克隆, 展开态) 再逐项走缓存，避免借用冲突。
        let items: Vec<(usize, String, bool)> = match &self.session_detail {
            Some(s) => s
                .messages
                .iter()
                .enumerate()
                .take(msg_idx.min(s.messages.len()))
                .map(|(i, m)| (i, m.content.clone(), self.is_thought_expanded(i)))
                .collect(),
            None => return 0,
        };
        let mut line = 0usize;
        for (i, content, expanded) in &items {
            line += 1; // role label
            line += self.cached_msg_lines(*i, content, *expanded);
            line += 1; // blank separator
        }
        line
    }

    pub(crate) fn thought_toggle_line_diff(&mut self, msg_idx: usize) -> isize {
        let (content, was_expanded) = match &self.session_detail {
            Some(s) => match s.messages.get(msg_idx) {
                Some(m) => (m.content.clone(), self.expanded_thoughts.contains(&msg_idx)),
                None => return 0,
            },
            None => return 0,
        };
        let old_lines = self.cached_msg_lines(msg_idx, &content, was_expanded);
        let new_lines = self.cached_msg_lines(msg_idx, &content, !was_expanded);
        new_lines as isize - old_lines as isize
    }

    pub(crate) fn adjust_session_scroll(&mut self, delta: isize) {
        let max_scroll = self.last_detail_max_scroll.get();
        let current = if self.session_detail_scroll == usize::MAX {
            max_scroll
        } else {
            self.session_detail_scroll
        };
        let candidate = (current as isize + delta).max(0) as usize;
        let clamped = candidate.min(max_scroll);
        if clamped >= max_scroll && delta > 0 {
            self.session_detail_scroll = usize::MAX;
        } else {
            self.session_detail_scroll = clamped;
        }
    }

    pub(crate) fn toggle_message_thoughts(&mut self, msg_idx: usize) {
        let line_diff = self.thought_toggle_line_diff(msg_idx);
        let msg_start = self.msg_start_line(msg_idx);

        if !self.expanded_thoughts.remove(&msg_idx) {
            self.expanded_thoughts.insert(msg_idx);
        }

        if self.session_detail_scroll != usize::MAX
            && line_diff != 0
            && msg_start < self.session_detail_scroll + 100
        {
            self.session_detail_scroll = if line_diff > 0 {
                self.session_detail_scroll.saturating_add(line_diff as usize)
            } else {
                self.session_detail_scroll.saturating_sub((-line_diff) as usize)
            };
        }
    }

    pub(crate) fn toggle_all_thoughts(&mut self) {
        let n = self.session_detail.as_ref().map_or(0, |s| s.messages.len());
        let all_expanded = (0..n).all(|i| self.expanded_thoughts.contains(&i));
        if all_expanded {
            self.expanded_thoughts.clear();
        } else {
            for i in 0..n {
                self.expanded_thoughts.insert(i);
            }
        }
        self.session_detail_scroll = 0;
    }

    pub(crate) fn find_message_at_row(&mut self, row: u16) -> Option<usize> {
        let area = self.last_detail_area.get();
        let scroll = self.last_effective_scroll.get();
        let session = self.session_detail.as_ref()?;
        let items: Vec<(usize, String, bool)> = session
            .messages
            .iter()
            .enumerate()
            .map(|(i, m)| (i, m.content.clone(), self.is_thought_expanded(i)))
            .collect();

        let y_in_history = row.saturating_sub(area.y);
        let y_in_content = y_in_history.saturating_sub(1);
        let target_line = y_in_content as usize + scroll;

        let mut offset = 0usize;
        for (idx, content, expanded) in &items {
            let start = offset;
            offset += 1;
            offset += self.cached_msg_lines(*idx, content, *expanded);
            offset += 1;
            if target_line >= start && target_line < offset {
                return Some(*idx);
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "boulder_tests.rs"]
mod boulder_save_tests;
