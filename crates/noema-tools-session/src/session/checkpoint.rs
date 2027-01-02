use noema_tools_core::{ToolError, ToolResult};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::types::now_iso;
use super::{session_get, SessionCheckpoint};

/// Saves a session checkpoint to the checkpoints directory.
///
/// 会话不存在时返回 Err（`session_get` 的 not-found 错误原样上抛），
/// 绝不写出下标为 0 的假检查点——此前 `map_or(0, ...)` 会把
/// 「会话不存在」静默伪装成「恢复点在第 0 条」误导续接方。
pub fn session_save_checkpoint(
    path: &Path,
    session_id: &str,
    metadata: HashMap<String, String>,
) -> ToolResult<()> {
    // 先取会话、后建目录：会话不存在是调用方错误，此时不留任何落盘副作用。
    // 下标如实记录当前消息数：续接方可据此判断检查点之后是否有新消息。
    let last_message_idx = session_get(path, session_id)?.messages.len();
    let db_dir =
        path.parent().ok_or_else(|| ToolError::TodoError("invalid session path".into()))?;
    let checkpoint_dir = db_dir.join("checkpoints");
    fs::create_dir_all(&checkpoint_dir).map_err(ToolError::Io)?;
    let checkpoint_path = checkpoint_dir.join(format!("{session_id}.json"));
    let checkpoint = SessionCheckpoint {
        session_id: session_id.to_string(),
        last_message_idx,
        timestamp: now_iso(),
        metadata,
    };

    let content = serde_json::to_string_pretty(&checkpoint)
        .map_err(|e| ToolError::TodoError(format!("serialize checkpoint failed: {e}")))?;
    // 原子写：并发读（会话检查点会被 TUI 与后台任务同时读）看到半截 JSON 时
    // 会表现为「检查点丢失」。
    crate::atomic_write::write_atomic(&checkpoint_path, content.as_bytes()).map_err(ToolError::Io)
}

/// Loads a session checkpoint by ID.
pub fn session_load_checkpoint(path: &Path, session_id: &str) -> ToolResult<SessionCheckpoint> {
    let db_dir =
        path.parent().ok_or_else(|| ToolError::TodoError("invalid session path".into()))?;
    let checkpoint_path = db_dir.join("checkpoints").join(format!("{session_id}.json"));

    if !checkpoint_path.exists() {
        return Err(ToolError::TodoError(format!(
            "checkpoint not found: {session_id}"
        )));
    }

    let content = fs::read_to_string(checkpoint_path).map_err(ToolError::Io)?;
    serde_json::from_str(&content)
        .map_err(|e| ToolError::TodoError(format!("deserialize checkpoint failed: {e}")))
}

/// Clears a session checkpoint by ID.
///
/// 检查点文件不存在（含父路径不可达）视为成功；文件存在但删除失败
/// （如路径被目录占用）真实返回 IO 错误，不得静默吞错。
///
/// 判定以 `remove_file` 结果的 `NotFound` 为准，不做 `exists` 预检：
/// 预检与删除之间的 TOCTOU 窗口会把并发删除误报为清除失败。
/// 父路径非目录（`NotADirectory`）同样属于「检查点必然不存在」，与
/// 既有「父路径不可达视为成功」承诺一致，一并放行。
pub fn session_clear_checkpoint(path: &Path, session_id: &str) -> ToolResult<()> {
    let db_dir =
        path.parent().ok_or_else(|| ToolError::TodoError("invalid session path".into()))?;
    let checkpoint_path = db_dir.join("checkpoints").join(format!("{session_id}.json"));

    match fs::remove_file(&checkpoint_path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => Ok(()),
        Err(e) => Err(ToolError::Io(e)),
    }
}

/// Export helper: validates the existing parent-directory contract, then atomically writes.
///
/// 父目录语义（保留改前 `fs::write` 行为，不采用 `write_atomic` 的自动建目录）：
/// 父路径非空且不存在/非目录时返回 `ToolError::Io`（`NotFound`），不静默创建。
/// 这样路径拼写错误仍会显式失败，导出改动仅原子性变化（同目录临时文件 + rename）。

#[cfg(test)]
mod checkpoint_continue_warn_tests {
    use super::super::*;
    use tempfile::TempDir;

    #[test]
    fn test_continue_with_corrupt_checkpoint_returns_none_and_succeeds() {
        // 坏检查点分支：先经 session_save_checkpoint 写出真实检查点，
        // 再手工写坏 JSON；续接应成功、checkpoint 为 None 且不 panic。
        let dir = TempDir::new().expect("create temp dir");
        let path = dir.path().join("sessions.json");
        let s = session_create(&path, "corrupt-cp").unwrap();
        session_save_checkpoint(&path, &s.id, std::collections::HashMap::new()).unwrap();
        let checkpoint_path = dir.path().join("checkpoints").join(format!("{}.json", s.id));
        assert!(
            checkpoint_path.exists(),
            "检查点应已落盘: {checkpoint_path:?}"
        );
        assert!(session_load_checkpoint(&path, &s.id).is_ok());
        std::fs::write(&checkpoint_path, b"{ not valid json").unwrap();
        assert!(session_load_checkpoint(&path, &s.id).is_err());
        let resumed = session_continue_with_checkpoint(&path, &s.id).unwrap();
        assert_eq!(resumed.session.id, s.id);
        assert!(
            resumed.checkpoint.is_none(),
            "检查点损坏时应续接成功并返回 None，实际: {:?}",
            resumed.checkpoint
        );

        // 对照组：无检查点时同样 None（确不存在应静默，语义不变）。
        let s2 = session_create(&path, "no-cp").unwrap();
        let resumed2 = session_continue_with_checkpoint(&path, &s2.id).unwrap();
        assert_eq!(resumed2.session.id, s2.id);
        assert!(resumed2.checkpoint.is_none());
    }
}
