use super::*;

// ---------------------------------------------------------------------------
// B3：LLM 批判超时治理（评审建议 #8）
// ---------------------------------------------------------------------------

pub(crate) struct SlowLlmClient {
    delay: std::time::Duration,
}

#[async_trait::async_trait]
impl noema_llm_traits::LlmClient for SlowLlmClient {
    async fn chat(
        &self,
        _system: &str,
        _user: &str,
        _json_mode: bool,
    ) -> Result<String, noema_types::TypesError> {
        tokio::time::sleep(self.delay).await;
        Ok("{}".into())
    }

    async fn generate(&self, _prompt: &str) -> Result<String, noema_types::TypesError> {
        tokio::time::sleep(self.delay).await;
        Ok(r#"{"critical_findings": [], "risk_score": 0.2,
               "suggested_refinement": "slow", "should_proceed": true}"#
            .into())
    }

    fn get_params_for(&self, _agent_id: &str) -> (String, String, String) {
        ("m".into(), "http://localhost".into(), "k".into())
    }

    fn breaker(&self) -> noema_circuit_breaker::CircuitBreaker {
        noema_circuit_breaker::CircuitBreaker::default()
    }
}

pub(crate) fn critique_fixture() -> (noema_intel::ReflectionReport, noema_intel::SimulationResult) {
    let report = noema_intel::ReflectionReport {
        original_sop_id: "sop_test".into(),
        deviation_score: 0.1,
        suggested_improvements: vec!["improve".into()],
        improvement_signals: vec![],
        evolved_sop_structure: None,
        records: Vec::new(),
    };
    let prediction = noema_intel::SimulationResult {
        path_id: "p1".into(),
        success_probability: 0.9,
        estimated_cost: 10,
        predicted_stability: 1.0,
        predicted_outcome: "ok".into(),
        predicted_effort: 1,
    };
    (report, prediction)
}

pub(crate) struct CritiqueStubSimulator;
#[async_trait::async_trait]
impl noema_intel::Simulator for CritiqueStubSimulator {
    async fn simulate(
        &self,
        _g: Arc<SOPGraph>,
        _ctx: &ExecutionContext,
        _id: &str,
        _sop_id: &str,
        _goal: Option<&str>,
    ) -> Result<noema_intel::SimulationResult, noema_types::IntelError> {
        Ok(critique_fixture().1)
    }
}

pub(crate) async fn critique_manager(
    llm: Arc<dyn noema_llm_traits::LlmClient>,
) -> IntelligenceManager {
    // 其余三个组件用空 trait 对象占位，仅满足类型约束。
    struct NopLogical;
    #[async_trait::async_trait]
    impl noema_intel::simulation::LogicalSimulator for NopLogical {
        async fn simulate_logic(
            &self,
            _graph: Arc<SOPGraph>,
            _context: &ExecutionContext,
            _sop_id: &str,
            _goal_text: Option<&str>,
        ) -> Result<noema_intel::simulation::LogicalSimulationResult, noema_types::IntelError>
        {
            unimplemented!("not used in critique tests")
        }
    }
    struct NopReflector;
    #[async_trait::async_trait]
    impl noema_intel::reflect::Reflector for NopReflector {
        async fn reflect(
            &self,
            _t: &str,
            _p: &noema_intel::SimulationResult,
            _e: Option<&[noema_types::experience::ExperienceTuple]>,
        ) -> Result<noema_intel::ReflectionReport, noema_types::IntelError> {
            Ok(critique_fixture().0)
        }
    }
    struct NopEvolver;
    #[async_trait::async_trait]
    impl noema_intel::reflect::SOPEvolver for NopEvolver {
        async fn evolve(
            &self,
            g: Arc<SOPGraph>,
            _r: &noema_intel::ReflectionReport,
            _p: &noema_intel::SimulationResult,
            _i: Option<&str>,
        ) -> Result<Arc<SOPGraph>, noema_types::IntelError> {
            Ok(g)
        }
    }
    let intel = Arc::new(noema_intel::NoemaIntel::new(
        Arc::new(CritiqueStubSimulator),
        Arc::new(NopLogical),
        Arc::new(NopReflector),
        Arc::new(NopEvolver),
    ));
    let synthesizer: Arc<dyn noema_intel::FlowSynthesizer> = Arc::new(
        noema_intel::GoalDrivenSynthesizer::new(Arc::new(MockToolExecutor)),
    );
    IntelligenceManager::new(
        intel,
        synthesizer,
        llm,
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
    )
}

#[tokio::test]
pub(crate) async fn test_critique_timeout_degrades_permissively() {
    // LLM（延迟 5s）慢于配置的超时（1s）：调用应在约 1s 处被切断并降级，
    // 而不是等满 LLM 的 5s。
    let mgr = critique_manager(Arc::new(SlowLlmClient {
        delay: std::time::Duration::from_secs(5),
    }))
    .await;
    let (report, prediction) = critique_fixture();
    let start = std::time::Instant::now();
    let result = mgr.critique_reflection(&report, &prediction, 1).await.unwrap();
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(4),
        "took {elapsed:?}"
    );
    assert!(result.should_proceed);
    assert_eq!(result.risk_score, 0.0);
    assert!(result.suggested_refinement.contains("timed out"));
}

#[tokio::test]
pub(crate) async fn test_critique_within_budget_returns_llm_result() {
    // LLM 在预算内返回：结果应原样透传而非降级。
    let mgr = critique_manager(Arc::new(SlowLlmClient {
        delay: std::time::Duration::from_millis(50),
    }))
    .await;
    let (report, prediction) = critique_fixture();
    let result = mgr.critique_reflection(&report, &prediction, 5).await.unwrap();
    assert_eq!(result.risk_score, 0.2);
    assert_eq!(result.suggested_refinement, "slow");
}

#[tokio::test]
pub(crate) async fn test_critique_zero_timeout_disables_stage() {
    // 零超时：跳过 LLM 调用，立即返回禁用语义的宽松默认。
    let called = Arc::new(std::sync::atomic::AtomicBool::new(false));
    struct ProbeLlm(Arc<std::sync::atomic::AtomicBool>);
    #[async_trait::async_trait]
    impl noema_llm_traits::LlmClient for ProbeLlm {
        async fn chat(&self, _: &str, _: &str, _: bool) -> Result<String, noema_types::TypesError> {
            Ok("{}".into())
        }
        async fn generate(&self, _: &str) -> Result<String, noema_types::TypesError> {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok("{}".into())
        }
        fn get_params_for(&self, _: &str) -> (String, String, String) {
            ("m".into(), "e".into(), "k".into())
        }
        fn breaker(&self) -> noema_circuit_breaker::CircuitBreaker {
            noema_circuit_breaker::CircuitBreaker::default()
        }
    }
    let probe = Arc::new(ProbeLlm(called.clone()));
    let mgr = critique_manager(probe as Arc<dyn noema_llm_traits::LlmClient>).await;
    let (report, prediction) = critique_fixture();
    let start = std::time::Instant::now();
    let result = mgr.critique_reflection(&report, &prediction, 0).await.unwrap();
    assert!(start.elapsed() < std::time::Duration::from_millis(50));
    assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
    assert!(result.suggested_refinement.contains("disabled"));
}

// ===================================================================
// TokenBudget 配置与跟踪器单元测试
// ===================================================================

#[test]
pub(crate) fn test_token_budget_default_is_unbounded() {
    use noema_config::sub::TokenBudgetConfig;
    let cfg = TokenBudgetConfig::default();
    assert!(cfg.cap.is_none(), "默认应无 cap");
    assert!((0.0..=1.0).contains(&cfg.reserve_ratio));
    let tracker = if let Some(cap) = cfg.cap {
        noema_intel::token_budget::TokenBudgetTracker::new(cap, cfg.reserve_ratio)
    } else {
        noema_intel::token_budget::TokenBudgetTracker::unbounded()
    };
    assert!(!tracker.should_skip_llm());
    tracker.record(1_000_000);
    assert!(!tracker.should_skip_llm());
}

#[test]
pub(crate) fn test_token_budget_capped_skips_llm() {
    // cap=100, reserve=0.5: 剩余 < 50 时 skip
    let tracker = noema_intel::token_budget::TokenBudgetTracker::new(100, 0.5);
    assert!(!tracker.should_skip_llm());
    tracker.record(40); // 剩 60, > 50
    assert!(!tracker.should_skip_llm());
    tracker.record(10); // 剩 50, < 50 false
    assert!(!tracker.should_skip_llm());
    tracker.record(1); // 剩 49, < 50
    assert!(tracker.should_skip_llm());
}

#[test]
pub(crate) fn test_token_budget_reserve_ratio() {
    let tracker = noema_intel::token_budget::TokenBudgetTracker::new(100, 0.5);
    tracker.record(40);
    assert!(!tracker.should_skip_llm());
    tracker.record(10);
    assert!(!tracker.should_skip_llm());
    tracker.record(1);
    assert!(tracker.should_skip_llm());
}

#[test]
pub(crate) fn test_token_budget_config_serde_roundtrip() {
    use noema_config::sub::TokenBudgetConfig;
    let cfg = TokenBudgetConfig {
        cap: Some(50000),
        reserve_ratio: 0.2,
    };
    let json = serde_json::to_string(&cfg).expect("serialize");
    let back: TokenBudgetConfig = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back.cap, Some(50000));
    assert!((back.reserve_ratio - 0.2).abs() < 1e-9);
}

/// 回归：生产路径曾从不调用 `TokenBudgetTracker::record()`，`usage` 恒为 0，
/// 于是有限的 cap 永远触发不了 `should_skip_llm()`——整个预算配置是死配置。
/// 认知循环现在在每个 LLM 阶段后记账，这里锁定「记账 → 触发跳过」的闭环。
#[tokio::test]
pub(crate) async fn test_token_budget_usage_is_recorded_by_llm_stages() {
    use noema_config::sub::TokenBudgetConfig;

    let manager = setup_manager(vec![0.9]).await;
    manager.apply_cognitive_loop_config(CognitiveLoopConfig {
        max_iterations: 1,
        convergence_threshold: 0.01,
        llm_stage_timeout_secs: 30,
        adaptive_depth: noema_config::AdaptiveDepthConfig::default(),
        anomaly_detector: noema_config::AnomalyDetectorConfig::default(),
        token_budget: TokenBudgetConfig {
            cap: Some(10_000),
            reserve_ratio: 0.5,
        },
    });

    assert_eq!(manager.token_budget.read().usage(), 0);
    assert!(!manager.token_budget.read().should_skip_llm());

    // payload 可见时按字节估算（4000 字节 ≈ 1000 token）
    manager.record_llm_stage_usage("test_sop", "reflect", Some(4_000));
    assert_eq!(manager.token_budget.read().usage(), 1_000);

    // payload 不可见时退回固定估算，并最终越过 cap*(1-reserve) 阈值
    for _ in 0..5 {
        manager.record_llm_stage_usage("test_sop", "predict", None);
    }
    assert!(
        manager.token_budget.read().should_skip_llm(),
        "usage {} must eventually cross the reserve threshold",
        manager.token_budget.read().usage()
    );
}
