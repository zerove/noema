use super::*;

#[test]
fn test_session_export_import() {
    let (d1, path1) = fresh_db();
    let (_d2, path2) = fresh_db();

    let s = session_create(&path1, "export").unwrap();
    let s = session_add_message(&path1, &s.id, "user", "hello").unwrap();

    let export_path = d1.path().join("session_export.json");
    session_export(&path1, &s.id, &export_path).unwrap();

    let imported = session_import(&path2, &export_path).unwrap();
    assert_eq!(imported.id, s.id);
    assert_eq!(imported.name, "export");
    assert_eq!(imported.message_count, 1);

    let fetched = session_get(&path2, &s.id).unwrap();
    assert_eq!(fetched.id, s.id);
}

#[test]
fn test_session_export_html_creates_valid_output() {
    let (d, path) = fresh_db();
    let s = session_create(&path, "html test").unwrap();
    let s = session_add_message(&path, &s.id, "user", "hello world").unwrap();
    let s = session_add_message(&path, &s.id, "assistant", "hi there").unwrap();
    let s = session_add_message(&path, &s.id, "system", "<script>alert('xss')</script>").unwrap();

    let html_path = d.path().join("export.html");
    session_export_html(&path, &s.id, &html_path).unwrap();

    assert!(html_path.exists(), "HTML file should exist");

    let content = std::fs::read_to_string(&html_path).unwrap();
    assert!(
        content.starts_with("<!DOCTYPE html>"),
        "should be valid HTML"
    );
    assert!(
        content.contains("Session: html test"),
        "should contain session name"
    );
    assert!(
        content.contains("hello world"),
        "should contain user message"
    );
    assert!(
        content.contains("hi there"),
        "should contain assistant message"
    );
    assert!(
        content.contains("&lt;script&gt;"),
        "should escape HTML in content (XSS)"
    );
    assert!(
        content.contains("3 messages"),
        "should show message count in stats"
    );
}

fn assert_no_tmp_residue(dir: &std::path::Path) {
    let leftovers: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "导出后不应残留 .tmp- 临时文件: {leftovers:?}"
    );
}

#[test]
fn test_export_json_roundtrip_complete_and_no_tmp_residue() {
    let (d1, path1) = fresh_db();
    let (_d2, path2) = fresh_db();
    let s = session_create(&path1, "export-roundtrip").unwrap();
    let s = session_add_message(&path1, &s.id, "user", "hello roundtrip").unwrap();
    let s = session_add_message(&path1, &s.id, "assistant", "hi roundtrip").unwrap();

    let out_dir = d1.path().join("out");
    // write_atomic 会建父目录，但导出层已显式校验：此路径父目录须先存在（为既有 out 目录手建）
    std::fs::create_dir_all(&out_dir).unwrap();
    let export_path = out_dir.join("session_export.json");
    session_export(&path1, &s.id, &export_path).unwrap();

    let content = std::fs::read_to_string(&export_path).unwrap();
    let parsed: Session = serde_json::from_str(&content).unwrap();
    assert_eq!(parsed.id, s.id);
    assert_eq!(parsed.name, "export-roundtrip");
    assert_eq!(parsed.messages.len(), 2);
    assert_eq!(parsed.messages[0].content, "hello roundtrip");
    assert_eq!(parsed.messages[1].content, "hi roundtrip");

    let imported = session_import(&path2, &export_path).unwrap();
    assert_eq!(imported.id, s.id);
    let fetched = session_get(&path2, &s.id).unwrap();
    assert_eq!(fetched.messages.len(), 2);
    assert_eq!(fetched.messages[1].content, "hi roundtrip");
    assert_no_tmp_residue(&out_dir);
}

#[test]
fn test_export_html_complete_and_no_tmp_residue() {
    let (d, path) = fresh_db();
    let s = session_create(&path, "export-html-atomic").unwrap();
    let s = session_add_message(&path, &s.id, "user", "atomic hello").unwrap();
    let out_dir = d.path().join("html-out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let html_path = out_dir.join("export.html");
    session_export_html(&path, &s.id, &html_path).unwrap();
    let content = std::fs::read_to_string(&html_path).unwrap();
    assert!(content.starts_with("<!DOCTYPE html>"));
    assert!(content.contains("atomic hello"));
    assert!(
        content.contains("1 messages"),
        "HTML 应含完整统计: {content}"
    );
    assert_no_tmp_residue(&out_dir);
}

#[test]
fn test_export_missing_parent_dir_errors_and_creates_nothing() {
    // 父目录语义选择：保留改前 fs::write 报错语义——父目录不存在时返回 ToolError::Io，
    // 不由 write_atomic 静默创建目录，且不留下目标文件或 .tmp- 残留。
    let (d, path) = fresh_db();
    let s = session_create(&path, "export-missing-parent").unwrap();
    let missing_parent = d.path().join("no-such-dir");
    let json_out = missing_parent.join("export.json");
    let err = session_export(&path, &s.id, &json_out).unwrap_err();
    assert!(
        matches!(err, noema_tools_core::ToolError::Io(_)),
        "JSON 导出父目录缺失应为 ToolError::Io，实际: {err:?}"
    );
    let html_out = missing_parent.join("export.html");
    let err = session_export_html(&path, &s.id, &html_out).unwrap_err();
    assert!(
        matches!(err, noema_tools_core::ToolError::Io(_)),
        "HTML 导出父目录缺失应为 ToolError::Io，实际: {err:?}"
    );
    assert!(!missing_parent.exists(), "父目录缺失时不得静默创建");
    assert!(!json_out.exists() && !html_out.exists());
    assert_no_tmp_residue(d.path());
}

#[test]
fn test_session_continue_not_found() {
    let (_d, path) = fresh_db();
    let result = session_continue(&path, "ghost");
    assert!(result.is_err());
}

// 生产接线回归：助手回合落盘自动存检查点、续接真正读回，下标与真实消息数一致。
#[test]
fn test_production_add_message_auto_saves_checkpoint_and_continue_reads_back() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "wired").unwrap();

    // 用户消息只是半轮：不写检查点（已有检查点会被清掉，尚无则无）。
    session_add_message(&path, &s.id, "user", "hello").unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_err());

    // 助手回复落盘 = 回合结束：自动写检查点，下标=真实消息数 2。
    let s = session_add_message(&path, &s.id, "assistant", "hi there").unwrap();
    assert_eq!(s.messages.len(), 2);
    let cp = session_load_checkpoint(&path, &s.id).unwrap();
    assert_eq!(cp.session_id, s.id);
    assert_eq!(cp.last_message_idx, 2);
    assert_eq!(
        cp.metadata.get("trigger_role").map(String::as_str),
        Some("assistant")
    );

    // 下一轮用户消息使旧检查点失效，助手回复后检查点跟进到 4。
    session_add_message(&path, &s.id, "user", "again").unwrap();
    assert!(session_load_checkpoint(&path, &s.id).is_err());
    let s = session_add_message(&path, &s.id, "assistant", "sure").unwrap();
    assert_eq!(s.messages.len(), 4);
    let cp = session_load_checkpoint(&path, &s.id).unwrap();
    assert_eq!(cp.last_message_idx, 4);

    // 续接真正读回同一检查点（与直接 load 一致），会话消息不截断。
    let resumed = session_continue_with_checkpoint(&path, &s.id).unwrap();
    let cp2 = resumed.checkpoint.expect("checkpoint must round-trip");
    assert_eq!(cp2.last_message_idx, cp.last_message_idx);
    assert_eq!(cp2.timestamp, cp.timestamp);
    assert_eq!(resumed.session.messages.len(), 4);
    // 下标指向的正是本轮末条助手消息。
    assert_eq!(
        resumed.session.messages[cp2.last_message_idx - 1].content,
        "sure"
    );
}

#[test]
fn test_continue_with_checkpoint_none_without_completed_turn() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "no-turn").unwrap();
    session_add_message(&path, &s.id, "user", "only user").unwrap();
    let resumed = session_continue_with_checkpoint(&path, &s.id).unwrap();
    assert!(resumed.checkpoint.is_none());
    assert_eq!(resumed.session.messages.len(), 1);
}

// ── 会话回放页渲染（T2.3）────────────────────────────────────

fn msg(role: &str, content: &str) -> Message {
    Message {
        role: role.to_string(),
        content: content.to_string(),
        created_at: "2026-11-11T00:00:00Z".to_string(),
        estimated_tokens: 10,
        is_compressed: false,
    }
}

fn session_with(messages: Vec<Message>, metadata: &[(&str, &str)]) -> Session {
    Session {
        id: "sess-1".to_string(),
        name: "replay".to_string(),
        created_at: "2026-11-11T00:00:00Z".to_string(),
        updated_at: "2026-11-11T01:00:00Z".to_string(),
        message_count: messages.len() as u64,
        messages,
        metadata: metadata.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect(),
        parent_session_id: None,
        child_session_ids: Vec::new(),
    }
}

#[test]
fn test_render_session_html_is_offline_and_escapes_metadata() {
    let html = render_session_html(&session_with(
        vec![msg("user", "hello")],
        &[("trace_id", "abc<&>")],
    ));
    assert!(html.starts_with("<!DOCTYPE html>"));
    // 离线：不引用任何外部资源或脚本
    for forbidden in ["http://", "https://", "<script", "<link "] {
        assert!(!html.contains(forbidden), "回放页不应包含 {forbidden}");
    }
    assert!(html.contains("abc&lt;&amp;&gt;"), "metadata 必须转义");
    assert!(html.contains("1 messages"), "统计信息应包含消息数");
}

#[test]
fn test_render_session_html_timeline_indexes_and_roles() {
    let html = render_session_html(&session_with(
        vec![msg("user", "q"), msg("assistant", "a"), msg("tool", "t")],
        &[],
    ));
    assert!(html.contains("#1/3"));
    assert!(html.contains("#2/3"));
    assert!(html.contains("#3/3"));
    assert!(html.contains("class=\"message user\""));
    assert!(html.contains("class=\"message assistant\""));
    assert!(
        html.contains("class=\"message other\""),
        "未知角色归入 other 样式"
    );
}

#[test]
fn test_render_session_html_folds_tool_call_tags() {
    let html = render_session_html(&session_with(
        vec![msg(
            "assistant",
            "before <tool_call>{\"tool\":\"exec\"}</tool_call> after",
        )],
        &[],
    ));
    assert!(html.contains("<details class=\"tool\">"), "工具调用应折叠");
    assert!(html.contains("🔧 tool call"));
    assert!(
        html.contains("{&quot;tool&quot;:&quot;exec&quot;}"),
        "工具参数需转义后保留"
    );
    assert!(!html.contains("<tool_call>"), "原始标签不应出现在输出中");
    assert!(html.contains("before "));
    assert!(html.contains(" after"));
}

#[test]
fn test_render_session_html_folds_fenced_tool_block() {
    let html = render_session_html(&session_with(
        vec![msg("assistant", "```tool\n{\"cmd\":\"ls\"}\n```")],
        &[],
    ));
    assert!(html.contains("<details class=\"tool\">"));
    assert!(html.contains("{&quot;cmd&quot;:&quot;ls&quot;}"));
    assert!(!html.contains("```"), "fence 标记不应泄漏到输出");
}

#[test]
fn test_render_session_html_colors_diff() {
    let diff = "```diff\n@@ -1 +1 @@\n-old\n+new\n context\n```";
    let html = render_session_html(&session_with(vec![msg("assistant", diff)], &[]));
    assert!(html.contains("<pre class=\"code diff\">"));
    assert!(html.contains("<span class=\"hunk\">@@ -1 +1 @@</span>"));
    assert!(html.contains("<span class=\"del\">-old</span>"));
    assert!(html.contains("<span class=\"add\">+new</span>"));
    assert!(html.contains("<span class=\"ctx\"> context</span>"));
}

#[test]
fn test_render_session_html_keeps_plain_code_block() {
    let html = render_session_html(&session_with(
        vec![msg("assistant", "```rust\nfn main() {}\n```")],
        &[],
    ));
    assert!(html.contains("<pre class=\"code lang-rust\">fn main() {}"));
    assert!(
        !html.contains("<details class=\"tool\">"),
        "普通代码块不应折叠为工具块"
    );
}

#[test]
fn test_render_session_html_escapes_code_block_content() {
    let html = render_session_html(&session_with(
        vec![msg("assistant", "```rust\nlet s = \"<b>\";\n```")],
        &[],
    ));
    assert!(html.contains("&lt;b&gt;"), "代码块内容必须转义");
    assert!(!html.contains("<b>"));
}

#[test]
fn test_render_session_html_handles_unclosed_fence() {
    let html = render_session_html(&session_with(
        vec![msg("assistant", "```diff\n+added\n")],
        &[],
    ));
    assert!(html.contains("<pre class=\"code diff\">"));
    assert!(html.contains("<span class=\"add\">+added</span>"));
}

#[test]
fn test_render_session_html_folds_long_messages() {
    let long = "x".repeat(LONG_MESSAGE_CHARS + 1);
    let html = render_session_html(&session_with(vec![msg("user", &long)], &[]));
    assert!(html.contains("<details class=\"long\">"), "超长消息应折叠");
    assert!(html.contains(&format!("展开全文（{} 字符）", LONG_MESSAGE_CHARS + 1)));
}

#[test]
fn test_render_session_html_does_not_fold_short_messages() {
    let short = "x".repeat(LONG_MESSAGE_CHARS);
    let html = render_session_html(&session_with(vec![msg("user", &short)], &[]));
    assert!(!html.contains("<details class=\"long\">"));
}

#[test]
fn test_render_session_html_trace_badges_sorted_and_filtered() {
    let html = render_session_html(&session_with(
        vec![msg("user", "hi")],
        &[
            ("sop_id", "sop-42"),
            ("trace_id", "trace-7"),
            ("unrelated", "ignored"),
        ],
    ));
    assert!(html.contains("sop_id: sop-42"));
    assert!(html.contains("trace_id: trace-7"));
    assert!(!html.contains("ignored"), "仅 trace/sop 相关键进入徽标");
    let sop_pos = html.find("sop_id: sop-42").expect("sop chip");
    let trace_pos = html.find("trace_id: trace-7").expect("trace chip");
    assert!(sop_pos < trace_pos, "徽标按 key 排序，输出稳定");
}

#[test]
fn test_render_session_html_marks_compressed_messages() {
    let mut message = msg("assistant", "summary");
    message.is_compressed = true;
    let html = render_session_html(&session_with(vec![message], &[]));
    assert!(html.contains("<span class=\"badge\">compressed</span>"));
}
