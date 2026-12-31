//! Tool error types (re-exported) and MCP executor factory contract.
//!
//! Error enums live in `sisyphus-types-error`; `McpExecutorFactory` stays in
//! [`crate::mcp_factory`] because it depends on `crate::ToolExecutor`.

pub use crate::mcp_factory::McpExecutorFactory;
pub use sisyphus_types_error::tool_error::{ToolError, ToolResult};
