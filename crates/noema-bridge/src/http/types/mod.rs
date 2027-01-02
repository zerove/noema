//! REST API 请求/响应类型定义（DTO）与共享状态。
//!
//! 按领域拆分为子模块，公共路径仍通过 `http::types::*` 暴露。

mod execution;
mod mcp;
mod ops;
mod roadmap;
mod sessions;
mod state;

pub use execution::*;
pub use mcp::*;
pub use ops::*;
pub use roadmap::*;
pub use sessions::*;
pub use state::*;
