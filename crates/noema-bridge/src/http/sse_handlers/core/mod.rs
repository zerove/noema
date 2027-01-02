//! SSE 流核心：查询参数、事件过滤、订阅端点与断线重放。
//!
//! 从原 `sse_handlers` 单文件拆出（结构性第十一批，行为不变）。

mod filter;
mod handler;

// 外部路径保持不变
#[allow(unused_imports)]
pub(crate) use filter::{matches_filters, SseFilters};
#[allow(unused_imports)]
pub use handler::{sse_handler, SseQuery};

// tests.rs 通过 `use super::*;` 访问这些名字（原为同模块内可见项）
#[cfg(test)]
pub(super) use super::SseEvent;
#[cfg(test)]
pub(super) use crate::http::RestApiState;
#[cfg(test)]
pub(super) use axum::extract::{Query, State};
#[cfg(test)]
pub(super) use axum::http::{HeaderMap, StatusCode};
#[cfg(test)]
pub(super) use filter::{normalize_dimension, resolve_last_event_id};
#[cfg(test)]
pub(super) use handler::{render_sse_event, SSE_LIMIT_REACHED};
#[cfg(test)]
pub(super) use serde_json::json;
#[cfg(test)]
pub(super) use std::time::Duration;

#[cfg(test)]
mod tests;
