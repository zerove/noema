//! Session collaboration: version history, diff/merge, and shared sessions.
//!
//! Provides:
//! - `SessionDiff` — structured diff between two session versions
//! - `SessionVersion` — a versioned snapshot of a session
//! - `SharedSession` — a session that can be shared between users/instances
//! - Merge operations for combining diverged session branches

use noema_tools_core::{ToolError, ToolResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::session::types::{now_iso, Message, Session};

fn save_json_file<T: Serialize>(
    path: &Path,
    subdir: Option<&str>,
    file_name: &str,
    value: &T,
    label: &str,
) -> ToolResult<()> {
    let parent = path.parent().ok_or_else(|| ToolError::TodoError("invalid path".into()))?;
    let target_dir = match subdir {
        Some(dir_name) => {
            let dir = parent.join(dir_name);
            fs::create_dir_all(&dir).map_err(ToolError::Io)?;
            dir
        },
        None => parent.to_path_buf(),
    };
    let target_path = target_dir.join(file_name);
    let _lock = crate::atomic_write::StorageLock::acquire_default(&target_path)?;
    let content = serde_json::to_string_pretty(value)
        .map_err(|e| ToolError::TodoError(format!("serialize {label}: {e}")))?;
    crate::atomic_write::write_atomic(&target_path, content.as_bytes()).map_err(ToolError::Io)
}

mod branch;
mod diff;
mod event;
mod share;
mod version;

pub use branch::{merge_branches, SessionBranch, SessionBranches};
pub use diff::{DiffOp, SessionDiff};
pub use event::{CollaborationEvent, CollaborationEventType, CollaborationLog};
pub use share::{AccessLevel, SharedSession, SharedSessionRegistry};
pub use version::{SessionVersion, VersionHistory};

#[cfg(test)]
mod tests;
