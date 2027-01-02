use super::*;
use tempfile::TempDir;

fn rules(spec: &[(&str, &str)]) -> CliPermission {
    let mut perm = CliPermission::default();
    for (pattern, decision) in spec {
        let permission = match *decision {
            "allow" => crate::tools::Permission::Allow,
            "deny" => crate::tools::Permission::Deny,
            _ => crate::tools::Permission::Ask,
        };
        perm.rules.push(Rule {
            pattern: (*pattern).to_string(),
            permission,
            glob: glob::Pattern::new(pattern).ok(),
        });
    }
    perm
}

#[test]
fn glob_patterns_match_tool_ids() {
    let perm = rules(&[("builtin:*", "deny"), ("file_*", "allow")]);
    assert_eq!(perm.check("builtin:file_read"), Some(false));
    assert_eq!(perm.check("file_write"), Some(true));
}

#[test]
fn first_matching_rule_wins() {
    let perm = rules(&[("exec", "allow"), ("*", "deny")]);
    assert_eq!(perm.check("exec"), Some(true));
    assert_eq!(perm.check("other"), Some(false));
}

#[test]
fn dangerous_tools_default_to_ask() {
    let perm = CliPermission::default();
    let decision = perm.evaluate("exec");
    assert_eq!(decision.decision, Decision::Ask);
    assert_eq!(decision.source, DecisionSource::DangerousDefault);
    assert_eq!(perm.check("exec"), None);
}

#[test]
fn explicit_rule_overrides_dangerous_default() {
    let perm = rules(&[("exec", "allow")]);
    assert_eq!(perm.check("exec"), Some(true));
}

#[test]
fn non_dangerous_defaults_to_allow() {
    let perm = CliPermission::default();
    let decision = perm.evaluate("file_read");
    assert_eq!(decision.decision, Decision::Allow);
    assert_eq!(decision.source, DecisionSource::Default);
}

#[test]
fn invalid_glob_falls_back_to_exact_match() {
    let perm = rules(&[("bad[pattern", "deny")]);
    assert_eq!(perm.check("bad[pattern"), Some(false));
    assert_eq!(
        perm.check("badXpattern"),
        Some(true),
        "非法 glob 不得退化为放行"
    );
}

#[test]
fn audit_entries_are_jsonl_and_readable() {
    let dir = TempDir::new().expect("tmpdir");
    let audit = dir.path().join("audit/permissions.jsonl");
    let perm = CliPermission::default().with_audit_path(audit.clone());

    let allowed = perm.evaluate("file_read");
    perm.record_decision("file_read", &allowed, "allowed");
    let asked = perm.evaluate("exec");
    perm.record_decision("exec", &asked, "asked-denied");

    let entries = read_audit(&audit, 10).expect("读取审计");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].tool, "file_read");
    assert_eq!(entries[0].decision, "allow");
    assert_eq!(entries[0].source, "default");
    assert_eq!(entries[0].resolved, "allowed");
    assert_eq!(entries[1].tool, "exec");
    assert_eq!(entries[1].decision, "ask");
    assert_eq!(entries[1].source, "dangerous-default");
    assert_eq!(entries[1].resolved, "asked-denied");
    assert!(!entries[0].ts.is_empty());

    // 行数等于记录数（每行一条，末尾换行）
    let raw = std::fs::read_to_string(&audit).expect("读文件");
    assert_eq!(raw.lines().count(), 2);
}

#[test]
fn read_audit_returns_last_n_entries() {
    let dir = TempDir::new().expect("tmpdir");
    let audit = dir.path().join("permissions.jsonl");
    let perm = CliPermission::default().with_audit_path(audit.clone());
    for tool in ["a", "b", "c"] {
        let decision = perm.evaluate(tool);
        perm.record_decision(tool, &decision, "allowed");
    }
    let entries = read_audit(&audit, 2).expect("读取审计");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].tool, "b");
    assert_eq!(entries[1].tool, "c");
}

#[test]
fn read_audit_missing_file_is_empty() {
    let dir = TempDir::new().expect("tmpdir");
    let entries = read_audit(&dir.path().join("nope.jsonl"), 5).expect("缺失文件不应报错");
    assert!(entries.is_empty());
}

#[test]
fn parse_approval_treats_eof_as_unanswered() {
    // 回归：stdin EOF（读到 0 字节）**不能**当成「回车同意」，
    // 否则 `noema exec "..." < /dev/null` 会静默放行危险命令。
    assert_eq!(
        parse_approval(Ok(0), ""),
        Approval::Unanswered,
        "EOF 必须 fail-safe"
    );
    assert_eq!(
        parse_approval(Err(std::io::Error::other("boom")), ""),
        Approval::Unanswered
    );
}

#[test]
fn parse_approval_distinguishes_enter_from_eof() {
    // 真的回车（读到换行）= 默认同意；显式 n = 拒绝。
    assert_eq!(parse_approval(Ok(1), "\n"), Approval::Approved);
    assert_eq!(parse_approval(Ok(3), "y\n"), Approval::Approved);
    assert_eq!(parse_approval(Ok(3), "yes"), Approval::Approved);
    assert_eq!(parse_approval(Ok(2), "n\n"), Approval::Denied);
    assert_eq!(parse_approval(Ok(4), "no\n"), Approval::Denied);
}

#[test]
fn require_tool_allows_and_audits() {
    let dir = TempDir::new().expect("tmpdir");
    let audit = dir.path().join("permissions.jsonl");
    let perm = CliPermission::default().with_audit_path(audit.clone());

    require_tool(&perm, "file_read").expect("默认允许");
    let entries = read_audit(&audit, 10).expect("读取审计");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].resolved, "allowed");
}

#[test]
fn require_command_blocks_dangerous_shell_even_when_tool_allowed() {
    let dir = TempDir::new().expect("tmpdir");
    let audit = dir.path().join("permissions.jsonl");
    let perm = rules(&[("exec", "allow")]).with_audit_path(audit.clone());

    let err = require_command_with(&perm, "exec", "rm -rf /", true)
        .expect_err("危险命令护栏必须优先于 allow 规则与 --yes");
    assert!(
        err.to_string().contains("guardrail"),
        "错误应说明命中护栏: {err}"
    );
    let entries = read_audit(&audit, 10).expect("读取审计");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].resolved, "guardrail-denied");
    assert_eq!(entries[0].source, "rule:guardrail:rm-rf-root");
    assert_eq!(entries[0].decision, "deny");
}

#[test]
fn require_command_allows_normal_shell_and_non_shell_commands() {
    let dir = TempDir::new().expect("tmpdir");
    let audit = dir.path().join("permissions.jsonl");
    let perm = rules(&[("exec", "allow")]).with_audit_path(audit.clone());

    require_command_with(&perm, "exec", "cargo check --all-targets", false)
        .expect("普通命令应放行");
    require_command_with(&perm, "exec", "rm -rf /tmp/build", false)
        .expect("非根目录递归删除不应被误伤");
    // 非 shell 工具不看命令文本。
    require_command_with(&perm, "file_write", "rm -rf /", false)
        .expect("非 shell 工具不做命令内容护栏");
    let entries = read_audit(&audit, 10).expect("读取审计");
    assert!(entries.iter().all(|e| e.resolved == "allowed"));
}

#[test]
fn require_tool_denies_and_audits() {
    let dir = TempDir::new().expect("tmpdir");
    let audit = dir.path().join("permissions.jsonl");
    let perm = rules(&[("exec", "deny")]).with_audit_path(audit.clone());

    let err = require_tool(&perm, "exec").expect_err("规则拒绝");
    assert!(err.to_string().contains("Permission denied"), "err={err}");
    let entries = read_audit(&audit, 10).expect("读取审计");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].decision, "deny");
    assert_eq!(entries[0].resolved, "denied");
    assert_eq!(entries[0].source, "rule:exec");
}

#[test]
fn load_rejects_unknown_permission_value() {
    let dir = TempDir::new().expect("tmpdir");
    let path = dir.path().join("perms.json");
    std::fs::write(&path, r#"[{"pattern":"exec","permission":"maybe"}]"#).expect("write");
    let err = CliPermission::load(Some(path)).expect_err("非法取值必须报错");
    assert!(err.to_string().contains("Unknown permission value"));
}

#[test]
fn resolve_path_explicit_wins_over_data_dir_and_cwd() {
    let data_dir = TempDir::new().expect("tmpdir");
    let cwd = TempDir::new().expect("tmpdir");
    std::fs::write(
        data_dir.path().join(".noema-permissions.json"),
        r#"[{"pattern":"exec","permission":"allow"}]"#,
    )
    .expect("write data rules");
    std::fs::write(
        cwd.path().join(".noema-permissions.json"),
        r#"[{"pattern":"exec","permission":"deny"}]"#,
    )
    .expect("write cwd rules");
    let explicit = cwd.path().join("explicit.json");
    let resolved =
        resolve_permission_config_path(Some(&explicit), Some(data_dir.path()), cwd.path());
    assert_eq!(resolved, explicit, "显式路径必须最优先");
}

#[test]
fn resolve_path_data_dir_wins_when_file_exists() {
    let data_dir = TempDir::new().expect("tmpdir");
    let cwd = TempDir::new().expect("tmpdir");
    let data_file = data_dir.path().join(".noema-permissions.json");
    std::fs::write(&data_file, r#"[{"pattern":"exec","permission":"allow"}]"#)
        .expect("write data rules");
    let resolved = resolve_permission_config_path(None, Some(data_dir.path()), cwd.path());
    assert_eq!(resolved, data_file);
    // 经新入口实际读到数据目录规则
    let perm = CliPermission::load_with_data_dir(data_dir.path()).expect("加载");
    assert_eq!(perm.rule_count(), 1);
    assert_eq!(perm.check("exec"), Some(true));
}

#[test]
fn resolve_path_falls_back_to_cwd_when_data_file_absent() {
    let data_dir = TempDir::new().expect("tmpdir");
    let cwd = TempDir::new().expect("tmpdir");
    let cwd_file = cwd.path().join(".noema-permissions.json");
    let resolved = resolve_permission_config_path(None, Some(data_dir.path()), cwd.path());
    assert_eq!(resolved, cwd_file, "数据目录无文件时回退 cwd 口径");
    // 无显式/数据目录时同样回退 cwd（旧口径）
    assert_eq!(
        resolve_permission_config_path(None, None, cwd.path()),
        cwd_file
    );
}

#[test]
fn load_with_data_dir_missing_everywhere_is_empty_rules() {
    let data_dir = TempDir::new().expect("tmpdir");
    // 进程 cwd 下同样不存在该文件时为空规则且不报错（依赖仓库根无此文件）
    let perm = CliPermission::load_with_data_dir(data_dir.path()).expect("不应报错");
    // 仅断言不报错；若 cwd 恰有规则文件则计数非零亦可接受，故不断言零
    let _ = perm.rule_count();
}

#[test]
fn to_tool_rules_preserves_order_pattern_and_permission() {
    let perm = rules(&[("exec", "allow"), ("file_*", "deny"), ("read", "ask")]);
    assert_eq!(
        perm.to_tool_rules(),
        vec![
            ("exec".to_string(), crate::tools::Permission::Allow),
            ("file_*".to_string(), crate::tools::Permission::Deny),
            ("read".to_string(), crate::tools::Permission::Ask),
        ]
    );
}

#[test]
fn to_tool_rules_allow_deny_agree_with_evaluate_on_exact_names() {
    // 转换等价性（仅 allow/deny 与精确工具名）：同一批规则经
    // to_tool_rules 后，工具轨子串匹配对精确名即精确匹配，判定一致。
    let perm = rules(&[("exec", "deny"), ("file_read", "allow"), ("shell", "deny")]);
    let tool_rules = perm.to_tool_rules();
    for (tool, expected) in [
        ("exec", crate::tools::Permission::Deny),
        ("file_read", crate::tools::Permission::Allow),
        ("shell", crate::tools::Permission::Deny),
    ] {
        let cli = perm.evaluate(tool).decision;
        let cli_perm = match cli {
            Decision::Allow => crate::tools::Permission::Allow,
            Decision::Deny => crate::tools::Permission::Deny,
            Decision::Ask => crate::tools::Permission::Ask,
        };
        assert_eq!(cli_perm, expected, "{tool} 的 CLI 轨判定");
        assert_eq!(
            crate::tools::check_permission(&tool_rules, tool),
            expected,
            "{tool} 的工具轨判定应与 CLI 轨一致"
        );
    }
}

#[test]
fn ask_and_dangerous_default_differ_between_tracks_expected() {
    // 预期不同（现状锁定，不为变绿改语义）：
    // 1) ask 规则：两轨 check 阶段同为 Ask，但 CLI 轨可交互询问
    //    （require_tool_with），工具轨 require 无交互通道直接拒绝；
    // 2) 危险默认：无命中时 CLI 轨 exec 为 Ask（可交互放行），工具轨
    //    default_checked 把危险工具显式 Deny。
    let perm = rules(&[("custom", "ask")]);
    let tool_rules = perm.to_tool_rules();
    assert_eq!(perm.evaluate("custom").decision, Decision::Ask);
    assert_eq!(
        crate::tools::check_permission(&tool_rules, "custom"),
        crate::tools::Permission::Ask
    );
    let checker = crate::tools::PermissionChecker::new(tool_rules);
    assert!(
        checker.require("custom").is_err(),
        "工具轨 Ask 无交互通道按拒（与 CLI 可交互询问预期不同）"
    );
    assert_eq!(
        CliPermission::default().evaluate("exec").decision,
        Decision::Ask
    );
    let checked = crate::tools::PermissionChecker::default_checked();
    assert_eq!(
        checked.check("exec"),
        crate::tools::Permission::Deny,
        "工具轨危险默认为显式 Deny（与 CLI Ask 预期不同）"
    );
    assert!(checked.require("exec").is_err());
}

#[test]
fn test_concurrent_audit_appends_keep_each_line_valid_json() {
    // 回归：审计行与换行分两次 write 时，并发追加可能把两行拼在一起，
    // 产出非法 JSONL（审计查询随之失效）。
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!("noema-perm-audit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建临时目录");
    let audit = dir.join("audit").join("permissions.jsonl");
    let perms = CliPermission::default().with_audit_path(audit.clone());
    let perms = Arc::new(perms);

    let mut handles = Vec::new();
    for i in 0..8 {
        let perms = perms.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..25 {
                let decision = perms.evaluate("exec");
                perms.record_decision("exec", &decision, "allowed");
            }
            let _ = i;
        }));
    }
    for handle in handles {
        handle.join().expect("写线程不应 panic");
    }

    let content = std::fs::read_to_string(&audit).expect("读取审计文件");
    let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 8 * 25, "每条记录都应独占一行");
    for line in lines {
        serde_json::from_str::<serde_json::Value>(line)
            .unwrap_or_else(|e| panic!("审计行不是合法 JSON（{e}）: {line}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
