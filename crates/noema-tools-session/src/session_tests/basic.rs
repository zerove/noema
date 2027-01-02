use super::*;

#[test]
fn test_session_create_and_get() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "test session").unwrap();
    assert_eq!(s.name, "test session");
    assert_eq!(s.message_count, 0);
    assert!(s.messages.is_empty());

    let fetched = session_get(&path, &s.id).unwrap();
    assert_eq!(fetched.id, s.id);
}

#[test]
fn test_session_list() {
    let (_d, path) = fresh_db();
    session_create(&path, "first").unwrap();
    session_create(&path, "second").unwrap();

    let list = session_list(&path).unwrap();
    assert_eq!(list.len(), 2);
    // newest first
    assert_eq!(list[0].name, "second");
    assert_eq!(list[1].name, "first");
}

#[test]
fn test_session_list_empty() {
    let (_d, path) = fresh_db();
    let list = session_list(&path).unwrap();
    assert!(list.is_empty());
}

#[test]
fn test_session_get_not_found() {
    let (_d, path) = fresh_db();
    let result = session_get(&path, "nonexistent");
    assert!(result.is_err());
}

#[test]
fn test_session_delete() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "delete me").unwrap();
    session_delete(&path, &s.id).unwrap();
    let list = session_list(&path).unwrap();
    assert!(list.is_empty());
}

#[test]
fn test_session_delete_not_found() {
    let (_d, path) = fresh_db();
    let result = session_delete(&path, "ghost");
    assert!(result.is_err());
}

#[test]
fn test_session_add_message() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "chat").unwrap();
    let s = session_add_message(&path, &s.id, "user", "hello").unwrap();
    assert_eq!(s.message_count, 1);
    assert_eq!(s.messages.len(), 1);
    assert_eq!(s.messages[0].role, "user");
    assert_eq!(s.messages[0].content, "hello");

    let s = session_add_message(&path, &s.id, "assistant", "hi there").unwrap();
    assert_eq!(s.message_count, 2);
    assert_eq!(s.messages[1].role, "assistant");
}

#[test]
fn test_session_add_message_not_found() {
    let (_d, path) = fresh_db();
    let result = session_add_message(&path, "nonexistent", "user", "hello");
    assert!(result.is_err());
}

#[test]
fn test_session_rename() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "old name").unwrap();
    let s = session_rename(&path, &s.id, "new name").unwrap();
    assert_eq!(s.name, "new name");

    let fetched = session_get(&path, &s.id).unwrap();
    assert_eq!(fetched.name, "new name");
}

#[test]
fn test_session_persistence() {
    let dir = TempDir::new().expect("create temp dir");
    let path = dir.path().join("sessions.json");

    // Create session in one instance
    let s = session_create(&path, "persist test").unwrap();
    session_add_message(&path, &s.id, "user", "stored!").unwrap();

    // Load from a fresh store (simulating restart)
    let fetched = session_get(&path, &s.id).unwrap();
    assert_eq!(fetched.name, "persist test");
    assert_eq!(fetched.message_count, 1);
    assert_eq!(fetched.messages[0].content, "stored!");
}

#[test]
fn test_session_rename_not_found() {
    let (_d, path) = fresh_db();
    let result = session_rename(&path, "nonexistent", "new name");
    assert!(result.is_err());
}

#[test]
fn test_session_add_message_empty_content() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "test").unwrap();
    let s = session_add_message(&path, &s.id, "user", "").unwrap();
    assert_eq!(s.message_count, 1);
    assert_eq!(s.messages[0].content, "");
}

#[test]
fn test_session_serde_message_roundtrip() {
    let msg = Message {
        role: "user".into(),
        content: "hello".into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        estimated_tokens: 0,
        is_compressed: false,
    };
    let json = serde_json::to_string(&msg).unwrap();
    let back: Message = serde_json::from_str(&json).unwrap();
    assert_eq!(back.role, "user");
    assert_eq!(back.content, "hello");
}

#[test]
fn test_session_serde_session_roundtrip() {
    use std::collections::HashMap;
    let mut metadata = HashMap::new();
    metadata.insert("key".into(), "val".into());
    let session = Session {
        id: "ses_1".into(),
        name: "test".into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: "2026-06-01T00:00:00.000Z".into(),
        message_count: 2,
        messages: vec![
            Message {
                role: "user".into(),
                content: "hi".into(),
                created_at: "2026-01-01T00:00:00.000Z".into(),
                estimated_tokens: 0,
                is_compressed: false,
            },
            Message {
                role: "assistant".into(),
                content: "hello".into(),
                created_at: "2026-01-01T00:00:00.000Z".into(),
                estimated_tokens: 0,
                is_compressed: false,
            },
        ],
        metadata,
        parent_session_id: None,
        child_session_ids: Vec::new(),
    };
    let json = serde_json::to_string_pretty(&session).unwrap();
    let back: Session = serde_json::from_str(&json).unwrap();
    assert_eq!(back.id, "ses_1");
    assert_eq!(back.message_count, 2);
    assert_eq!(back.messages.len(), 2);
    assert_eq!(back.metadata.get("key").unwrap(), "val");
}

#[test]
fn test_session_store_empty_not_exists() {
    let (_d, path) = fresh_db();
    let store = SessionStore::load_or_empty(&path);
    assert!(store.sessions.is_empty());
    assert_eq!(store.next_seq, 1);
}

#[test]
fn test_session_fork() {
    let (_d, path) = fresh_db();
    let s1 = session_create(&path, "original").unwrap();
    let s1 = session_add_message(&path, &s1.id, "user", "hello").unwrap();
    let s1 = session_add_message(&path, &s1.id, "assistant", "hi").unwrap();

    let fork = session_fork(&path, &s1.id, "forked").unwrap();
    assert_eq!(fork.name, "forked");
    assert_eq!(fork.message_count, 2);
    assert_eq!(fork.messages[0].content, "hello");
    assert_eq!(fork.messages[1].content, "hi");
    // Fork has different ID and timestamps
    assert_ne!(fork.id, s1.id);
    assert!(fork.created_at >= s1.created_at);

    // Original unchanged
    let orig = session_get(&path, &s1.id).unwrap();
    assert_eq!(orig.message_count, 2);
}

#[test]
fn test_session_fork_not_found() {
    let (_d, path) = fresh_db();
    let result = session_fork(&path, "nonexistent", "forked");
    assert!(result.is_err());
}

#[test]
fn test_session_undo() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "chat").unwrap();
    let s = session_add_message(&path, &s.id, "user", "first").unwrap();
    let s = session_add_message(&path, &s.id, "assistant", "second").unwrap();
    assert_eq!(s.message_count, 2);

    let s = session_undo(&path, &s.id).unwrap();
    assert_eq!(s.message_count, 1);
    assert_eq!(s.messages[0].content, "first");

    // Undo again — empty
    let s = session_undo(&path, &s.id).unwrap();
    assert_eq!(s.message_count, 0);
    assert!(s.messages.is_empty());
}

#[test]
fn test_session_undo_empty() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "empty").unwrap();
    let result = session_undo(&path, &s.id);
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("nothing to undo"));
}

#[test]
fn test_session_undo_not_found() {
    let (_d, path) = fresh_db();
    let result = session_undo(&path, "ghost");
    assert!(result.is_err());
}

#[test]
fn test_session_token_estimation() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "tokens").unwrap();
    let s = session_add_message(&path, &s.id, "user", "hello world").unwrap();

    let count = session_estimate_token_count(&path, &s.id).unwrap();
    assert_eq!(count, estimate_tokens("hello world"));
    assert_eq!(s.messages[0].estimated_tokens, count);
}
