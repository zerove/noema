use super::*;
pub(super) use crate::tui::app::{RemoteSkillEntry, SelfProgrammingStats};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tokio;

mod basic;
mod cognitive;
mod dev_approval;
mod dirty_and_checkpoint;
mod self_programming;

/// 通过真实按键分发路径发送一次按键
pub(super) fn press(app: &mut App, code: KeyCode) {
    dialog::handle_dialog_key(KeyEvent::new(code, KeyModifiers::NONE), app);
}
