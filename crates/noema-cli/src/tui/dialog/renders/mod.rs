//! 对话框渲染（按主题拆分为子模块）。
//!
//! 所有 `render_*` 仍通过 `renders::render_*` 路径暴露给 `dialog` 模块。

mod dev;
mod forms;
mod health;
mod help;
mod lists;
mod trace;

pub(super) use dev::*;
pub(super) use forms::*;
pub(super) use health::*;
pub(super) use help::*;
pub(super) use lists::*;
pub(super) use trace::*;

/// 子模块共享的渲染依赖（ratatui 组件、App 状态、纯辅助函数）。
mod prelude {
    pub(super) use ratatui::{
        layout::{Constraint, Layout, Margin, Rect},
        style::{Modifier, Style},
        text::{Line, Span, Text},
        widgets::{Block, Borders, Cell, List, ListItem, Paragraph, Row, Table, Wrap},
    };

    pub(super) use crate::tui::widgets;
    pub(super) use crate::tui::{App, DevFocus};

    pub(super) use super::super::render_helpers::{
        cognitive_event_summary, format_token_budget_summary, format_unix_millis,
    };
}
