use noema_tools_core::{ToolError, ToolResult};
use std::path::Path;

use super::types::{estimate_tokens, now_iso, SessionStore};
use super::{session_get, CompressStrategy, Message, Session};

pub fn session_estimate_token_count(path: &Path, id: &str) -> ToolResult<u64> {
    let session = session_get(path, id)?;
    Ok(session.messages.iter().map(|m| m.estimated_tokens).sum())
}

/// Compresses a session by merging consecutive assistant+user message pairs into summaries.
///
/// If the strategy is `Threshold(limit)` and the current token count is below the limit,
/// the session is returned unchanged.
///
/// Compressed messages are marked with `is_compressed = true` and original content
/// is stored in `metadata` as `compressed_<idx>`.
pub fn session_compress(path: &Path, id: &str, strategy: &CompressStrategy) -> ToolResult<Session> {
    // 写路径：持存储锁串行化 load-modify-save 窗口（原子写只防半截文件，
    // 跨进程并发改同一文件仍会后写覆盖先写丢更新）；严格加载，损坏文件拒绝覆盖（决策 B，见 types::SessionStore::load_strict）。
    let _lock = crate::atomic_write::StorageLock::acquire_default(path)?;
    let mut store = SessionStore::load_strict(path)?;
    let session = store
        .sessions
        .get_mut(id)
        .ok_or_else(|| ToolError::TodoError(format!("session not found: {id}")))?;

    let current_tokens = session.messages.iter().map(|m| m.estimated_tokens).sum::<u64>();

    match strategy {
        CompressStrategy::Threshold(limit) if current_tokens <= *limit => {
            return Ok(session.clone());
        },
        _ => {},
    }

    let mut new_messages = Vec::new();
    let mut i = 0;
    let msgs = &session.messages;

    while i < msgs.len() {
        if i + 1 < msgs.len() && msgs[i].role == "assistant" && msgs[i + 1].role == "user" {
            let combined_content = format!(
                "Summary of assistant message: {}\nUser response: {}",
                msgs[i].content,
                msgs[i + 1].content
            );

            let compressed_msg = Message {
                role: "system".to_string(),
                content: format!("Compressed summary: {combined_content}"),
                created_at: now_iso(),
                estimated_tokens: estimate_tokens(&combined_content),
                is_compressed: true,
            };

            new_messages.push(compressed_msg);
            i += 2;
        } else {
            new_messages.push(msgs[i].clone());
            i += 1;
        }
    }

    // Store original content in metadata for recovery
    for (idx, msg) in msgs.iter().enumerate() {
        session.metadata.insert(format!("compressed_{idx}"), msg.content.clone());
    }

    session.messages = new_messages;
    session.message_count = session.messages.len() as u64;
    session.updated_at = now_iso();

    let result = session.clone();
    store.save(path)?;
    Ok(result)
}
