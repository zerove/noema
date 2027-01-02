use super::*;

#[test]
fn test_session_checkpoints() {
    use std::collections::HashMap;
    let (_d, path) = fresh_db();
    let s = session_create(&path, "checkpoint").unwrap();

    let mut meta = HashMap::new();
    meta.insert("state".into(), "running".into());
    session_save_checkpoint(&path, &s.id, meta).unwrap();

    let cp = session_load_checkpoint(&path, &s.id).unwrap();
    assert_eq!(cp.session_id, s.id);
    assert_eq!(cp.metadata.get("state").unwrap(), "running");
    // 空会话检查点下标为 0；有消息后必须如实跟进消息数（回归：此前硬编码 0）。
    assert_eq!(cp.last_message_idx, 0);
    session_add_message(&path, &s.id, "user", "one").unwrap();
    session_add_message(&path, &s.id, "assistant", "two").unwrap();
    session_save_checkpoint(&path, &s.id, HashMap::new()).unwrap();
    let cp = session_load_checkpoint(&path, &s.id).unwrap();
    assert_eq!(cp.last_message_idx, 2);

    session_clear_checkpoint(&path, &s.id).unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_err());
}

#[test]
fn test_session_checkpoint_auto_clear() {
    use std::collections::HashMap;
    let (_d, path) = fresh_db();
    let s = session_create(&path, "auto-clear").unwrap();

    session_save_checkpoint(&path, &s.id, HashMap::new()).unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_ok());

    session_add_message(&path, &s.id, "user", "hi").unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_err());
}

// 检查点保存失败可见性（第六批）：助手落盘后保存失败须返 Err 且不误报恢复点。
// 注入点：把 `checkpoints` 预置为普通文件。清除阶段拼出的检查点文件路径
// 不存在（放行），保存阶段 `create_dir_all(checkpoints)` 必失败；类型冲突
// 与权限位无关，root 下同样可达，故不用 chmod 只读目录（root 会绕过）。
#[test]
fn test_add_message_checkpoint_save_failure_visible_and_message_persisted() {
    use std::collections::HashMap;
    let (d, path) = fresh_db();
    let s = session_create(&path, "cp-save-fail").unwrap();
    session_add_message(&path, &s.id, "user", "q").unwrap();

    let checkpoint_dir = d.path().join("checkpoints");
    std::fs::write(&checkpoint_dir, b"not a dir").unwrap();

    let result = session_add_message(&path, &s.id, "assistant", "a");
    assert!(result.is_err(), "检查点保存失败必须向上报错");

    // 消息已落盘：session_get 读回两条，末条即本次助手消息。
    let persisted = session_get(&path, &s.id).unwrap();
    assert_eq!(persisted.messages.len(), 2);
    assert_eq!(persisted.messages[1].role, "assistant");
    assert_eq!(persisted.messages[1].content, "a");

    // 恢复点绝不存在：load checkpoint 必须 Err，不误报成功。
    assert!(session_load_checkpoint(&path, &s.id).is_err());

    // 清理注入点后，助手消息可正常补上检查点（部分成功语义的自愈路径）。
    std::fs::remove_file(&checkpoint_dir).unwrap();
    session_save_checkpoint(&path, &s.id, HashMap::new()).unwrap();
    assert_eq!(
        session_load_checkpoint(&path, &s.id).unwrap().last_message_idx,
        2
    );
}

// 清除失败可见性：旧检查点路径被目录占用时，消息尚未落盘就应返 Err（不再吞错）。
#[test]
fn test_add_message_clear_failure_visible_and_nothing_persisted() {
    let (d, path) = fresh_db();
    let s = session_create(&path, "cp-clear-fail").unwrap();

    let checkpoint_dir = d.path().join("checkpoints");
    std::fs::create_dir_all(checkpoint_dir.join(format!("{}.json", s.id))).unwrap();

    let result = session_add_message(&path, &s.id, "user", "must not persist");
    assert!(result.is_err(), "旧检查点清除失败必须向上报错");

    // 消息未落盘：会话仍为空（清除失败在落盘前短路，无部分副作用）。
    let persisted = session_get(&path, &s.id).unwrap();
    assert!(persisted.messages.is_empty());
}

// 会话库损坏保留旧检查点：先严格加载失败于清除之前，旧检查点不得被误删。
// 损坏方式为写坏 JSON（类型/内容层，与 root 是否绕过权限位无关）。
#[test]
fn test_add_message_corrupt_store_keeps_existing_checkpoint() {
    use std::collections::HashMap;
    let (_d, path) = fresh_db();
    let s = session_create(&path, "cp-corrupt-keep").unwrap();
    session_save_checkpoint(&path, &s.id, HashMap::new()).unwrap();
    let before = session_load_checkpoint(&path, &s.id).unwrap();

    std::fs::write(&path, b"{not valid json").unwrap();

    let result = session_add_message(&path, &s.id, "user", "must not persist");
    assert!(result.is_err(), "会话库损坏时严格加载必须报错");

    // 旧检查点未被清除：仍可读回且与保存时一致。
    let after = session_load_checkpoint(&path, &s.id).unwrap();
    assert_eq!(after.session_id, before.session_id);
    assert_eq!(after.last_message_idx, before.last_message_idx);
}

// 不存在会话的检查点保存：返 Err，不得写出下标为 0 的假检查点。
#[test]
fn test_save_checkpoint_missing_session_errors_and_writes_nothing() {
    use std::collections::HashMap;
    let (d, path) = fresh_db();

    let result = session_save_checkpoint(&path, "ghost", HashMap::new());
    assert!(result.is_err(), "会话不存在必须报错，不得写假检查点");

    // 先取会话后建目录：连 checkpoints 目录都不应被建出来。
    assert!(!d.path().join("checkpoints").exists());
    assert!(session_load_checkpoint(&path, "ghost").is_err());
}

// 无预检删除（第七批）：不存在的检查点清除必须 Ok（delete 结果 NotFound 放行）；
// 已存在的文件清除后 load 为 Err。竞态本身不可单测注入，窗口由构造消除。
#[test]
fn test_clear_checkpoint_missing_ok_and_existing_removed() {
    use std::collections::HashMap;
    let (_d, path) = fresh_db();
    let s = session_create(&path, "cp-clear-missing").unwrap();

    // 从未保存过检查点：清除 Ok，不得误报清除失败。
    session_clear_checkpoint(&path, &s.id).unwrap();
    session_clear_checkpoint(&path, &s.id).unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_err());

    // 保存后清除：文件真被删，load 为 Err；重复清除仍 Ok。
    session_save_checkpoint(&path, &s.id, HashMap::new()).unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_ok());
    session_clear_checkpoint(&path, &s.id).unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_err());
    session_clear_checkpoint(&path, &s.id).unwrap();
}

// 目录占用检查点路径：非 NotFound 错误真实上抛（与第六批 add_message 短路语义同源）。
#[test]
fn test_clear_checkpoint_directory_occupied_errors() {
    let (d, path) = fresh_db();
    let s = session_create(&path, "cp-clear-isdir").unwrap();

    let checkpoint_dir = d.path().join("checkpoints");
    std::fs::create_dir_all(checkpoint_dir.join(format!("{}.json", s.id))).unwrap();

    let result = session_clear_checkpoint(&path, &s.id);
    assert!(result.is_err(), "路径被目录占用时清除必须真实报错");
}
