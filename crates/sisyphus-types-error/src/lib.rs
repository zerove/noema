//! Shared error types for Sisyphus.

pub mod errors;
pub mod sandbox_error;
pub mod tool_error;

pub use errors::{CognitiveError, IntelError, NodeExecutionError, TypesError};
pub use sandbox_error::{SandboxErrorKind, ToolExecutionError as SandboxToolExecutionError};
pub use tool_error::{ToolError, ToolResult};
