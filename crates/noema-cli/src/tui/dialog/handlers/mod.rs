//! 对话框按键处理（按对话框类别拆分子模块）。
//!
//! 对外仍通过 `handlers::handle_*` 暴露；`format_cognitive_event` 供 TUI 测试复用。

mod dev;
mod forms;
mod health;
mod lists;
mod trace;

pub(crate) use dev::*;
pub(crate) use forms::*;
pub(crate) use health::*;
pub(crate) use lists::*;
pub(crate) use trace::*;
