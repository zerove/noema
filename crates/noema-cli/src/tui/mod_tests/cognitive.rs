use super::*;

// ── Cognitive formatting / REST contract ──────────────
#[test]
fn test_format_cognitive_step_event() {
    let event = noema_sop_model::ExecutionEvent::CognitiveStep {
        step: "Predicting".into(),
        message: "predict node output".into(),
        metrics: Some(noema_sop_model::CognitiveMetrics {
            iteration: 2,
            deviation: 0.35,
            confidence: 0.85,
            progress: 0.5,
            token_cost: 120,
            stability: 0.9,
            info_gain: 0.05,
        }),
    };
    let text = dialog::handlers::format_cognitive_event(&event);
    assert!(text.contains("Step[Predicting]"));
    assert!(text.contains("predict node output"));
    assert!(text.contains("deviation: 0.35"));
    assert!(text.contains("confidence: 0.85"));
    assert!(text.contains("token_cost: 120"));
}

#[test]
fn test_format_micro_reflection_event() {
    let event = noema_sop_model::ExecutionEvent::MicroReflection {
        node_name: "node-1".into(),
        prediction: "expected output".into(),
        actual: "actual output".into(),
        decision: "adjust".into(),
        updates: Some(std::collections::HashMap::from([(
            "temperature".into(),
            serde_json::json!(0.4),
        )])),
        reason: Some("prediction drifted".into()),
    };
    let text = dialog::handlers::format_cognitive_event(&event);
    assert!(text.contains("node-1"));
    assert!(text.contains("prediction: expected output"));
    assert!(text.contains("actual: actual output"));
    assert!(text.contains("decision: adjust"));
    assert!(text.contains("reason: prediction drifted"));
    assert!(text.contains("update temperature: 0.4"));
}

#[test]
fn test_format_tool_call_event() {
    let event = noema_sop_model::ExecutionEvent::ToolCall {
        tool_id: "builtin:file_read".into(),
        phase: "completed".into(),
        duration_ms: Some(12),
        success: Some(true),
        error: None,
    };
    let text = dialog::handlers::format_cognitive_event(&event);
    assert!(text.contains("Tool builtin:file_read: completed"));
    assert!(text.contains("duration: 12ms"));
    assert!(text.contains("success: true"));
}

#[test]
fn test_format_tool_call_failure_event() {
    let event = noema_sop_model::ExecutionEvent::ToolCall {
        tool_id: "builtin:bash_exec".into(),
        phase: "failed".into(),
        duration_ms: Some(30),
        success: Some(false),
        error: Some("permission denied".into()),
    };
    let text = dialog::handlers::format_cognitive_event(&event);
    assert!(text.contains("phase") || text.contains("failed"));
    assert!(text.contains("permission denied"));
}

#[test]
fn test_format_token_usage_event() {
    let event = noema_sop_model::ExecutionEvent::TokenUsage {
        model: Some("gpt-probe".into()),
        prompt_tokens: 10,
        completion_tokens: 20,
        total_tokens: 30,
    };
    let text = dialog::handlers::format_cognitive_event(&event);
    assert!(text.contains("Token usage (gpt-probe)"));
    assert!(text.contains("prompt: 10"));
    assert!(text.contains("completion: 20"));
    assert!(text.contains("total: 30"));
}

#[test]
fn test_cognitive_trace_row_deserialize_from_rest_contract() {
    // 契约测试：与 REST /api/cognitive/trace 返回结构对齐（CognitiveTraceEntry JSON）。
    let json = serde_json::json!({
        "timestamp_ms": 1700000000123_u64,
        "sop_id": "sop-test",
        "event": {
            "CognitiveStep": {
                "step": "Reflecting",
                "message": "reflect on result",
                "metrics": {
                    "iteration": 1,
                    "deviation": 0.1,
                    "confidence": 0.9,
                    "progress": 0.6,
                    "token_cost": 50,
                    "stability": 0.95,
                    "info_gain": 0.02
                }
            }
        }
    });
    let row: background::CognitiveTraceRow =
        serde_json::from_value(json).expect("contract parse failed");
    assert_eq!(row.timestamp_ms, 1700000000123);
    assert_eq!(row.sop_id, "sop-test");
    match row.event {
        noema_sop_model::ExecutionEvent::CognitiveStep { step, metrics, .. } => {
            assert_eq!(step, "Reflecting");
            let m = metrics.expect("metrics present");
            assert_eq!(m.deviation, 0.1);
            assert_eq!(m.confidence, 0.9);
        },
        other => panic!("unexpected event variant: {other:?}"),
    }
}

#[test]
fn test_cognitive_summary_row_deserialize_from_rest_contract() {
    // 契约测试：与 REST /api/cognitive/summary 返回结构对齐（CognitiveTraceSummary JSON）。
    let json = serde_json::json!({
        "total_decisions": 12,
        "step_count": 8,
        "reflection_count": 4,
        "avg_deviation": 0.21,
        "avg_confidence": 0.83,
        "avg_stability": 0.91,
        "avg_info_gain": 0.05,
        "total_token_cost": 430,
        "decision_counts": {"CONTINUE": 3, "ADJUST": 1},
        "first_timestamp_ms": 1700000000000_u64,
        "last_timestamp_ms": 1700000005000_u64
    });
    let summary: background::CognitiveSummaryRow =
        serde_json::from_value(json).expect("summary contract parse failed");
    assert_eq!(summary.total_decisions, 12);
    assert_eq!(summary.step_count, 8);
    assert_eq!(summary.reflection_count, 4);
    assert!((summary.avg_deviation - 0.21).abs() < 1e-9);
    assert!((summary.avg_confidence - 0.83).abs() < 1e-9);
    assert_eq!(summary.total_token_cost, 430);
    assert_eq!(summary.decision_counts.get("ADJUST"), Some(&1));
    assert_eq!(summary.first_timestamp_ms, 1700000000000);
}

/// 契约测试：与 REST `/api/anomaly` 返回结构对齐（bridge 的 AnomalyReport JSON）。
#[test]
fn test_anomaly_row_deserialize_from_rest_contract() {
    let json = serde_json::json!({
        "node_name": "node_a",
        "severity": "high",
        "metric": "duration",
        "observed": 42.0,
        "expected": 10.0,
        "description": "duration deviation",
        "timestamp": 1700000000_u64
    });
    let row: background::AnomalyRow =
        serde_json::from_value(json).expect("anomaly contract parse failed");
    assert_eq!(row.node_name, "node_a");
    assert_eq!(row.severity, "high");
    assert_eq!(row.metric, "duration");
    assert!((row.observed - 42.0).abs() < 1e-9);
    assert!((row.expected - 10.0).abs() < 1e-9);
    assert_eq!(row.timestamp, 1_700_000_000);
}

/// 回归：TUI 的 REST 调用曾拼出 `http://http://[::1]:50051/api/...`。
/// 配置里的 bridge_address 自带 scheme，再加一层前缀 reqwest 直接拒绝解析，
/// 于是健康检查/认知轨迹/技能/工作区全部静默失败。测试用生产默认配置值断言。
#[test]
fn rest_base_never_double_prefixes_scheme() {
    let base = crate::tui::rest_base_from("http://[::1]:8080");
    assert_eq!(base, "http://[::1]:8080");

    let url = format!("{base}/health/deep");
    assert_eq!(url, "http://[::1]:8080/health/deep");
    assert!(!url.contains("http://http://"), "scheme must appear once");
    assert!(reqwest::Url::parse(&url).is_ok(), "URL must parse");
}

/// 回归：REST 基址不得沿用 gRPC 端口。
///
/// TUI 的 REST 调用此前直接复用 `bridge_address`（gRPC，默认 50051），
/// 而 REST 监听在 `http_address`（默认 8080）。修好 scheme 之后仍会打错端口，
/// 所有 REST 功能依旧静默失败。
#[test]
fn rest_base_uses_rest_address_not_grpc_address() {
    let from_grpc = crate::tui::rest_base_from("http://[::1]:50051");
    let from_rest = crate::tui::rest_base_from("http://[::1]:8080");

    assert_ne!(
        from_grpc, from_rest,
        "gRPC and REST addresses must yield different bases"
    );
    assert!(from_rest.contains(":8080"));
    assert!(!from_rest.contains("50051"));
    assert_eq!(
        format!("{from_rest}/health/deep"),
        "http://[::1]:8080/health/deep"
    );
}

#[test]
fn rest_base_accepts_bare_host_port() {
    assert_eq!(
        crate::tui::rest_base_from("127.0.0.1:9999"),
        "http://127.0.0.1:9999"
    );
}

#[test]
fn rest_base_strips_trailing_slash() {
    assert_eq!(
        crate::tui::rest_base_from("http://localhost:8080/"),
        "http://localhost:8080"
    );
}

// ── 自编程统计（仪表盘数据源） ────────────────────────
