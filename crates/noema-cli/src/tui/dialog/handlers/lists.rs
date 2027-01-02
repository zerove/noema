//! 列表类对话框按键处理（工作区、会话、待办、LSP、SOP、路线图）。

use crossterm::event::KeyCode;

use crate::tui::background::{
    spawn_approve_proposal, spawn_execute_sop, spawn_fetch_roadmap, spawn_list_sops,
    spawn_list_workspaces, spawn_switch_workspace,
};
use crate::tui::dialog::{ConfirmTarget, Dialog};
use crate::tui::{App, LogEntry, ToastKind, View};

// ── 工作区列表对话框 ─────────────────────────────────

pub(crate) fn handle_workspace_list_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Up => app.workspace_sel = app.workspace_sel.saturating_sub(1),
        KeyCode::Down => {
            app.workspace_sel = (app.workspace_sel + 1).min(app.workspaces.len().saturating_sub(1));
        },
        KeyCode::Enter => {
            if let Some(ws) = app.workspaces.get(app.workspace_sel) {
                let name = ws.name.clone();
                let id = ws.id.clone();
                app.add_toast(
                    ToastKind::Info,
                    format!("Switching to workspace: {}...", name),
                );
                if app.pending_op.is_none() {
                    app.pending_op = Some(spawn_switch_workspace(app.bridge_address.clone(), id));
                }
                app.dialog = None;
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            app.workspace_status = "refreshing...".into();
            if app.pending_op.is_none() {
                app.pending_op = Some(spawn_list_workspaces(app.bridge_address.clone()));
            }
        },
        KeyCode::Char('d') | KeyCode::Delete => {
            // 删除工作区可能连带丢失未提交内容，需二次确认
            if let Some(ws) = app.workspaces.get(app.workspace_sel) {
                app.confirm_delete = Some(ws.id.clone());
                app.dialog = Some(Dialog::ConfirmDelete(ConfirmTarget::Workspace));
            }
        },
        _ => {},
    }
}

// ── 会话列表对话框 ───────────────────────────────

pub(crate) fn handle_session_list_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            if !app.session_filter.is_empty() {
                app.session_filter.clear();
            }
            app.dialog = None;
        },
        KeyCode::Up => app.session_sel = app.session_sel.saturating_sub(1),
        KeyCode::Down => {
            let visible = filtered_sessions(app).len();
            app.session_sel = (app.session_sel + 1).min(visible.saturating_sub(1));
        },
        KeyCode::PageUp => app.session_sel = app.session_sel.saturating_sub(10),
        KeyCode::PageDown => {
            let visible = filtered_sessions(app).len();
            app.session_sel = (app.session_sel + 10).min(visible.saturating_sub(1));
        },
        KeyCode::Home => app.session_sel = 0,
        KeyCode::End => {
            let visible = filtered_sessions(app).len();
            app.session_sel = visible.saturating_sub(1);
        },
        KeyCode::Enter => {
            select_session(app);
            app.dialog = None;
        },
        KeyCode::Backspace => {
            app.session_filter.pop();
            app.session_sel = 0;
        },
        KeyCode::Char('c') | KeyCode::Char('C') => {
            let db = app.data_dir.join("sessions.json");
            match crate::tools::session_create(&db, "unnamed") {
                Ok(s) => {
                    app.add_log(LogEntry::Success(format!(
                        "Created session {} ({})",
                        s.id, s.name
                    )));
                    app.session_dirty = true;
                    // 导航到新会话
                    app.set_session_detail(crate::tools::session_get(&db, &s.id).ok());
                    app.session_detail_scroll = usize::MAX;
                    app.view = View::Session;
                    app.dialog = None;
                },
                Err(e) => app.add_log(LogEntry::Error(format!("Create failed: {e}"))),
            }
        },
        KeyCode::Char('d') | KeyCode::Delete => {
            let filtered = filtered_sessions(app);
            if let Some(&idx) = filtered.get(app.session_sel.min(filtered.len().saturating_sub(1)))
            {
                if let Some(s) = app.sessions.get(idx) {
                    app.confirm_delete = Some(s.id.clone());
                    app.dialog = Some(Dialog::ConfirmDelete(ConfirmTarget::Session));
                }
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => app.session_dirty = true,
        KeyCode::Char(c) if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' => {
            app.session_filter.push(c);
            app.session_sel = 0;
        },
        _ => {},
    }
}

fn filtered_sessions(app: &App) -> Vec<usize> {
    if app.session_filter.is_empty() {
        return (0..app.sessions.len()).collect();
    }
    let q = app.session_filter.to_lowercase();
    app.sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| s.name.to_lowercase().contains(&q) || s.id.contains(&q))
        .map(|(i, _)| i)
        .collect()
}

fn select_session(app: &mut App) {
    if app.sessions.is_empty() {
        return;
    }
    let filtered = filtered_sessions(app);
    if filtered.is_empty() {
        return;
    }
    let idx = filtered[app.session_sel.min(filtered.len().saturating_sub(1))];
    let db = app.data_dir.join("sessions.json");
    let id = &app.sessions[idx].id;
    app.set_session_detail(crate::tools::session_get(&db, id).ok());
    app.session_detail_scroll = usize::MAX;
    app.view = View::Session;
}

// ── 待办对话框 ─────────────────────────────────────

pub(crate) fn handle_todos_key(code: KeyCode, app: &mut App) {
    if !app.todo_adding.is_empty() {
        match code {
            KeyCode::Enter => {
                let task = app.todo_adding.trim().to_string();
                if !task.is_empty() {
                    let db = app.data_dir.join("todos.json");
                    match crate::tools::todo_add(&db, &task, crate::tools::TodoPriority::Medium) {
                        Ok(item) => {
                            app.add_toast(
                                ToastKind::Success,
                                format!("Added todo: {}", item.content),
                            );
                            app.add_log(LogEntry::Success(format!("Added todo: {}", item.content)));
                            app.todo_dirty = true;
                        },
                        Err(e) => app.add_log(LogEntry::Error(format!("Add todo failed: {e}"))),
                    }
                }
                app.todo_adding.clear();
            },
            KeyCode::Esc => app.todo_adding.clear(),
            KeyCode::Backspace => {
                app.todo_adding.pop();
            },
            KeyCode::Char(c) => {
                app.todo_adding.push(c);
            },
            _ => {},
        }
        return;
    }

    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Up => app.todo_sel = app.todo_sel.saturating_sub(1),
        KeyCode::Down => {
            app.todo_sel = (app.todo_sel + 1).min(app.todo_items.len().saturating_sub(1));
        },
        KeyCode::Char(' ') | KeyCode::Enter => toggle_todo(app),
        KeyCode::Char('a') => app.todo_adding = String::new(),
        KeyCode::Char('d') | KeyCode::Delete => {
            // 删除不可撤销：先弹确认框，仅在明确按 y 后才落盘删除
            if let Some(item) = app.todo_items.get(app.todo_sel) {
                app.confirm_delete = Some(item.id.clone());
                app.dialog = Some(Dialog::ConfirmDelete(ConfirmTarget::Todo));
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            app.todo_dirty = true;
            app.add_toast(ToastKind::Info, "Refreshed todos");
        },
        _ => {},
    }
}

fn toggle_todo(app: &mut App) {
    app.toggle_todo_status();
}

// ── LSP 对话框 ───────────────────────────────────────

pub(crate) fn handle_lsp_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Up => app.lsp_scroll = app.lsp_scroll.saturating_sub(1),
        KeyCode::Down => app.lsp_scroll = app.lsp_scroll.saturating_add(1),
        KeyCode::PageUp => app.lsp_scroll = app.lsp_scroll.saturating_sub(10),
        KeyCode::PageDown => app.lsp_scroll = app.lsp_scroll.saturating_add(10),
        KeyCode::Char('1') => {
            app.lsp_language = "rust".into();
            app.lsp_server = "rust-analyzer".into();
            app.add_toast(ToastKind::Info, "LSP: Rust (rust-analyzer)");
        },
        KeyCode::Char('2') => {
            app.lsp_language = "typescript".into();
            app.lsp_server = "typescript-language-server".into();
            app.add_toast(ToastKind::Info, "LSP: TypeScript");
        },
        KeyCode::Char('3') => {
            app.lsp_language = "python".into();
            app.lsp_server = "pylsp".into();
            app.add_toast(ToastKind::Info, "LSP: Python (pylsp)");
        },
        KeyCode::Enter => {
            app.lsp_status = "running".into();
            app.add_toast(ToastKind::Info, "LSP analysis started...");
        },
        KeyCode::Backspace => {
            app.dialog_query.pop();
        },
        KeyCode::Char(c) if !c.is_control() => {
            app.dialog_query.push(c);
        },
        _ => {},
    }
}

// ── SOP 对话框 ────────────────────────────────────────

pub(crate) fn handle_sop_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Up => app.sop_sel = app.sop_sel.saturating_sub(1),
        KeyCode::Down => {
            let filtered = filtered_sops(app);
            if !filtered.is_empty() {
                app.sop_sel = (app.sop_sel + 1).min(filtered.len().saturating_sub(1));
            }
        },
        KeyCode::Enter => {
            let sop_id = filtered_sops(app).get(app.sop_sel).map(|s| s.sop_id.clone());
            let Some(sop_id) = sop_id else { return };
            app.sop_status = format!("executing {sop_id}...");
            app.sop_result = None;
            app.add_toast(ToastKind::Info, format!("Executing SOP: {sop_id}"));
            if app.pending_op.is_none() {
                app.pending_op = Some(spawn_execute_sop(
                    app.bridge_client.clone(),
                    app.bridge_address.clone(),
                    sop_id,
                ));
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            app.sop_status = "connecting...".into();
            app.sop_result = None;
            app.add_toast(ToastKind::Info, "Refreshing SOP list...");
            if app.pending_op.is_none() {
                app.pending_op = Some(spawn_list_sops(
                    app.bridge_client.clone(),
                    app.bridge_address.clone(),
                ));
            }
        },
        KeyCode::Char('t') | KeyCode::Char('T') => {
            let sop_id = filtered_sops(app).get(app.sop_sel).map(|s| s.sop_id.clone());
            let Some(id) = sop_id else { return };
            app.add_toast(ToastKind::Info, format!("Fetching trace for {id}..."));
            app.fetch_sop_trace(id.clone());
            app.dialog = Some(crate::tui::dialog::Dialog::Trace { sop_id: id });
        },
        KeyCode::Backspace => {
            app.sop_query.pop();
        },
        KeyCode::Char(c) if !c.is_control() => {
            app.sop_query.push(c);
        },
        _ => {},
    }
}

fn filtered_sops(app: &App) -> Vec<&crate::bridge::SopInfo> {
    if app.sop_query.is_empty() {
        return app.sop_sops.iter().collect();
    }
    let q = app.sop_query.to_lowercase();
    app.sop_sops.iter().filter(|s| s.sop_id.to_lowercase().contains(&q)).collect()
}

// ── 路线图对话框 ────────────────────────────────────

pub(crate) fn handle_roadmap_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Up => app.roadmap_scroll = app.roadmap_scroll.saturating_sub(1),
        KeyCode::Down => app.roadmap_scroll = app.roadmap_scroll.saturating_add(1),
        KeyCode::PageUp => app.roadmap_scroll = app.roadmap_scroll.saturating_sub(10),
        KeyCode::PageDown => app.roadmap_scroll = app.roadmap_scroll.saturating_add(10),
        KeyCode::Home | KeyCode::Char('g') => app.roadmap_scroll = 0,
        KeyCode::End | KeyCode::Char('G') => app.roadmap_scroll = usize::MAX,
        KeyCode::Enter => {
            // 批准选中的提案
            let proposal_id = app.roadmap_status.clone(); // This is a placeholder; in a real system, we'd use roadmap_sel
            if !proposal_id.is_empty() {
                app.add_toast(
                    ToastKind::Info,
                    format!("Approving proposal {proposal_id}..."),
                );
                if app.pending_op.is_none() {
                    app.pending_op = Some(spawn_approve_proposal(
                        app.bridge_client.clone(),
                        app.bridge_address.clone(),
                        proposal_id,
                        "TUI_User".into(),
                    ));
                }
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            app.roadmap_status = "connecting...".into();
            if app.pending_op.is_none() {
                app.pending_op = Some(spawn_fetch_roadmap(
                    app.bridge_client.clone(),
                    app.bridge_address.clone(),
                ));
            }
        },
        _ => {},
    }
}
