#[cfg(test)]
mod health_deep_contract_tests {
    use super::super::parse_health_deep_response;

    fn fixture_path(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../noema-types/test-fixtures")
            .join(name)
    }

    fn load(name: &str) -> serde_json::Value {
        let path = fixture_path(name);
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read fixture {}: {e}", path.display()));
        serde_json::from_str(&raw).expect("fixture must be valid JSON")
    }

    /// 与 bridge 侧读同一份固定件：handler 改了 `/health/deep` 的形状而这里
    /// 没跟上时，这条会先红。
    #[test]
    fn parses_the_shared_ok_fixture() {
        let raw = load("health_deep_ok.json");
        let (all_ok, components, _) =
            parse_health_deep_response(&raw).expect("ok fixture must parse");
        assert!(all_ok, "an `ok` payload must not be reported as degraded");
        for name in ["session_db", "shared_http", "kernel", "token_budget"] {
            assert!(
                components.contains_key(name),
                "component `{name}` disappeared from the parsed payload; the bridge \
                 contract changed"
            );
        }
    }

    #[test]
    fn parses_the_shared_degraded_fixture() {
        let raw = load("health_deep_degraded.json");
        let (all_ok, _, _) = parse_health_deep_response(&raw).expect("degraded fixture must parse");
        assert!(
            !all_ok,
            "a `degraded` payload must not be reported as healthy"
        );
    }
}

#[cfg(test)]
mod health_deep_parse_tests {
    use super::super::parse_health_deep_response;

    /// Captured verbatim from `GET /health/deep` on a running bridge.
    fn live_ok_payload() -> serde_json::Value {
        serde_json::json!({
            "components": {
                "kernel": {"status": "ok"},
                "session_db": {"path": "data/sessions.json", "status": "ok"},
                "shared_http": {"status": "ok"},
                "token_budget": {"cap": null, "exhausted": false, "status": "ok", "usage": 0},
            },
            "status": "ok",
            "version": "0.1.0"
        })
    }

    /// 回归：解析器曾读顶层 `all_ok` 布尔字段，而 bridge 从不返回该字段，
    /// 于是 `:health` 面板永远显示 "DEGRADED (missing fields)" —— 尽管
    /// 请求本身成功。夹具当时凭空捏造了 `all_ok`，把 bug 藏住了。
    #[test]
    fn parses_the_actual_live_response() {
        let (all_ok, components, _back) =
            parse_health_deep_response(&live_ok_payload()).expect("live payload must parse");
        assert!(all_ok, "a healthy bridge must not render as degraded");
        assert_eq!(components.len(), 4);
        assert_eq!(components["kernel"]["status"], "ok");
        assert_eq!(components["token_budget"]["status"], "ok");
    }

    #[test]
    fn absent_component_is_not_a_degradation() {
        let raw = serde_json::json!({
            "components": {
                "shared_http": {"status": "absent"},
                "session_db": {"status": "ok"},
            },
            "status": "ok"
        });
        let (all_ok, _, _) = parse_health_deep_response(&raw).expect("parse");
        assert!(all_ok);
    }

    #[test]
    fn degraded_status_is_reported() {
        let raw = serde_json::json!({
            "components": {"session_db": {"status": "degraded"}},
            "status": "degraded"
        });
        let (all_ok, components, _) = parse_health_deep_response(&raw).expect("parse");
        assert!(!all_ok);
        assert_eq!(components["session_db"]["status"], "degraded");
    }

    /// No top-level `status`: fall back to deriving from components.
    #[test]
    fn derives_verdict_when_status_absent() {
        let ok = serde_json::json!({
            "components": {"a": {"status": "ok"}, "b": {"status": "absent"}}
        });
        assert!(parse_health_deep_response(&ok).expect("parse").0);

        let bad = serde_json::json!({
            "components": {"a": {"status": "degraded"}}
        });
        assert!(!parse_health_deep_response(&bad).expect("parse").0);
    }

    #[test]
    fn missing_components_returns_none() {
        let raw = serde_json::json!({"status": "ok"});
        assert!(parse_health_deep_response(&raw).is_none());
    }
}

#[cfg(test)]
mod dev_checkpoint_tests {
    use super::super::dev_checkpoint_dir;

    #[test]
    fn same_goal_maps_to_same_dir() {
        assert_eq!(
            dev_checkpoint_dir("修复登录"),
            dev_checkpoint_dir("修复登录")
        );
    }

    #[test]
    fn different_goals_map_to_different_dirs() {
        assert_ne!(dev_checkpoint_dir("目标 A"), dev_checkpoint_dir("目标 B"));
    }

    #[test]
    fn goal_with_path_separators_is_sanitized() {
        let dir = dev_checkpoint_dir("../../etc/passwd");
        let name = dir.file_name().expect("文件名").to_string_lossy().to_string();
        assert!(!name.contains('/'), "目录名不应含路径分隔符: {name}");
        assert!(!name.contains(".."), "目录名不应含 ..: {name}");
    }
}

#[cfg(test)]
mod dev_approver_tests {
    use super::super::dev::{dev_permissions, DevAskApprover};
    use super::super::*;
    use crate::permission::CliPermission;
    // `approve` 是 trait 方法：需要把 trait 引入作用域
    use crate::tools::developer::DevApprover;
    use serde_json::json;
    use std::path::{Path, PathBuf};

    /// 每个用例独占目录（并行执行时共用目录会互相覆盖规则文件）。
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "noema-dev-approver-{}-{tag}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        dir
    }

    fn perms(dir: &Path, rules: &str, audit: &Path) -> CliPermission {
        let rules_path = dir.join("rules.json");
        std::fs::write(&rules_path, rules).expect("写规则");
        CliPermission::load(Some(rules_path))
            .expect("加载规则")
            .with_audit_path(audit.to_path_buf())
    }

    #[test]
    fn dev_permissions_reads_rules_from_data_dir() {
        let dir = temp_dir("dev-perms-datadir");
        std::fs::write(
            dir.join(".noema-permissions.json"),
            r#"[{"pattern":"builtin:bash_exec","permission":"deny"}]"#,
        )
        .expect("写入数据目录规则文件");
        let perms = dev_permissions(&dir);
        assert_eq!(perms.rule_count(), 1, "应读到数据目录中的一条规则");
        assert_eq!(
            perms.check("builtin:bash_exec"),
            Some(false),
            "deny 规则应拒绝该工具"
        );
        assert_eq!(
            perms.audit_path(),
            dir.join("audit").join("permissions.jsonl"),
            "审计路径应与主路径同口径挂到数据目录下"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dev_permissions_without_file_is_empty_rules() {
        let dir = temp_dir("dev-perms-empty");
        let perms = dev_permissions(&dir);
        assert_eq!(perms.rule_count(), 0, "无规则文件时应为空规则");
        assert_eq!(
            perms.audit_path(),
            dir.join("audit").join("permissions.jsonl"),
            "无规则文件时审计路径仍应挂到数据目录下"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_permissions_with_warning_corrupt_json_falls_back_with_warning() {
        let dir = temp_dir("perms-warn-corrupt");
        let rules_file = dir.join(".noema-permissions.json");
        std::fs::write(&rules_file, "{ this is not valid json [").expect("写入坏 JSON");
        let (perms, warning) = load_permissions_with_warning(&dir);
        assert_eq!(
            perms.rule_count(),
            0,
            "坏 JSON 时应回退为空规则（回退语义不变）"
        );
        assert_eq!(
            perms.audit_path(),
            dir.join("audit").join("permissions.jsonl"),
            "回退时审计路径仍应挂到数据目录下"
        );
        let warning = warning.expect("坏 JSON 应产生告警");
        assert!(
            warning.contains(&rules_file.display().to_string()),
            "告警文案应含规则文件路径，实际：{warning}"
        );
        assert!(
            warning.contains("Failed to parse permission config"),
            "告警文案应含原始错误关键字（anyhow 上下文），实际：{warning}"
        );
        assert!(
            warning.contains("已回退"),
            "告警文案应说明回退语义，实际：{warning}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_permissions_with_warning_valid_rules_no_warning() {
        let dir = temp_dir("perms-warn-valid");
        std::fs::write(
            dir.join(".noema-permissions.json"),
            r#"[{"pattern":"builtin:bash_exec","permission":"deny"}]"#,
        )
        .expect("写入合法规则文件");
        let (perms, warning) = load_permissions_with_warning(&dir);
        assert!(warning.is_none(), "合法规则不应产生告警，实际：{warning:?}");
        assert_eq!(perms.rule_count(), 1, "应读到一条规则");
        assert_eq!(
            perms.check("builtin:bash_exec"),
            Some(false),
            "deny 规则应生效（拒绝该工具）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_permissions_with_warning_missing_file_no_warning() {
        // 前提：两处候选（数据目录与当前工作目录）皆不存在时 load_with_data_dir
        // 返回 Ok 空规则，不得误报。若当前工作目录恰存在同名文件，本用例前提失效。
        let cwd_file = std::path::PathBuf::from(".").join(".noema-permissions.json");
        if cwd_file.exists() {
            eprintln!("跳过：当前工作目录存在 .noema-permissions.json，前提不成立");
            return;
        }
        let dir = temp_dir("perms-warn-missing");
        let (perms, warning) = load_permissions_with_warning(&dir);
        assert!(
            warning.is_none(),
            "无规则文件时不应产生告警，实际：{warning:?}"
        );
        assert_eq!(perms.rule_count(), 0, "无规则文件时应为空规则");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn deny_rule_blocks_without_prompting() {
        let dir = temp_dir("deny");
        let audit = dir.join("audit.jsonl");
        let (ask_tx, mut ask_rx) = tokio::sync::mpsc::unbounded_channel::<BgOp>();
        let (_answer_tx, answer_rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
        let approver = DevAskApprover {
            ask: ask_tx,
            answer: tokio::sync::Mutex::new(answer_rx),
            perms: perms(
                &dir,
                r#"[{"pattern":"builtin:bash_exec","permission":"deny"}]"#,
                &audit,
            ),
        };

        let allowed =
            approver.approve("builtin:bash_exec", &json!({})).await.expect("判定不应出错");
        assert!(!allowed, "deny 规则应拒绝执行");
        assert!(
            ask_rx.try_recv().is_err(),
            "deny 不应弹出审批（无需人工确认）"
        );
        let logged = std::fs::read_to_string(&audit).unwrap_or_default();
        assert!(
            logged.contains("\"resolved\":\"denied\""),
            "应写入 denied 审计：{logged}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ask_decision_prompts_and_records_user_answer() {
        let dir = temp_dir("ask");
        let audit = dir.join("audit.jsonl");
        let (ask_tx, mut ask_rx) = tokio::sync::mpsc::unbounded_channel::<BgOp>();
        let (answer_tx, answer_rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
        let approver = DevAskApprover {
            ask: ask_tx,
            answer: tokio::sync::Mutex::new(answer_rx),
            // 危险工具默认 ask（无规则时 builtin:bash_exec 走危险默认）
            perms: perms(&dir, "[]", &audit),
        };

        let pending = tokio::spawn(async move {
            let approver = approver;
            approver.approve("builtin:bash_exec", &json!({})).await
        });

        let ask = ask_rx.recv().await.expect("应下发审批请求");
        match ask {
            BgOp::DevAsk { tool_id } => assert_eq!(tool_id, "builtin:bash_exec"),
            other => panic!("期望 DevAsk，实际 {other:?}"),
        }
        answer_tx.send(true).expect("应答");

        let allowed = pending.await.expect("审批任务应结束").expect("判定不应出错");
        assert!(allowed, "用户放行应通过");
        let logged = std::fs::read_to_string(&audit).unwrap_or_default();
        assert!(
            logged.contains("\"resolved\":\"asked-approved\""),
            "应写入 asked-approved 审计：{logged}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn allowed_tool_runs_without_prompting() {
        let dir = temp_dir("allow");
        let audit = dir.join("audit.jsonl");
        let (ask_tx, mut ask_rx) = tokio::sync::mpsc::unbounded_channel::<BgOp>();
        let (_answer_tx, answer_rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
        let approver = DevAskApprover {
            ask: ask_tx,
            answer: tokio::sync::Mutex::new(answer_rx),
            perms: perms(&dir, "[]", &audit),
        };

        // 非危险工具（文件写）默认放行，不打扰用户
        let allowed =
            approver.approve("builtin:file_write", &json!({})).await.expect("判定不应出错");
        assert!(allowed, "非危险工具应直接放行");
        assert!(ask_rx.try_recv().is_err(), "放行路径不应弹窗");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod stage_metrics_parse_tests {
    use super::super::parse_cognitive_stage_metrics_response;

    #[test]
    fn test_parses_stage_metrics_snapshot() {
        let raw = serde_json::json!({
            "stages": [
                {"stage":"predict","count":2,"duration_seconds_total":1.5,"tokens_total":42},
                {"stage":"execute","count":3,"duration_seconds_total":2.0,"tokens_total":0}
            ]
        });
        let rows = parse_cognitive_stage_metrics_response(&raw).expect("parse");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].stage, "predict");
        assert_eq!(rows[0].count, 2);
        assert_eq!(rows[0].tokens_total, 42);
    }

    #[test]
    fn rejects_missing_or_invalid_shape() {
        assert!(parse_cognitive_stage_metrics_response(&serde_json::json!({})).is_none());
        assert!(
            parse_cognitive_stage_metrics_response(&serde_json::json!({"stages": "bad"})).is_none()
        );
    }
}

#[cfg(test)]
mod team_sse_parse_tests {
    use super::super::{parse_team_sse_data, BgOp};

    #[test]
    fn parses_team_conflict_detected_event() {
        let data = serde_json::json!({
            "type": "custom",
            "event_type": "team_conflict_detected",
            "payload": {
                "goal_id": "goal-1",
                "kind": "write_write",
                "key": "src/lib.rs",
                "task_ids": ["t1", "t2"]
            },
            "timestamp": "2026-12-24T00:00:00Z"
        })
        .to_string();
        let op = parse_team_sse_data(&data).expect("conflict event must parse");
        match op {
            BgOp::TeamConflictDetected(row) => {
                assert_eq!(row.goal_id, "goal-1");
                assert_eq!(row.kind, "write_write");
                assert_eq!(row.key, "src/lib.rs");
                assert_eq!(row.task_ids, vec!["t1".to_string(), "t2".to_string()]);
            },
            other => panic!("unexpected op: {other:?}"),
        }
    }

    #[test]
    fn parses_team_workspace_impact_event() {
        let data = serde_json::json!({
            "type": "custom",
            "event_type": "team_workspace_impact",
            "payload": {
                "goal_id": "goal-2",
                "batch_index": 3,
                "changed_paths": ["a.rs", "b.rs"],
                "affected_task_ids": ["t9"]
            },
            "timestamp": "2026-12-24T00:00:00Z"
        })
        .to_string();
        let op = parse_team_sse_data(&data).expect("impact event must parse");
        match op {
            BgOp::TeamWorkspaceImpact(row) => {
                assert_eq!(row.goal_id, "goal-2");
                assert_eq!(row.batch_index, 3);
                assert_eq!(
                    row.changed_paths,
                    vec!["a.rs".to_string(), "b.rs".to_string()]
                );
                assert_eq!(row.affected_task_ids, vec!["t9".to_string()]);
            },
            other => panic!("unexpected op: {other:?}"),
        }
    }

    #[test]
    fn ignores_non_team_and_invalid_data() {
        let heartbeat = serde_json::json!({"timestamp": "2026-12-24T00:00:00Z"}).to_string();
        assert!(parse_team_sse_data(&heartbeat).is_none());
        assert!(parse_team_sse_data("not json").is_none());
        let other = serde_json::json!({
            "type": "sop_execution_started",
            "sop_id": "s",
            "goal_id": "g",
            "timestamp": "2026-12-24T00:00:00Z"
        })
        .to_string();
        assert!(parse_team_sse_data(&other).is_none());
        // conflict 缺少必需字段时不伪造数据
        let malformed = serde_json::json!({
            "type": "custom",
            "event_type": "team_conflict_detected",
            "payload": {"goal_id": "g"},
            "timestamp": "2026-12-24T00:00:00Z"
        })
        .to_string();
        assert!(parse_team_sse_data(&malformed).is_none());
    }

    #[test]
    fn parses_team_task_lifecycle_and_generic_log() {
        let started = serde_json::json!({
            "type": "custom",
            "event_type": "team_task_started",
            "payload": {"goal_id":"g1","task_id":"t1","agent_id":"coder","tool_id":"mock/fix"},
            "timestamp":"2026-12-31T00:00:00Z"
        })
        .to_string();
        match parse_team_sse_data(&started).expect("task started should parse") {
            BgOp::TeamTaskUpdated(row) => {
                assert_eq!(row.task_id, "t1");
                assert_eq!(row.agent_id, "coder");
                assert_eq!(row.status, "running");
            },
            other => panic!("unexpected {other:?}"),
        }

        let completed = serde_json::json!({
            "type":"custom",
            "event_type":"team_task_completed",
            "payload":{"goal_id":"g1","result":{"task_id":"t1","agent_id":"coder","success":true,"duration_ms":42}},
            "timestamp":"2026-12-31T00:00:01Z"
        }).to_string();
        match parse_team_sse_data(&completed).expect("task completed should parse") {
            BgOp::TeamTaskUpdated(row) => {
                assert_eq!(row.task_id, "t1");
                assert_eq!(row.status, "ok");
                assert_eq!(row.duration_ms, 42);
            },
            other => panic!("unexpected {other:?}"),
        }

        let complete = serde_json::json!({
            "type":"custom",
            "event_type":"team_complete",
            "payload":{"goal_id":"g1","report":{"success":true}},
            "timestamp":"2026-12-31T00:00:02Z"
        })
        .to_string();
        match parse_team_sse_data(&complete).expect("team_complete should parse") {
            BgOp::TeamEventLogged(row) => {
                assert_eq!(row.event_type, "team_complete");
                assert!(row.summary.contains("success=true"));
            },
            other => panic!("unexpected {other:?}"),
        }
    }
}
