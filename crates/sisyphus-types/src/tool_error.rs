//! Tool error types (re-exported) and MCP executor factory contract.
//!
//! Error enums live in `sisyphus-types-error`; `McpExecutorFactory` stays here
//! because it depends on `crate::ToolExecutor`.

pub use sisyphus_types_error::tool_error::{ToolError, ToolResult};

use std::sync::Arc;

// ── MCP executor construction ────────────────────────────────────────────

/// Builds [`ToolExecutor`] instances for configured MCP servers.
///
/// This exists so `sisyphus-core` can wire up MCP servers without naming a
/// concrete executor type. The previous state had `core` calling
/// `sisyphus_tools_executor::executor_mcp::MCPToolExecutor::from_stdio` /
/// `::from_url` directly, which kept `sisyphus-tools-executor` in core's
/// production dependencies for what is really a wiring concern (ADR-014).
///
/// Implementations are provided by the tools layer; `sisyphus-types` only
/// knows the shape.
pub trait McpExecutorFactory: Send + Sync {
    /// Connect to an MCP server over stdio.
    /// `args` is owned rather than borrowed so the returned future does not have
    /// to carry the caller's borrow of a config string.
    fn connect_stdio(
        &self,
        command: String,
        args: Vec<String>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Arc<dyn crate::ToolExecutor>, String>>
                + Send
                + '_,
        >,
    >;

    /// Connect to an MCP server over HTTP.
    fn connect_url(
        &self,
        url: String,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Arc<dyn crate::ToolExecutor>, String>>
                + Send
                + '_,
        >,
    >;
}
