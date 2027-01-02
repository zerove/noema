use super::*;

// ── #03 异步渲染：脏标记与消息行数缓存 ──────────────────
fn dirty_test_app(dir: &std::path::Path) -> App {
    App::new(
        dir.to_path_buf(),
        "localhost:50051".into(),
        "http://[::1]:8080".into(),
    )
}

#[tokio::test]
async fn test_dirty_flag_initial_true_and_take_clears() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = dirty_test_app(dir.path());
    assert!(app.needs_redraw, "首帧必须绘制");
    assert!(app.take_dirty());
    assert!(!app.needs_redraw);
    assert!(!app.take_dirty(), "无变更时不应重复触发绘制");
}

#[tokio::test]
async fn test_dirty_flag_set_by_log_and_toast() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = dirty_test_app(dir.path());
    assert!(app.take_dirty());
    app.add_log(LogEntry::Info("x".into()));
    assert!(app.take_dirty(), "add_log 应标脏");
    app.add_toast(app::ToastKind::Info, "hi");
    assert!(app.take_dirty(), "add_toast 应标脏");
    // 无过期条目时 prune 不标脏
    app.prune_expired_toasts();
    assert!(!app.take_dirty(), "无变化的 prune 不应标脏");
}

#[tokio::test]
async fn test_cached_msg_lines_matches_direct_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = dirty_test_app(dir.path());
    let plain = "line one\nline two\nline three";
    assert_eq!(
        app.cached_msg_lines(0, plain, false),
        crate::tui::helpers::count_message_lines(plain, false)
    );
    assert!(app.msg_line_cache.contains_key(&0), "首次计算应回填缓存");
    // 同内容同展开态再次命中缓存，值不变
    assert_eq!(app.cached_msg_lines(0, plain, false), 3);
    // 内容变化后哈希不匹配，重新计算
    let changed = "only line";
    assert_eq!(app.cached_msg_lines(0, changed, false), 1);
}

#[tokio::test]
async fn test_set_session_detail_invalidates_cache_on_switch() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = dirty_test_app(dir.path());
    let mk = |id: &str, n: usize| crate::tools::Session {
        id: id.into(),
        name: id.into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        message_count: n as u64,
        messages: (0..n)
            .map(|_| crate::tools::Message {
                role: "user".into(),
                content: "hello".into(),
                created_at: "2026-01-01T00:00:00Z".into(),
                estimated_tokens: 2,
                is_compressed: false,
            })
            .collect(),
        metadata: std::collections::HashMap::new(),
        parent_session_id: None,
        child_session_ids: Vec::new(),
    };
    app.set_session_detail(Some(mk("s1", 1)));
    let _ = app.cached_msg_lines(0, "hello", false);
    assert!(!app.msg_line_cache.is_empty());
    // 切到另一会话：缓存必须失效
    app.set_session_detail(Some(mk("s2", 1)));
    assert!(app.msg_line_cache.is_empty(), "切换会话应清空行数缓存");
    // 同会话追加消息（长度变化）同样失效
    let _ = app.cached_msg_lines(0, "hello", false);
    assert!(!app.msg_line_cache.is_empty());
    app.set_session_detail(Some(mk("s2", 2)));
    assert!(app.msg_line_cache.is_empty(), "消息数变化应清空行数缓存");
}

// ── TUI 续接呈现检查点（--continue）──────────────────────

#[test]
fn checkpoint_continue_presents_saved_after_assistant_turn() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sessions.json");
    let s = crate::tools::session_create(&db, "cp-present").unwrap();
    crate::tools::session_add_message(&db, &s.id, "user", "hello").unwrap();
    crate::tools::session_add_message(&db, &s.id, "assistant", "hi there").unwrap();

    let outcome = continue_last_session(&db, &s.id).unwrap().expect("session must exist");
    let cp = outcome.checkpoint.expect("assistant turn must checkpoint");
    assert_eq!(cp.session_id, s.id);
    assert_eq!(cp.last_message_idx, 2);
    assert!(!cp.timestamp.is_empty());
    assert_eq!(
        outcome.summary,
        format!("检查点：已保存到第 2 条 / {}", cp.timestamp)
    );
    assert_eq!(outcome.session.messages.len(), 2);
}

#[test]
fn checkpoint_continue_presents_none_without_assistant_turn() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sessions.json");
    let s = crate::tools::session_create(&db, "cp-none").unwrap();
    crate::tools::session_add_message(&db, &s.id, "user", "only user").unwrap();

    let outcome = continue_last_session(&db, &s.id).unwrap().expect("session must exist");
    assert!(outcome.checkpoint.is_none());
    assert_eq!(outcome.summary, "检查点：无（尚无已完成回合）");
}

#[tokio::test]
async fn checkpoint_presented_summary_cleared_on_session_change() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sessions.json");
    let s = crate::tools::session_create(&db, "cp-clear").unwrap();
    crate::tools::session_add_message(&db, &s.id, "assistant", "done").unwrap();
    let outcome = continue_last_session(&db, &s.id).unwrap().unwrap();

    let mut app = App::new(
        dir.path().to_path_buf(),
        "addr".into(),
        "http://[::1]:8080".into(),
    );
    app.set_continued_session(outcome.session.clone(), outcome.summary.clone());
    assert_eq!(
        app.session_checkpoint_summary.as_deref(),
        Some(outcome.summary.as_str())
    );
    assert!(app
        .session_checkpoint_summary
        .as_ref()
        .unwrap()
        .starts_with("检查点：已保存到第 1 条"));

    // 切换到另一会话：旧摘要必须清掉，不得残留误导。
    let other = crate::tools::session_create(&db, "other").unwrap();
    app.set_session_detail(Some(other));
    assert!(app.session_checkpoint_summary.is_none());

    // 会话不存在：续接辅助如实返回 None。
    assert!(continue_last_session(&db, &outcome.session.id).is_ok());
    assert!(continue_last_session(&db, "ses_missing_xyz").unwrap().is_none());
}

#[tokio::test]
async fn team_events_update_dashboard_state() {
    let mut app = App::new(
        PathBuf::from("/tmp"),
        "addr".into(),
        "http://[::1]:8080".into(),
    );
    app.apply_bg_op(crate::tui::background::BgOp::TeamConflictDetected(
        crate::tui::background::TeamConflictRow {
            goal_id: "goal-1".into(),
            kind: "write_write".into(),
            key: "src/lib.rs".into(),
            task_ids: vec!["t1".into(), "t2".into()],
        },
    ));
    app.apply_bg_op(crate::tui::background::BgOp::TeamWorkspaceImpact(
        crate::tui::background::TeamImpactRow {
            goal_id: "goal-1".into(),
            batch_index: 2,
            changed_paths: vec!["src/lib.rs".into()],
            affected_task_ids: vec!["t3".into()],
        },
    ));
    assert_eq!(app.team_conflicts.len(), 1);
    assert_eq!(app.team_impacts.len(), 1);
    assert!(app.team_event_status.contains("1 conflicts"));
    assert!(app.team_event_status.contains("1 impacts"));
}

#[tokio::test]
async fn dashboard_renders_team_conflicts_and_impacts() {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    let mut app = App::new(
        PathBuf::from("/tmp"),
        "addr".into(),
        "http://[::1]:8080".into(),
    );
    app.team_conflicts.push(crate::tui::background::TeamConflictRow {
        goal_id: "goal-1".into(),
        kind: "write_write".into(),
        key: "src/lib.rs".into(),
        task_ids: vec!["t1".into(), "t2".into()],
    });
    app.team_impacts.push(crate::tui::background::TeamImpactRow {
        goal_id: "goal-1".into(),
        batch_index: 2,
        changed_paths: vec!["src/lib.rs".into()],
        affected_task_ids: vec!["t3".into()],
    });
    let mut term = Terminal::new(TestBackend::new(120, 36)).unwrap();
    term.draw(|f| {
        let area = f.area();
        crate::tui::dashboard::render_dashboard(f, area, &app);
    })
    .unwrap();
    let rendered = term.backend().to_string();
    assert!(
        rendered.contains("write_write"),
        "conflict row missing: {rendered}"
    );
    assert!(
        rendered.contains("src/lib.rs"),
        "conflict key missing: {rendered}"
    );
    assert!(
        rendered.contains("batch 2"),
        "impact row missing: {rendered}"
    );
    assert!(
        rendered.contains("Team Tasks"),
        "team tasks panel missing: {rendered}"
    );
    assert!(
        rendered.contains("Team Event Log"),
        "team event log panel missing: {rendered}"
    );
}
