//! Error type shared by the tool layer and its callers.
//!
//! This crate owns the shared tool error types. `sisyphus-types` and
//! `sisyphus-tools-core` re-export them for compatibility (ADR-014).

use thiserror::Error;

#[derive(Error, Debug)]
/// Tool Error.
pub enum ToolError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Generic error: {0}")]
    Generic(String),
    #[error("Path not found: {0}")]
    NotFound(String),
    /// The caller sent something the tool could not accept: a missing or
    /// malformed parameter, an unparseable value. Distinct from
    /// [`ToolError::Generic`] so a bad request reports as the caller's fault
    /// rather than an internal error.
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("Permission denied: {0}")]
    PermissionDenied(String),
    #[error("Edit failed: no match for old string")]
    EditNoMatch,
    #[error("Edit failed: multiple matches")]
    EditAmbiguous,
    #[error("Glob pattern error: {0}")]
    GlobPattern(String),
    #[error("Grep error: {0}")]
    GrepError(String),
    #[error("Operation timed out: {0}")]
    Timeout(String),
    #[error("Web error: {0}")]
    WebError(String),
    #[error("Todo error: {0}")]
    TodoError(String),
    #[error("Bash command failed (exit {code}): {stderr}")]
    CommandFailed {
        code: i32,
        stdout: String,
        stderr: String,
    },
}

pub type ToolResult<T> = Result<T, ToolError>;

impl From<String> for ToolError {
    fn from(s: String) -> Self {
        ToolError::Generic(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_converts_to_generic() {
        let e: ToolError = "boom".to_string().into();
        assert!(matches!(e, ToolError::Generic(ref s) if s == "boom"));
    }

    #[test]
    fn io_error_converts_via_from() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
        let e: ToolError = io.into();
        assert!(matches!(e, ToolError::Io(_)));
    }

    #[test]
    fn display_is_stable_for_diagnostics() {
        assert_eq!(
            ToolError::NotFound("a/b".into()).to_string(),
            "Path not found: a/b"
        );
        assert_eq!(
            ToolError::CommandFailed {
                code: 2,
                stdout: String::new(),
                stderr: "nope".into(),
            }
            .to_string(),
            "Bash command failed (exit 2): nope"
        );
    }
}
