//! 表单/弹窗类对话框按键处理（重命名、技能市场、工具审批）。

use crossterm::event::KeyCode;

use crate::tui::background::{
    spawn_fetch_available_skills, spawn_fetch_installed_skills, spawn_install_skill,
    spawn_uninstall_skill,
};
use crate::tui::dialog::Dialog;
use crate::tui::{App, LogEntry, ToastKind};

// ── 重命名会话对话框 ────────────────────────────

pub(crate) fn handle_rename_key(code: KeyCode, app: &mut App) {
    let Some(Dialog::Rename { session_id, name }) = &app.dialog else {
        return;
    };
    let session_id = session_id.clone();
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Enter => {
            let new_name = name.trim().to_string();
            if !new_name.is_empty() {
                let db = app.data_dir.join("sessions.json");
                match crate::tools::session_rename(&db, &session_id, &new_name) {
                    Ok(_) => {
                        app.add_toast(ToastKind::Success, format!("Renamed → {new_name}"));
                        app.add_log(LogEntry::Success(format!(
                            "Renamed session {session_id} → {new_name}"
                        )));
                        app.session_dirty = true;
                    },
                    Err(e) => app.add_log(LogEntry::Error(format!("Rename failed: {e}"))),
                }
            }
            app.dialog = None;
        },
        KeyCode::Backspace => {
            if let Some(Dialog::Rename { name, .. }) = &mut app.dialog {
                name.pop();
            }
        },
        KeyCode::Char(c) => {
            if let Some(Dialog::Rename { name, .. }) = &mut app.dialog {
                name.push(c);
            }
        },
        _ => {},
    }
}

// ── 技能市场对话框 ──────────────────────────────────
pub(crate) fn handle_skill_market_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Up => {
            app.skill_market_sel = app.skill_market_sel.saturating_sub(1);
        },
        KeyCode::Down => {
            let max = app.skill_market_available.len().max(app.skill_market_installed.len());
            app.skill_market_sel = (app.skill_market_sel + 1).min(max.saturating_sub(1));
        },
        KeyCode::Enter => {
            // 若光标在可用技能上，安装它。
            if app.skill_market_sel < app.skill_market_available.len() {
                let skill = app.skill_market_available[app.skill_market_sel].clone();
                app.add_toast(
                    ToastKind::Info,
                    format!("Installing skill: {}...", skill.name),
                );
                if app.pending_op.is_none() {
                    app.pending_op = Some(spawn_install_skill(
                        app.bridge_address.clone(),
                        skill.id.clone(),
                    ));
                }
            } else {
                // 若光标在已安装技能上，卸载它。
                let installed_idx =
                    app.skill_market_sel.saturating_sub(app.skill_market_available.len());
                if installed_idx < app.skill_market_installed.len() {
                    let skill = app.skill_market_installed[installed_idx].clone();
                    app.add_toast(
                        ToastKind::Info,
                        format!("Uninstalling skill: {}...", skill.name),
                    );
                    if app.pending_op.is_none() {
                        app.pending_op = Some(spawn_uninstall_skill(
                            app.bridge_address.clone(),
                            skill.id.clone(),
                        ));
                    }
                }
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            app.skill_market_status = "fetching available...".into();
            if app.pending_op.is_none() {
                app.pending_op = Some(spawn_fetch_available_skills(app.bridge_address.clone()));
            }
        },
        KeyCode::Char('i') | KeyCode::Char('I') => {
            app.skill_market_status = "fetching installed...".into();
            if app.pending_op.is_none() {
                app.pending_op = Some(spawn_fetch_installed_skills(app.bridge_address.clone()));
            }
        },
        _ => {},
    }
}

/// 工具调用审批弹窗按键处理（T2.2）：`y` 放行，`n`/`Esc` 拒绝。
pub(crate) fn handle_tool_approval_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Char('y') | KeyCode::Char('Y') => app.answer_tool_approval(true),
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => app.answer_tool_approval(false),
        _ => {},
    }
}
