use super::*;
use noema_sop_model::skill::{SkillBundle, SkillMetadata};
use noema_tool_spec::ToolSpec;
use std::time::{SystemTime, UNIX_EPOCH};

fn make_test_spec(tool_id: &str) -> ToolSpec {
    ToolSpec {
        tool_id: tool_id.to_string(),
        required_capability: "Test capability".into(),
        expected_input: serde_json::json!({}),
        expected_output: serde_json::json!({}),
        success_criteria: "works".into(),
        test_command: None,
        workdir: None,
    }
}

fn probe_passed() -> ProbeOutcome {
    ProbeOutcome::Passed {
        output_len: 32,
        fuel_consumed: 1_500,
    }
}

fn probe_failed() -> ProbeOutcome {
    ProbeOutcome::Failed {
        reason: "sandbox call failed: trap".into(),
    }
}

fn probe_unavailable() -> ProbeOutcome {
    ProbeOutcome::Unavailable {
        reason: "executor reports no measurement".into(),
    }
}

fn clean_regression(tool_id: &str) -> RegressionTestResult {
    RegressionTestResult {
        tool_id: tool_id.into(),
        harness_available: true,
        unit_tests_passed: true,
        total_tests: 1,
        passed: 1,
        failed: 0,
        duration_ms: 10,
        failures: vec![],
    }
}

fn no_harness_regression(tool_id: &str) -> RegressionTestResult {
    RegressionTestResult {
        tool_id: tool_id.into(),
        harness_available: false,
        unit_tests_passed: false,
        total_tests: 0,
        passed: 0,
        failed: 0,
        duration_ms: 0,
        failures: vec!["No test_command declared".into()],
    }
}

#[test]
fn probe_outcome_classification() {
    assert!(probe_passed().is_passed());
    assert!(!probe_failed().is_passed());
    assert!(
        !probe_unavailable().is_passed(),
        "an unrun probe must never count as a pass"
    );
    assert!(probe_unavailable().describe().contains("unavailable"));
}

#[test]
fn regression_result_success_rate() {
    let r = RegressionTestResult {
        tool_id: "t".into(),
        harness_available: true,
        unit_tests_passed: false,
        total_tests: 10,
        passed: 7,
        failed: 3,
        duration_ms: 500,
        failures: vec!["test_1 failed".into(), "test_2 failed".into()],
    };
    assert!((r.success_rate() - 0.7).abs() < 0.001);
}

#[test]
fn regression_result_empty() {
    let r = no_harness_regression("empty");
    assert_eq!(
        r.success_rate(),
        1.0,
        "no evidence of failure, not proof of success"
    );
    assert!(!r.harness_available);
    assert_eq!(r.total_tests, 0);
}

#[test]
fn regression_result_all_fail() {
    let r = RegressionTestResult {
        tool_id: "fail_all".into(),
        harness_available: true,
        unit_tests_passed: false,
        total_tests: 3,
        passed: 0,
        failed: 3,
        duration_ms: 50,
        failures: vec!["all failed".into()],
    };
    assert_eq!(r.success_rate(), 0.0);
}

#[tokio::test]
async fn weights_sum_to_one_and_probe_dominates() {
    let spec = make_test_spec("sum_check");
    let manager = manager_with_noop_executors().await;

    let report =
        manager.evaluate_quality(&spec, &clean_regression("sum_check"), &probe_passed()).await;
    let weight_sum: f64 = report.axes.iter().map(|a| a.weight).sum();
    assert!(
        (weight_sum - 1.0).abs() < 1e-9,
        "weights must sum to 1.0, got {weight_sum}"
    );

    let probe_axis = report.axes.iter().find(|a| a.name == "behavioral_probe").expect("axis");
    assert!(
        probe_axis.weight >= 0.3,
        "the only direct evidence must carry the most weight"
    );

    // 满分：探针通过 + 测试全绿 + 规范齐备
    assert!(report.overall_score > 0.9, "{}", report.overall_score);
    assert!(report.integration_tests_passed);
}

#[tokio::test]
async fn failed_probe_fails_the_registration_bar() {
    let manager = manager_with_noop_executors().await;
    let spec = make_test_spec("probe_fail");
    let report =
        manager.evaluate_quality(&spec, &clean_regression("probe_fail"), &probe_failed()).await;

    assert_eq!(report.axis_score("behavioral_probe"), 0.0);
    assert!(
        !report.meets_registration_bar(),
        "a tool whose probe failed must not be registered (score {:.3})",
        report.overall_score
    );
    assert!(!report.integration_tests_passed);
    assert!(report.recommendations.iter().any(|r| r.contains("behavioral failure")));
    assert!(
        report.rejection_reason().is_some_and(|r| r.contains("behavioral probe failed")),
        "the rejection reason must name the hard failure"
    );
}

#[tokio::test]
async fn unavailable_probe_is_neutral_not_full_marks() {
    let manager = manager_with_noop_executors().await;
    let spec = make_test_spec("probe_na");
    let report =
        manager.evaluate_quality(&spec, &clean_regression("probe_na"), &probe_unavailable()).await;

    assert_eq!(report.axis_score("behavioral_probe"), 0.5);
    assert!(
        !report.integration_tests_passed,
        "unverified is not verified"
    );
    assert!(report.recommendations.iter().any(|r| r.contains("measuring tool executor")));
}

#[tokio::test]
async fn missing_harness_does_not_score_full_test_coverage() {
    let manager = manager_with_noop_executors().await;
    let spec = make_test_spec("no_harness");
    let with_harness =
        manager.evaluate_quality(&spec, &clean_regression("no_harness"), &probe_passed()).await;
    let without_harness = manager
        .evaluate_quality(&spec, &no_harness_regression("no_harness"), &probe_passed())
        .await;

    assert_eq!(with_harness.axis_score("test_coverage"), 1.0);
    assert_eq!(without_harness.axis_score("test_coverage"), 0.5);
    assert!(
        without_harness.overall_score < with_harness.overall_score,
        "no tests must score strictly lower than green tests"
    );
    assert!(without_harness.recommendations.iter().any(|r| r.contains("test_command")));
}

#[tokio::test]
async fn failing_declared_tests_block_registration_even_with_a_green_probe() {
    let manager = manager_with_noop_executors().await;
    let spec = make_test_spec("tests_fail");
    let failing = RegressionTestResult {
        tool_id: "tests_fail".into(),
        harness_available: true,
        unit_tests_passed: false,
        total_tests: 1,
        passed: 0,
        failed: 1,
        duration_ms: 5,
        failures: vec!["boom".into()],
    };
    let report = manager.evaluate_quality(&spec, &failing, &probe_passed()).await;

    // 加权分可以很高（探针通过了），但声明的测试失败是硬失败。
    assert!(
        !report.meets_registration_bar(),
        "a declared-but-failing test suite must block registration (score {:.3})",
        report.overall_score
    );
    assert!(report.rejection_reason().is_some_and(|r| r.contains("hard failure")));
}

#[test]
fn spec_completeness_tiers_are_ordered() {
    let full = make_test_spec("full"); // capability + criteria + 对象契约
    assert_eq!(spec_completeness_score(&full), 0.9);

    let no_criteria = ToolSpec {
        success_criteria: String::new(),
        ..make_test_spec("no_criteria")
    };
    assert_eq!(spec_completeness_score(&no_criteria), 0.2);

    let no_capability = ToolSpec {
        required_capability: String::new(),
        ..make_test_spec("no_capability")
    };
    assert_eq!(spec_completeness_score(&no_capability), 0.0);

    let non_object_contract = ToolSpec {
        expected_input: serde_json::json!("just a string"),
        ..make_test_spec("non_object")
    };
    assert_eq!(spec_completeness_score(&non_object_contract), 0.5);

    // 空白字符串等同于缺失（避免用空格骗过门禁）
    let whitespace = ToolSpec {
        success_criteria: "   ".into(),
        ..make_test_spec("whitespace")
    };
    assert_eq!(spec_completeness_score(&whitespace), 0.2);
}

fn report_with(overall: f64, spec: f64) -> QualityReport {
    QualityReport {
        tool_id: "t".into(),
        overall_score: overall,
        axes: vec![
            QualityAxis {
                name: "behavioral_probe".into(),
                score: 1.0,
                weight: 0.35,
            },
            QualityAxis {
                name: "spec_completeness".into(),
                score: spec,
                weight: 0.25,
            },
        ],
        unit_tests_passed: true,
        integration_tests_passed: true,
        blockers: vec![],
        recommendations: vec![],
    }
}

#[test]
fn registration_bar_requires_both_overall_and_spec() {
    assert!(report_with(0.8, 0.9).meets_registration_bar());
    // 总分够但规范不足 → 拒绝（这是本次加固的核心）
    assert!(!report_with(0.9, 0.2).meets_registration_bar());
    // 规范够但总分不足 → 拒绝
    assert!(!report_with(0.5, 0.9).meets_registration_bar());
    // 边界：恰好等于阈值视为达标
    assert!(report_with(REGISTRATION_MIN_OVERALL, REGISTRATION_MIN_SPEC).meets_registration_bar());
}

#[test]
fn rejection_reason_names_the_failing_dimension() {
    assert_eq!(report_with(0.9, 0.9).rejection_reason(), None);
    let low_overall = report_with(0.4, 0.9).rejection_reason().unwrap_or_default();
    assert!(low_overall.contains("overall score"), "{low_overall}");
    let low_spec = report_with(0.9, 0.2).rejection_reason().unwrap_or_default();
    assert!(low_spec.contains("spec completeness"), "{low_spec}");
}

#[test]
fn axis_score_missing_axis_is_zero() {
    let report = report_with(0.8, 0.9);
    assert_eq!(report.axis_score("nonexistent"), 0.0);
    assert_eq!(report.spec_completeness(), 0.9);
}

#[test]
fn test_quality_axes_low_spec() {
    // 规范完整度低应拉低总分
    let spec_no_criteria = ToolSpec {
        tool_id: "minimal".into(),
        required_capability: "".into(),
        expected_input: serde_json::json!({}),
        expected_output: serde_json::json!({}),
        success_criteria: "".into(),
        test_command: None,
        workdir: None,
    };

    assert_eq!(
        spec_completeness_score(&spec_no_criteria),
        0.0,
        "Empty spec must score 0.0"
    );
}

#[tokio::test]
async fn test_skill_bundle_creation() {
    // 测试能够创建带正确元数据的有效 SkillBundle
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

    let metadata = SkillMetadata {
        id: "skill:test_tool:1".into(),
        name: "test_tool".into(),
        version: "0.1.0".into(),
        author: "noema-self-programming".into(),
        description: "automatic self-heal".into(),
        tags: vec!["auto-generated".into()],
        created_at: now,
    };

    let main_sop = noema_sop_model::SOPGraphConfig {
        nodes: vec![noema_sop_model::SOPNodeConfig {
            name: "test_tool".into(),
            kind: noema_sop_model::NodeKind::Wasm {
                tool_id: "test_tool".into(),
                fuel_limit: 1000,
                args: Vec::new(),
            },
        }],
        edges: vec![],
    };

    let bundle = SkillBundle::new(metadata, main_sop);
    assert_eq!(bundle.metadata.id, "skill:test_tool:1");
    assert_eq!(bundle.main_sop.nodes.len(), 1);
    assert!(bundle.sub_sops.is_empty());
}

#[tokio::test]
async fn test_skill_bundle_with_sub_sops() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

    let mut bundle = SkillBundle::new(
        SkillMetadata {
            id: "skill:composite:1".into(),
            name: "composite".into(),
            version: "0.1.0".into(),
            author: "test".into(),
            description: "composite skill".into(),
            tags: vec![],
            created_at: now,
        },
        noema_sop_model::SOPGraphConfig {
            nodes: vec![],
            edges: vec![],
        },
    );

    bundle.add_sub_sop(
        "sub1".into(),
        noema_sop_model::SOPGraphConfig {
            nodes: vec![],
            edges: vec![],
        },
    );
    bundle.add_required_tool("tool_a".into());
    bundle.add_required_tool("tool_a".into()); // duplicate, should not add

    assert_eq!(bundle.sub_sops.len(), 1);
    assert_eq!(bundle.required_tools.len(), 1);
}

// ── 探针语义 ────────────────────────────────────────────────

/// 不报告测量的执行器 → `Unavailable`，绝不能算通过。
struct PlainExecutor;

#[async_trait::async_trait]
impl noema_sop_model::ToolExecutor for PlainExecutor {
    async fn execute(
        &self,
        _tool_id: &str,
        _args: Vec<u8>,
        _fuel: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        Ok(b"looks fine".to_vec())
    }
}

/// 报告测量但返回错误载荷的执行器 → `Failed`。
struct ErrorPayloadExecutor;

#[async_trait::async_trait]
impl noema_sop_model::ToolExecutor for ErrorPayloadExecutor {
    async fn execute(
        &self,
        _tool_id: &str,
        _args: Vec<u8>,
        _fuel: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        Ok(b"{\"error\":\"bad input\"}".to_vec())
    }

    async fn execute_measured(
        &self,
        tool_id: &str,
        args: Vec<u8>,
        fuel: u64,
    ) -> Result<(Vec<u8>, Option<noema_sop_model::ExecutionMeasurement>), noema_types::TypesError>
    {
        let data = self.execute(tool_id, args, fuel).await?;
        Ok((
            data,
            Some(noema_sop_model::ExecutionMeasurement {
                fuel_consumed: 1_000,
                duration_ms: 1,
                peak_memory_bytes: None,
            }),
        ))
    }
}

async fn manager_with_executor(
    executor: Arc<dyn noema_sop_model::ToolExecutor>,
) -> SelfProgrammingManager {
    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("state store"),
    );
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.expect("pool");
    let sop_store = Arc::new(noema_mem::SopSqlStore::new(pool).await.expect("sop store"));

    struct NoopTest;
    #[async_trait::async_trait]
    impl noema_sop_model::TestExecutor for NoopTest {
        async fn run_test(
            &self,
            _command: &str,
            _workdir: Option<&str>,
        ) -> Result<noema_sop_model::TestResult, noema_types::TypesError> {
            Ok(noema_sop_model::TestResult {
                success: true,
                stdout: String::new(),
                stderr: String::new(),
                exit_code: 0,
                duration_ms: 0,
                error_summary: None,
            })
        }
    }

    let exec_manager = Arc::new(crate::ExecutionManager::new(
        state_store,
        sop_store,
        executor,
        Arc::new(NoopTest),
        Arc::new(crate::intervention_manager::InterventionManager::new()),
        Arc::new(crate::internalization_manager::InternalizationManager::new(
            Arc::new(noema_tools_llm_contract::DummyLlmClient),
            Arc::new(noema_knowledge::AssetManager::new(
                ".omo/test_self_programming_unit".into(),
            )),
        )),
        None,
    ));

    SelfProgrammingManager::new(
        Arc::new(noema_tools_llm_contract::DummyLlmClient),
        exec_manager,
        Arc::new(noema_knowledge::AssetManager::new(
            ".omo/test_self_programming_unit".into(),
        )),
        None,
    )
}

async fn manager_with_noop_executors() -> SelfProgrammingManager {
    manager_with_executor(Arc::new(PlainExecutor)).await
}

#[tokio::test]
async fn probe_without_measurement_is_unavailable() {
    let manager = manager_with_noop_executors().await;
    let outcome = manager.probe_tool(&make_test_spec("plain")).await;
    assert!(
        matches!(outcome, ProbeOutcome::Unavailable { .. }),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn probe_detects_error_payload() {
    let manager = manager_with_executor(Arc::new(ErrorPayloadExecutor)).await;
    let outcome = manager.probe_tool(&make_test_spec("err")).await;
    match outcome {
        ProbeOutcome::Failed { reason } => assert!(reason.contains("bad input"), "{reason}"),
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[tokio::test]
async fn tools_dir_can_be_redirected() {
    let dir = tempfile::tempdir().expect("temp dir");
    let manager = manager_with_noop_executors().await;
    manager.set_tools_dir(dir.path());
    assert_eq!(manager.tools_dir(), dir.path());
}
