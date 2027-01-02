use metrics::counter;
use noema_tools_core::{ToolError, ToolResult};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::types::{estimate_tokens, now_iso, SessionStore};
use super::{
    session_clear_checkpoint, session_load_checkpoint, session_save_checkpoint, Message, Session,
    SessionCheckpoint,
};

pub fn session_import(path: &Path, input: &Path) -> ToolResult<Session> {
    let content = fs::read_to_string(input).map_err(ToolError::Io)?;
    let session: Session = serde_json::from_str(&content)
        .map_err(|e| ToolError::TodoError(format!("deserialize failed: {e}")))?;

    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    store.sessions.insert(session.id.clone(), session.clone());
    store.save(path)?;
    Ok(session)
}

/// Create a new session with the given name.
pub fn session_create(path: &Path, name: &str) -> ToolResult<Session> {
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    let id = format!("ses_{:x}", store.next_seq);
    store.next_seq += 1;
    let now = now_iso();
    let session = Session {
        id,
        name: name.to_string(),
        created_at: now.clone(),
        updated_at: now.clone(),
        message_count: 0,
        messages: Vec::new(),
        metadata: HashMap::new(),
        parent_session_id: None,
        child_session_ids: Vec::new(),
    };
    let id = session.id.clone();
    store.sessions.insert(id.clone(), session.clone());
    store.save(path)?;
    counter!("noema_session_created_total").increment(1);
    Ok(session)
}

/// List all sessions, newest first.
pub fn session_list(path: &Path) -> ToolResult<Vec<Session>> {
    let store = SessionStore::load_or_empty(path);
    let mut sessions: Vec<_> = store.sessions.into_values().collect();
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| b.id.cmp(&a.id)));
    Ok(sessions)
}

/// Get a session by ID.
pub fn session_get(path: &Path, id: &str) -> ToolResult<Session> {
    let store = SessionStore::load_or_empty(path);
    store
        .sessions
        .get(id)
        .cloned()
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))
}

/// Delete a session by ID.
pub fn session_delete(path: &Path, id: &str) -> ToolResult<()> {
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    if store.sessions.remove(id).is_none() {
        return Err(ToolError::TodoError(format!("session not found: {id}")));
    }
    store.save(path)
}

/// 续接结果：会话本体与（若存在）其检查点。
///
/// `checkpoint` 为在续接时真正读回的落盘检查点；无检查点时为 `None`。
/// 调用方应据 `checkpoint.last_message_idx` 定位恢复点，而非仅刷新时间戳。
#[derive(Debug, Clone)]
pub struct SessionContinueResult {
    pub session: Session,
    pub checkpoint: Option<SessionCheckpoint>,
}

/// Append a message to a session.
///
/// 回合结束语义：一轮对话 = 用户消息 + 助手回复。助手消息落盘后视为本轮
/// 完成，在此保存检查点（下标 = 当前消息数，元数据含触发角色），续接方
/// 可据此定位到本轮末尾。用户/系统消息只让已有检查点失效（恢复已消费），
/// 不触发全量写入，避免每条消息都写检查点。
///
/// 部分成功语义（调用方须据此区分）：
/// - 会话库严格加载失败（损坏）或目标会话不存在：函数在清除旧检查点
///   **之前**返回 Err，旧检查点保持不变（不因本次调用被误删）。
/// - 开头的旧检查点清除失败：消息**尚未落盘**，函数直接返回 Err，
///   无任何副作用（清除的「文件不存在」在 [`session_clear_checkpoint`]
///   内视为成功，不在此吞错）。
/// - 助手消息已落盘、检查点保存失败：仍返回 Err，但**消息已在会话中**
///   （可用 `session_get` 读回），而恢复点未建立、旧检查点已在开头被
///   清除。此时「Err」只代表恢复点缺失，不代表消息丢失。
pub fn session_add_message(
    path: &Path,
    id: &str,
    role: &str,
    content: &str,
) -> ToolResult<Session> {
    // 先严格加载并确认目标会话存在，再清除旧检查点：会话库损坏时
    // 在清除前即报错，旧检查点不被误删；随后复用已加载 store 追加，
    // 不再重新加载。清除失败仍在落盘前向上报错（见函数文档部分成功语义）。
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    if !store.sessions.contains_key(id) {
        return Err(ToolError::TodoError(format!("session not found: {id}")));
    }
    // 不再 `let _` 吞错：清除失败在落盘前向上报错，语义干净（见函数文档）。
    session_clear_checkpoint(path, id)?;
    let session = store
        .sessions
        .get_mut(id)
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))?;

    let msg = Message {
        role: role.to_string(),
        content: content.to_string(),
        created_at: now_iso(),
        estimated_tokens: estimate_tokens(content),
        is_compressed: false,
    };
    session.messages.push(msg);
    session.message_count = session.messages.len() as u64;
    session.updated_at = now_iso();
    let result = session.clone();
    store.save(path)?;
    // 回合结束才写检查点：仅助手回复落盘后触发（见函数文档的回合语义）。
    // 写失败不回滚已落盘消息，但向上报错让调用方知晓恢复点未建立。
    if role == "assistant" {
        let mut meta = HashMap::new();
        meta.insert("trigger_role".to_string(), role.to_string());
        session_save_checkpoint(path, id, meta)?;
    }
    Ok(result)
}

/// Fork a session — create a new session as a copy of an existing one.
/// All messages from the original are preserved in the new session.
pub fn session_fork(path: &Path, id: &str, new_name: &str) -> ToolResult<Session> {
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    let original = store
        .sessions
        .get(id)
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))?
        .clone();

    let new_id = format!("ses_{:x}", store.next_seq);
    store.next_seq += 1;
    let now = now_iso();
    let forked = Session {
        id: new_id,
        name: new_name.to_string(),
        created_at: now.clone(),
        updated_at: now.clone(),
        message_count: original.messages.len() as u64,
        messages: original.messages,
        metadata: original.metadata,
        parent_session_id: Some(id.to_string()),
        child_session_ids: Vec::new(),
    };
    let result = forked.clone();
    store.sessions.insert(forked.id.clone(), forked);
    store.save(path)?;
    Ok(result)
}

/// Continue a session — refresh `updated_at` so it sorts first in `session_list`.
///
/// 续接语义：保留刷新时间戳行为以便列表排序，同时真正读回落盘检查点
/// 返回给调用方（见 [`session_continue_with_checkpoint`]）；本函数仅丢弃
/// 检查点结果，适合不需要定位恢复点的旧调用方。
pub fn session_continue(path: &Path, id: &str) -> ToolResult<Session> {
    Ok(session_continue_with_checkpoint(path, id)?.session)
}

/// 续接并带回检查点：刷新 `updated_at` 后返回会话与真正读回的检查点。
///
/// 检查点不存在返回 `checkpoint: None`；存在时其 `last_message_idx` 为
/// 保存时会话的真实消息数（见 [`session_save_checkpoint`]），调用方据此
/// 知晓「已有完整历史到第几条」。不截断会话消息（续接 ≠ 回放）。
///
/// 检查点存在但读/解析失败时发出 `tracing::warn!`（含 `session_id`、
/// `path` 与 `error`）后仍返回 `None`：续接本身不因检查点损坏而失败，
/// 但损坏不得静默吞没。检查点确实不存在（`checkpoint not found`）时
/// 静默返回 `None`，保持既有语义。
pub fn session_continue_with_checkpoint(
    path: &Path,
    id: &str,
) -> ToolResult<SessionContinueResult> {
    // 函数开头先构造检查点路径，供 exists 语义缺席时的日志带路径使用；
    // 父路径缺失时为 None，由下方错误分支的 path 字段如实呈现。
    let checkpoint_path =
        path.parent().map(|db_dir| db_dir.join("checkpoints").join(format!("{id}.json")));
    let checkpoint = match session_load_checkpoint(path, id) {
        Ok(cp) => Some(cp),
        Err(e) if e.to_string().contains("checkpoint not found") => None,
        Err(e) => {
            tracing::warn!(
                session_id = %id,
                path = ?checkpoint_path,
                error = %e,
                "checkpoint load failed; continuing without checkpoint"
            );
            None
        },
    };
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    let session = store
        .sessions
        .get_mut(id)
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))?;
    session.updated_at = now_iso();
    let result = session.clone();
    store.save(path)?;
    Ok(SessionContinueResult {
        session: result,
        checkpoint,
    })
}

/// Undo the last message in a session — removes it and decrements message count.
pub fn session_undo(path: &Path, id: &str) -> ToolResult<Session> {
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    let session = store
        .sessions
        .get_mut(id)
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))?;

    if session.messages.is_empty() {
        return Err(ToolError::TodoError(
            "nothing to undo — session is empty".into(),
        ));
    }

    session.messages.pop();
    session.message_count = session.messages.len() as u64;
    session.updated_at = now_iso();
    let result = session.clone();
    store.save(path)?;
    Ok(result)
}

/// Update a session's name.
pub fn session_rename(path: &Path, id: &str, name: &str) -> ToolResult<Session> {
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    let session = store
        .sessions
        .get_mut(id)
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))?;
    session.name = name.to_string();
    session.updated_at = now_iso();
    let result = session.clone();
    store.save(path)?;
    Ok(result)
}

#[cfg(test)]
mod storage_lock_concurrency_tests {
    use super::super::*;
    use std::sync::{Arc, Barrier};
    use tempfile::TempDir;

    /// 并发丢更新回归：两线程经公开写入口 `session_add_message` 对同一
    /// 会话各追加 25 条消息。若 load-modify-save 窗口未被锁串行化，
    /// 后写者会覆盖先写者，最终消息数必小于 50。
    #[test]
    fn test_concurrent_add_message_no_lost_updates() {
        let dir = TempDir::new().expect("create temp dir");
        let path = dir.path().join("sessions.json");
        let session = session_create(&path, "concurrent").expect("create");
        const PER_THREAD: usize = 25;
        let barrier = Arc::new(Barrier::new(3));
        let mut handles = Vec::new();
        for tid in 0..2 {
            let path = path.clone();
            let id = session.id.clone();
            let barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                for i in 0..PER_THREAD {
                    session_add_message(&path, &id, "user", &format!("t{tid}-m{i}"))
                        .expect("add message");
                }
            }));
        }
        barrier.wait();
        for h in handles {
            h.join().expect("thread panicked");
        }
        let final_session = session_get(&path, &session.id).expect("get");
        assert_eq!(
            final_session.messages.len(),
            PER_THREAD * 2,
            "并发追加不得丢更新，实际 {} 条",
            final_session.messages.len()
        );
        assert_eq!(final_session.message_count as usize, PER_THREAD * 2);
        // 锁文件不应残留。
        let lock_path = crate::atomic_write::StorageLock::lock_path_for(&path);
        assert!(
            !lock_path.exists(),
            "全部写入口返回后不应残留锁文件: {lock_path:?}"
        );
    }
}
