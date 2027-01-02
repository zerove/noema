use super::*;

fn test_message(content: &str) -> Message {
    Message {
        role: "user".to_string(),
        content: content.to_string(),
        created_at: now_iso(),
        estimated_tokens: 0,
        is_compressed: false,
    }
}

fn create_test_session(id: &str, messages: Vec<Message>) -> Session {
    Session {
        id: id.to_string(),
        name: "Test Session".to_string(),
        created_at: now_iso(),
        updated_at: now_iso(),
        message_count: messages.len() as u64,
        messages,
        metadata: HashMap::new(),
        parent_session_id: None,
        child_session_ids: Vec::new(),
    }
}

// ── Version History ────────────────────────────────────────────

#[test]
fn test_version_history_new() {
    let hist = VersionHistory::new("ses_1");
    assert_eq!(hist.session_id, "ses_1");
    assert!(hist.versions.is_empty());
    assert_eq!(hist.len(), 0);
}

#[test]
fn test_version_history_snapshot() {
    let session = create_test_session("ses_1", vec![test_message("Hello"), test_message("World")]);
    let version = VersionHistory::snapshot(&session, Some("Initial state".to_string()));
    assert_eq!(version.session_id, "ses_1");
    assert_eq!(version.messages.len(), 2);
    assert_eq!(version.commit_message, Some("Initial state".to_string()));
}

#[test]
fn test_version_history_push_and_get() {
    let session = create_test_session("ses_1", vec![test_message("msg1")]);
    let mut hist = VersionHistory::new("ses_1");
    let v1 = VersionHistory::snapshot(&session, None);
    let v1_version = v1.version.clone();
    hist.push(v1);

    assert_eq!(hist.len(), 1);
    assert!(hist.get_version(&v1_version).is_some());
    assert!(hist.get_version("nonexistent").is_none());
    assert!(hist.latest().is_some());
}

// ── Diff / Merge ───────────────────────────────────────────────

#[test]
fn test_diff_empty() {
    let msgs = vec![test_message("msg1")];
    let diff = SessionDiff::compute("ses_1", &msgs, &msgs, &HashMap::new(), &HashMap::new());
    assert!(diff.is_empty());
}

#[test]
fn test_diff_append() {
    let old = vec![test_message("msg1")];
    let new = vec![test_message("msg1"), test_message("msg2")];
    let diff = SessionDiff::compute("ses_1", &old, &new, &HashMap::new(), &HashMap::new());
    assert!(!diff.is_empty());
    assert_eq!(diff.operations.len(), 1);
    match &diff.operations[0] {
        DiffOp::Insert { index, message } => {
            assert_eq!(*index, 1);
            assert_eq!(message.content, "msg2");
        },
        _ => panic!("expected Insert"),
    }
}

#[test]
fn test_diff_delete() {
    let old = vec![test_message("msg1"), test_message("msg2")];
    let new = vec![test_message("msg1")];
    let diff = SessionDiff::compute("ses_1", &old, &new, &HashMap::new(), &HashMap::new());
    assert!(!diff.is_empty());
    assert_eq!(diff.operations.len(), 1);
    match &diff.operations[0] {
        DiffOp::Delete { index, .. } => assert_eq!(*index, 1),
        _ => panic!("expected Delete"),
    }
}

#[test]
fn test_diff_modify() {
    let old = vec![test_message("hello")];
    let new = vec![test_message("hi there")];
    let diff = SessionDiff::compute("ses_1", &old, &new, &HashMap::new(), &HashMap::new());
    assert!(!diff.is_empty());
    assert_eq!(diff.operations.len(), 1);
    match &diff.operations[0] {
        DiffOp::Modify {
            index, new_message, ..
        } => {
            assert_eq!(*index, 0);
            assert_eq!(new_message.content, "hi there");
        },
        _ => panic!("expected Modify"),
    }
}

#[test]
fn test_diff_apply() {
    let session = create_test_session("ses_1", vec![test_message("msg1")]);
    let new_msgs = vec![test_message("msg1"), test_message("msg2")];
    let diff = SessionDiff::compute(
        "ses_1",
        &session.messages,
        &new_msgs,
        &session.metadata,
        &HashMap::new(),
    );

    let merged = diff.apply(&session).unwrap();
    assert_eq!(merged.messages.len(), 2);
    assert_eq!(merged.messages[1].content, "msg2");
}

#[test]
fn test_merge_branches_append_only() {
    let base = vec![test_message("base")];
    let branch_a = vec![test_message("base"), test_message("from_a")];
    let branch_b = vec![test_message("base"), test_message("from_b")];

    let merged = merge_branches(&base, &branch_a, &branch_b);
    assert_eq!(merged.len(), 3); // base + from_a + from_b
    assert_eq!(merged[1].content, "from_a");
    assert_eq!(merged[2].content, "from_b");
}

#[test]
fn test_merge_branches_no_changes() {
    let base = vec![test_message("base")];
    let merged = merge_branches(&base, &base, &base);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].content, "base");
}

// ── Shared Sessions ────────────────────────────────────────────

#[test]
fn test_shared_session_registry() {
    let mut reg = SharedSessionRegistry::new();
    let share_id = reg.share("ses_1", AccessLevel::Read, vec![], None);
    assert!(reg.shares.contains_key(&share_id));

    let lookup = reg.lookup(&share_id);
    assert!(lookup.is_some());
    assert_eq!(lookup.unwrap().session_id, "ses_1");
}

#[test]
fn test_shared_session_access() {
    let mut reg = SharedSessionRegistry::new();
    let share_id = reg.share("ses_1", AccessLevel::Read, vec!["user1".to_string()], None);

    // Authorized user
    let access = reg.check_access(&share_id, "user1");
    assert_eq!(access, Some(AccessLevel::Read));

    // Unauthorized user
    let access = reg.check_access(&share_id, "user2");
    assert_eq!(access, None);
}

#[test]
fn test_shared_session_expiry() {
    let mut reg = SharedSessionRegistry::new();
    // Expired in the past
    let share_id = reg.share(
        "ses_1",
        AccessLevel::Read,
        vec![],
        Some("2020-01-01T00:00:00.000Z".to_string()),
    );

    let access = reg.check_access(&share_id, "user1");
    assert_eq!(access, None); // Expired
}

#[test]
fn test_shared_session_revoke() {
    let mut reg = SharedSessionRegistry::new();
    let share_id = reg.share("ses_1", AccessLevel::Write, vec![], None);
    assert!(reg.lookup(&share_id).is_some());

    let revoked = reg.revoke(&share_id);
    assert!(revoked.is_some());
    assert!(reg.lookup(&share_id).is_none());
}

#[test]
fn test_shared_session_list() {
    let mut reg = SharedSessionRegistry::new();
    reg.share("ses_1", AccessLevel::Read, vec![], None);
    reg.share("ses_1", AccessLevel::Write, vec![], None);

    let shares = reg.list_for_session("ses_1");
    assert_eq!(shares.len(), 2);
}

// ── Branches ───────────────────────────────────────────────────

#[test]
fn test_session_branches_new() {
    let branches = SessionBranches::new("ses_1");
    assert_eq!(branches.active_branch, "main");
    assert!(branches.branches.contains_key("main"));
}

#[test]
fn test_session_branches_create() {
    let mut branches = SessionBranches::new("ses_1");
    branches.create_branch("experiment", Some("testing".to_string()), "v1").unwrap();
    assert!(branches.branches.contains_key("experiment"));
}

#[test]
fn test_session_branches_switch() {
    let mut branches = SessionBranches::new("ses_1");
    branches.create_branch("dev", None, "v1").unwrap();
    branches.switch("dev").unwrap();
    assert_eq!(branches.active_branch, "dev");
}

#[test]
fn test_session_branches_switch_nonexistent() {
    let mut branches = SessionBranches::new("ses_1");
    assert!(branches.switch("nonexistent").is_err());
}

#[test]
fn test_session_branches_duplicate_name() {
    let mut branches = SessionBranches::new("ses_1");
    assert!(branches.create_branch("main", None, "v1").is_err());
}

// ── Collaboration Events ───────────────────────────────────────

#[test]
fn test_collaboration_log() {
    let mut log = CollaborationLog::new("ses_1");
    let evt = CollaborationEvent::new(
        "ses_1",
        "user1",
        CollaborationEventType::Branched {
            branch_name: "experiment".to_string(),
        },
    );
    log.push(evt);
    assert_eq!(log.events.len(), 1);
}

#[test]
fn test_collaboration_log_recent() {
    let mut log = CollaborationLog::new("ses_1");
    for i in 0..5 {
        let evt = CollaborationEvent::new(
            "ses_1",
            "user1",
            CollaborationEventType::MessageAdded { index: i },
        );
        log.push(evt);
    }

    let recent = log.recent(3);
    assert_eq!(recent.len(), 3);
}

#[test]
fn test_concurrent_save_same_file_whole_overwrite_intact() {
    // save 为整对象覆盖（后写者胜），非追加：本测只断言两线程均 Ok、
    // 落盘恒为某一完整写入版本、无 .tmp/.lock 残留，不假扮 append 不丢。
    let tmp = tempfile::tempdir().expect("tempdir");
    // save_json_file 的 path 取 parent 作目录根：用 <tmp>/dummy 落盘到 <tmp>/shared_sessions.json。
    let anchor = tmp.path().join("dummy");
    std::fs::write(&anchor, b"x").expect("seed anchor");
    let mut handles = Vec::new();
    for writer in 0..2 {
        let path = anchor.clone();
        handles.push(std::thread::spawn(move || {
            let mut reg = SharedSessionRegistry::new();
            for i in 0..10 {
                reg.share(
                    &format!("ses-w{writer}-{i}"),
                    AccessLevel::Write,
                    vec![],
                    None,
                );
                reg.save(&path).expect("concurrent save");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("writer thread");
    }

    let loaded = SharedSessionRegistry::load(&anchor).expect("load intact json");
    assert!(
        matches!(loaded.shares.len(), 10),
        "整覆盖后写者胜，应为某一完整写入版本的 10 条，实际 {}",
        loaded.shares.len()
    );
    let residue: Vec<String> = std::fs::read_dir(tmp.path())
        .expect("read_dir")
        .filter_map(|e| e.ok().and_then(|e| e.file_name().into_string().ok()))
        .filter(|n| n.contains(".tmp.") || n.contains(".tmp") || n.ends_with(".lock"))
        .collect();
    assert!(residue.is_empty(), "无临时/锁残留: {residue:?}");
}
