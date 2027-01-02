use super::*;

// ---------------------------------------------------------------------------
// 参数顺序回归：goal_text 与 project_id 不得错位（评审 P0-0）
// ---------------------------------------------------------------------------

/// 记录最近一次查询的经验库，用于断言目标文本正确传入。
pub(crate) struct RecordingExperienceBank {
    last_query: parking_lot::Mutex<Option<String>>,
    last_record: parking_lot::Mutex<Option<noema_types::experience::ExperienceTuple>>,
}

impl RecordingExperienceBank {
    fn new() -> Self {
        Self {
            last_query: parking_lot::Mutex::new(None),
            last_record: parking_lot::Mutex::new(None),
        }
    }
}

#[async_trait::async_trait]
impl noema_types::experience::ExperienceBank for RecordingExperienceBank {
    async fn record(
        &self,
        exp: noema_types::experience::ExperienceTuple,
    ) -> Result<(), noema_types::TypesError> {
        *self.last_record.lock() = Some(exp);
        Ok(())
    }

    async fn query_similar(
        &self,
        query: noema_types::experience::ExperienceQuery,
    ) -> Result<Vec<noema_types::experience::ExperienceTuple>, noema_types::TypesError> {
        *self.last_query.lock() = Some(query.query_text);
        Ok(vec![])
    }

    async fn export_version_vector(
        &self,
    ) -> Result<noema_types::experience::ExperienceDigest, noema_types::TypesError> {
        Err(noema_types::TypesError::ExperienceError(
            "recording experience bank: export_version_vector not supported".into(),
        ))
    }
}

#[tokio::test]
pub(crate) async fn test_cognitive_loop_receives_goal_text_not_project_id() {
    let recorder = Arc::new(RecordingExperienceBank::new());

    // 构建注入 RecordingExperienceBank 的内核，走真实 kernel 公共入口。
    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("in-memory MfsStore"),
    );
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.expect("sqlite pool");
    let tool_executor: Arc<dyn ToolExecutor> = Arc::new(MockToolExecutor);

    let intel = Arc::new(noema_intel::NoemaIntel::new(
        Arc::new(noema_intel::MonteCarloSimulator::new(1)),
        Arc::new(MockLogicalSimulator),
        Arc::new(noema_intel::StandardReflector),
        Arc::new(noema_intel::StandardEvolver::new()),
    ));

    let synthesizer: Arc<dyn noema_intel::FlowSynthesizer> = Arc::new(
        noema_intel::GoalDrivenSynthesizer::new(tool_executor.clone()),
    );

    let llm: Arc<dyn noema_llm_traits::LlmClient> =
        Arc::new(noema_tools_llm_contract::DummyLlmClient);

    let kernel = NoemaKernel::new(
        state_store,
        Arc::new(noema_mem::SopSqlStore::new(pool.clone()).await.expect("sop store")),
        Arc::new(noema_mem::VectorMemoryStore::new(pool.clone()).await.expect("vector store")),
        recorder.clone(),
        tool_executor,
        Arc::new(noema_tools_executor::executor::test_cmds::TestExecutor::new()),
        intel,
        llm.clone(),
        llm,
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
        synthesizer,
        Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
            ".omo/test_meta",
        ))),
        Arc::new(MockConsensus),
        Arc::new({
            let store = noema_mem::RoadmapSqlStore::new(pool.clone()).await.expect("roadmap store");
            store.init_schema().await.expect("init roadmap schema");
            store
        }),
        Arc::new(noema_tools_llm_contract::DummyEmbeddingClient),
    );

    // 通过真实存储路径预置项目/里程碑/阶段/目标，goal_text 应来自 roadmap。
    let unique_goal = "goal-marker-9f31c2";
    let project_id = "proj-8a7d21";
    let sop_id = "goal-param-regression";
    kernel
        .roadmap_manager
        .create_project(project_id, "param-regression", "test project")
        .await
        .expect("create project");
    kernel
        .roadmap_manager
        .add_milestone(
            project_id,
            noema_roadmap_types::Milestone {
                id: "ms-1".into(),
                name: "ms".into(),
                phases: vec![],
                status: noema_roadmap_types::MilestoneStatus::Pending,
            },
        )
        .await
        .expect("add milestone");
    kernel
        .roadmap_manager
        .add_phase(
            project_id,
            "ms-1",
            noema_roadmap_types::Phase {
                id: "ph-1".into(),
                name: "ph".into(),
                goals: vec![],
                depends_on: vec![],
            },
        )
        .await
        .expect("add phase");
    kernel
        .roadmap_manager
        .add_goal(
            project_id,
            "ms-1",
            "ph-1",
            noema_roadmap_types::GoalRef {
                goal_id: sop_id.to_string(),
                description: unique_goal.to_string(),
                status: noema_roadmap_types::MilestoneStatus::Pending,
                priority: None,
            },
        )
        .await
        .expect("add goal");

    let config_sop = SOPGraphConfig {
        nodes: vec![SOPNodeConfig {
            name: "n0".into(),
            kind: NodeKind::Wasm {
                tool_id: "t".into(),
                fuel_limit: 100,
                args: Vec::new(),
            },
        }],
        edges: vec![],
    };
    let sop_graph = make_sop_graph(&config_sop);

    // execute_with_cognition 内部从 roadmap 取 goal_description 后调用
    // run_cognitive_loop。若参数错位，经验查询文本将是项目标识。
    let _ = kernel
        .execute_with_cognition(sop_graph, sop_id, Some(project_id), None, None, None)
        .await
        .expect("loop runs");

    let observed = recorder.last_query.lock().clone();
    assert_eq!(
        observed.as_deref(),
        Some(unique_goal),
        "经验检索必须收到目标文本，而不是项目标识"
    );
}

#[tokio::test]
pub(crate) async fn test_execute_goal_propagates_request_goal_into_cognitive_loop() {
    let recorder = Arc::new(RecordingExperienceBank::new());
    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("in-memory MfsStore"),
    );
    let kernel = build_recording_kernel(state_store, recorder.clone()).await;

    // roadmap 中没有该 (project_id, sop_id) 的 goal 记录：认知循环必须用
    // 实际请求的目标文本，而不是回退成 sop_id 作为经验上下文。
    let goal = "explicit request goal 7b41";
    kernel
        .execute_goal(goal, "sop-without-roadmap-entry", "proj-7b41", None, None)
        .await
        .expect("execute_goal ok");

    let recorded = recorder.last_record.lock().clone().expect("reflection experience recorded");
    assert_eq!(recorded.context_text, goal, "经验上下文必须是实际目标文本");
    assert_eq!(
        recorded.context_hash,
        format!("{:x}", md5::compute(goal)),
        "经验哈希必须与实际目标文本一致"
    );
    assert_eq!(
        recorder.last_query.lock().as_deref(),
        Some(goal),
        "后续阶段的经验查询必须使用实际目标文本"
    );
}

#[tokio::test]
pub(crate) async fn test_prepare_logical_simulation_reused_for_iteration_zero() {
    let recorder = Arc::new(RecordingExperienceBank::new());
    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("in-memory MfsStore"),
    );
    let simulator = Arc::new(CountingLogicalSimulator {
        calls: AtomicUsize::new(0),
    });
    let kernel =
        build_recording_kernel_with_logical_simulator(state_store, recorder, simulator.clone())
            .await
            .with_cognitive_loop_config(noema_config::CognitiveLoopConfig {
                max_iterations: 1,
                ..Default::default()
            });

    kernel
        .execute_goal(
            "reuse simulation goal",
            "sop-reuse-1",
            "proj-reuse",
            None,
            None,
        )
        .await
        .expect("execute_goal ok");

    assert_eq!(
        simulator.calls.load(Ordering::SeqCst),
        1,
        "prepare 已对同一张图/同一目标做过逻辑仿真，iteration 0 不应重复调用"
    );
}

// ---------------------------------------------------------------------------
// 仿真门禁回归：Critical 缺陷重试耗尽后必须阻断，不得静默执行（评审 P1-1）
// ---------------------------------------------------------------------------

/// 始终报告 Critical 缺陷的逻辑仿真替身。
#[derive(Default)]
pub(crate) struct CriticalFlawSimulator {
    calls: AtomicUsize,
}

#[derive(Default)]
pub(crate) struct CountingToolExecutor {
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl ToolExecutor for CountingToolExecutor {
    async fn execute(
        &self,
        _tool_id: &str,
        _args: Vec<u8>,
        _fuel_limit: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(b"mock".to_vec())
    }
}

pub(crate) fn assert_critical_gate_blocked(result: Result<(NodeOutput, String), CoreError>) {
    match result {
        Err(CoreError::Internal(message)) => assert_eq!(
            message,
            "Logical simulation still reports 1 critical flaw(s) after 3 refinement attempts; execution blocked: [n0] persistent critical flaw",
            "必须是严重仿真门禁错误，其他失败不能证明门禁生效"
        ),
        other => panic!("应由严重仿真门禁阻断，实际为 {other:?}"),
    }
}

#[async_trait::async_trait]
impl noema_intel::simulation::LogicalSimulator for CriticalFlawSimulator {
    async fn simulate_logic(
        &self,
        _graph: Arc<SOPGraph>,
        _context: &ExecutionContext,
        _sop_id: &str,
        _goal_text: Option<&str>,
    ) -> Result<noema_intel::simulation::LogicalSimulationResult, noema_types::IntelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(noema_intel::simulation::LogicalSimulationResult {
            is_valid: false,
            flaws: vec![noema_intel::simulation::LogicalFlaw {
                node_name: "n0".into(),
                description: "persistent critical flaw".into(),
                severity: noema_intel::simulation::FlawSeverity::Critical,
            }],
            predicted_path: vec![],
            confidence: 0.1,
        })
    }
}

/// 脚本化 LLM：generate 不含 UltraWork，意图分析回退到 Standard；chat 对审查请求返回 approved，
/// 其余（提案/修正）返回与测试图等价的合法配置 JSON。
pub(crate) struct ScriptedLlmClient;

#[async_trait::async_trait]
impl noema_llm_traits::LlmClient for ScriptedLlmClient {
    async fn generate(&self, _prompt: &str) -> Result<String, noema_types::TypesError> {
        Ok(r#"{"critical_findings": [], "risk_score": 0.1, "suggested_refinement": "none", "should_proceed": true}"#.into())
    }

    async fn chat(
        &self,
        _system: &str,
        user: &str,
        _stream: bool,
    ) -> Result<String, noema_types::TypesError> {
        if user.contains("review this proposal") {
            Ok(r#"{"approved": true, "feedback": "ok"}"#.into())
        } else {
            let cfg = SOPGraphConfig {
                nodes: vec![SOPNodeConfig {
                    name: "n0".into(),
                    kind: NodeKind::Wasm {
                        tool_id: "t".into(),
                        fuel_limit: 100,
                        args: Vec::new(),
                    },
                }],
                edges: vec![],
            };
            serde_json::to_string(&cfg)
                .map_err(|e| noema_types::TypesError::InternalError(e.to_string()))
        }
    }

    fn get_params_for(&self, _agent_id: &str) -> (String, String, String) {
        (
            "test_key".into(),
            "http://test:8080".into(),
            "test-model".into(),
        )
    }

    fn breaker(&self) -> noema_circuit_breaker::CircuitBreaker {
        noema_circuit_breaker::CircuitBreaker::default()
    }
}

/// 装配带持久 Critical 缺陷门禁替身的内核，并回传门禁替身与工具计数器的同一实例。
pub(crate) async fn build_critical_flaw_kernel() -> (
    NoemaKernel,
    Arc<CriticalFlawSimulator>,
    Arc<CountingToolExecutor>,
) {
    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("in-memory MfsStore"),
    );
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.expect("sqlite pool");
    let tool_executor = Arc::new(CountingToolExecutor::default());
    let simulator = Arc::new(CriticalFlawSimulator::default());

    let intel = Arc::new(noema_intel::NoemaIntel::new(
        Arc::new(noema_intel::MonteCarloSimulator::new(1)),
        simulator.clone(),
        Arc::new(noema_intel::StandardReflector),
        Arc::new(noema_intel::StandardEvolver::new()),
    ));

    let synthesizer: Arc<dyn noema_intel::FlowSynthesizer> = Arc::new(
        noema_intel::GoalDrivenSynthesizer::new(tool_executor.clone()),
    );

    let llm: Arc<dyn noema_llm_traits::LlmClient> = Arc::new(ScriptedLlmClient);

    let kernel = NoemaKernel::new(
        state_store,
        Arc::new(noema_mem::SopSqlStore::new(pool.clone()).await.expect("sop store")),
        Arc::new(noema_mem::VectorMemoryStore::new(pool.clone()).await.expect("vector store")),
        Arc::new(MockExperienceBank),
        tool_executor.clone(),
        Arc::new(noema_tools_executor::executor::test_cmds::TestExecutor::new()),
        intel,
        llm.clone(),
        llm,
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
        synthesizer,
        Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
            ".omo/test_meta",
        ))),
        Arc::new(MockConsensus),
        Arc::new({
            let store = noema_mem::RoadmapSqlStore::new(pool.clone()).await.expect("roadmap store");
            store.init_schema().await.expect("init roadmap schema");
            store
        }),
        Arc::new(noema_tools_llm_contract::DummyEmbeddingClient),
    );

    (kernel, simulator, tool_executor)
}

#[tokio::test]
pub(crate) async fn test_execute_goal_blocks_when_critical_flaws_persist() {
    let (kernel, simulator, tool_executor) = build_critical_flaw_kernel().await;

    // 仿真持续报告 Critical 缺陷。重试耗尽后应阻断执行而非放行。
    let result = kernel
        .execute_goal(
            "goal with persistent critical flaw",
            "sop-critical",
            "default",
            None,
            None,
        )
        .await;

    assert_critical_gate_blocked(result);
    assert_eq!(
        simulator.calls.load(Ordering::SeqCst),
        3,
        "必须耗尽三次仿真尝试"
    );
    assert_eq!(
        tool_executor.calls.load(Ordering::SeqCst),
        0,
        "门禁阻断前不得执行工具"
    );
}

#[tokio::test]
pub(crate) async fn test_execute_goal_streaming_blocks_when_critical_flaws_persist() {
    let (kernel, simulator, tool_executor) = build_critical_flaw_kernel().await;

    // 流式入口必须与非流式共享同一仿真门禁：持久 Critical 缺陷应阻断。
    let result = kernel
        .execute_goal_streaming(
            "goal via streaming",
            "sop-critical-stream",
            "default",
            None,
            None,
        )
        .await;

    assert_critical_gate_blocked(result);
    assert_eq!(
        simulator.calls.load(Ordering::SeqCst),
        3,
        "流式入口必须耗尽三次仿真尝试"
    );
    assert_eq!(
        tool_executor.calls.load(Ordering::SeqCst),
        0,
        "流式门禁阻断前不得执行工具"
    );
}

pub(crate) async fn build_recording_kernel(
    state_store: Arc<noema_mem::MfsStore>,
    recorder: Arc<dyn noema_types::experience::ExperienceBank>,
) -> NoemaKernel {
    build_recording_kernel_with_logical_simulator(
        state_store,
        recorder,
        Arc::new(MockLogicalSimulator),
    )
    .await
}

pub(crate) async fn build_recording_kernel_with_logical_simulator(
    state_store: Arc<noema_mem::MfsStore>,
    recorder: Arc<dyn noema_types::experience::ExperienceBank>,
    logical_simulator: Arc<dyn noema_intel::simulation::LogicalSimulator>,
) -> NoemaKernel {
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.expect("sqlite pool");
    let tool_executor: Arc<dyn ToolExecutor> = Arc::new(MockToolExecutor);

    let intel = Arc::new(noema_intel::NoemaIntel::new(
        Arc::new(noema_intel::MonteCarloSimulator::new(1)),
        logical_simulator,
        Arc::new(noema_intel::StandardReflector),
        Arc::new(noema_intel::StandardEvolver::new()),
    ));

    let synthesizer: Arc<dyn noema_intel::FlowSynthesizer> = Arc::new(
        noema_intel::GoalDrivenSynthesizer::new(tool_executor.clone()),
    );

    let llm: Arc<dyn noema_llm_traits::LlmClient> = Arc::new(ScriptedLlmClient);

    NoemaKernel::new(
        state_store,
        Arc::new(noema_mem::SopSqlStore::new(pool.clone()).await.expect("sop store")),
        Arc::new(noema_mem::VectorMemoryStore::new(pool.clone()).await.expect("vector store")),
        recorder,
        tool_executor,
        Arc::new(noema_tools_executor::executor::test_cmds::TestExecutor::new()),
        intel,
        llm.clone(),
        llm,
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
        synthesizer,
        Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
            ".omo/test_meta",
        ))),
        Arc::new(MockConsensus),
        Arc::new({
            let store = noema_mem::RoadmapSqlStore::new(pool.clone()).await.expect("roadmap store");
            store.init_schema().await.expect("init roadmap schema");
            store
        }),
        Arc::new(noema_tools_llm_contract::DummyEmbeddingClient),
    )
}

#[tokio::test]
pub(crate) async fn test_execute_and_record_persists_structured_metadata() {
    let recorder = Arc::new(RecordingExperienceBank::new());
    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("in-memory MfsStore"),
    );
    let kernel = build_recording_kernel(state_store, recorder.clone()).await;

    let project_id = "proj-rec-7c1d";
    kernel
        .roadmap_manager
        .create_project(project_id, "rec", "structured metadata test")
        .await
        .expect("create project");

    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let (output, _, _) = kernel
        .execute_and_record(
            "structured metadata goal",
            "sop-rec",
            project_id,
            "ms-x",
            "ph-x",
            "goal-x",
            None,
        )
        .await
        .expect("execute_and_record ok");

    let after = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // outcome.timestamp 必须是墙钟时间而非耗时（耗时对快速执行约为 0）。
    let outcomes = kernel.roadmap_manager.get_outcomes(project_id).await.expect("outcomes");
    let outcome = outcomes.iter().find(|o| o.goal_id == "goal-x").expect("outcome persisted");
    assert!(
        outcome.timestamp >= before && outcome.timestamp <= after,
        "outcome.timestamp 必须是墙钟时间 [{before}, {after}]，实际 {}",
        outcome.timestamp
    );

    // 经验元组必须携带项目范围。
    let recorded = recorder.last_record.lock().clone().expect("experience recorded");
    assert_eq!(
        recorded.project_id.as_deref(),
        Some(project_id),
        "经验必须记录项目范围"
    );

    // 当前 reflect_phase 传入 n0:"mock" 文本而非逐行 JSON 记录，
    // StandardReflector 使用无错误文本的兜底偏差 0.1，不是结构化记录的 0.0。
    assert_eq!(output.as_value(), &serde_json::json!("mock"));
    assert!(outcome.success);
    assert!(outcome.error.is_none());
    assert_eq!(outcome.project_id, project_id);
    assert_eq!(outcome.milestone_id, "ms-x");
    assert_eq!(outcome.phase_id, "ph-x");
    let dev = outcome.deviation_score.expect("成功执行必须记录偏差分数");
    assert_eq!(dev, 0.1, "必须持久化当前反思链路的真实偏差");
    assert_eq!(recorded.action_id, "sop-rec");
    assert_eq!(recorded.context_text, "structured metadata goal");
    assert_eq!(
        recorded.context_hash,
        format!("{:x}", md5::compute("structured metadata goal"))
    );
    assert!(recorded.outcome_success);
    assert_eq!(
        recorded.deviation_score, dev,
        "同次执行的经验与目标结果必须记录相同偏差"
    );
}

// 没有现成的日志捕获测试设施。此订阅器只记录当前异步调用的告警，
// 不安装全局订阅器，不新增依赖，也不依赖格式化后的终端文本。
#[derive(Clone, Default)]
pub(crate) struct WarningCapture {
    events: Arc<parking_lot::Mutex<Vec<HashMap<String, String>>>>,
}

#[derive(Default)]
pub(crate) struct WarningFields(HashMap<String, String>);

impl tracing::field::Visit for WarningFields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().to_string(), format!("{value:?}"));
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.insert(field.name().to_string(), value.to_string());
    }
}

impl tracing::Subscriber for WarningCapture {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        static NEXT_SPAN: AtomicUsize = AtomicUsize::new(1);
        tracing::span::Id::from_u64(
            u64::try_from(NEXT_SPAN.fetch_add(1, Ordering::Relaxed)).expect("span id"),
        )
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        if *event.metadata().level() != tracing::Level::WARN
            || !event.metadata().target().starts_with("noema_core::kernel::execution")
        {
            return;
        }
        let mut fields = WarningFields::default();
        event.record(&mut fields);
        self.events.lock().push(fields.0);
    }
}

pub(crate) struct FailingExperienceBank;

#[async_trait::async_trait]
impl noema_types::experience::ExperienceBank for FailingExperienceBank {
    async fn record(
        &self,
        _: noema_types::experience::ExperienceTuple,
    ) -> Result<(), noema_types::TypesError> {
        Err(noema_types::TypesError::StateStoreError(
            "experience-write-sentinel".into(),
        ))
    }

    async fn query_similar(
        &self,
        _: noema_types::experience::ExperienceQuery,
    ) -> Result<Vec<noema_types::experience::ExperienceTuple>, noema_types::TypesError> {
        Ok(vec![])
    }

    async fn export_version_vector(
        &self,
    ) -> Result<noema_types::experience::ExperienceDigest, noema_types::TypesError> {
        Err(noema_types::TypesError::ExperienceError(
            "failing experience bank: export_version_vector not supported".into(),
        ))
    }
}

pub(crate) async fn assert_recording_failure_warns(fail_outcome: bool) {
    use tracing::instrument::WithSubscriber;

    let state_store = if fail_outcome {
        // MfsStore 是具体类型，写入先入队，关闭 SQLite 并不能使 record_outcome
        // 同步失败。让独立运行时退出以取消后台写入器，使发送端确定性关闭。
        // SQLite 连接池归当前运行时所有，仍可正常读取项目执行上下文。
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.expect("state pool");
        Arc::new(
            tokio::task::spawn_blocking(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("writer runtime");
                runtime
                    .block_on(noema_mem::MfsStore::with_pool(
                        pool,
                        std::num::NonZeroUsize::new(64).expect("nonzero capacity"),
                        1,
                        10,
                    ))
                    .expect("state store")
            })
            .await
            .expect("writer runtime task"),
        )
    } else {
        Arc::new(
            noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
                .await
                .expect("state store"),
        )
    };

    if fail_outcome {
        let failure = noema_sop_model::StateStore::set_state_json(
            state_store.as_ref(),
            "warn-project",
            "closed-writer-probe",
            serde_json::json!(true),
        )
        .await
        .expect_err("后台接收端必须已关闭，不能用无关数据库错误代替写入失败");
        assert!(
            matches!(failure, noema_types::TypesError::StateStoreError(ref message)
            if message == "channel closed"),
            "实际故障为 {failure:?}"
        );
    }

    let recorder = Arc::new(RecordingExperienceBank::new());
    let bank: Arc<dyn noema_types::experience::ExperienceBank> = if fail_outcome {
        recorder.clone()
    } else {
        Arc::new(FailingExperienceBank)
    };
    let mut kernel = build_recording_kernel(state_store, bank).await;
    let simulator = Arc::new(CriticalFlawSimulator::default());
    kernel.logical_simulator = simulator.clone();
    kernel
        .roadmap_manager
        .create_project("warn-project", "warnings", "test")
        .await
        .expect("create project");

    let capture = WarningCapture::default();
    let result = kernel
        .execute_and_record(
            "warning capture goal",
            "warn-sop",
            "warn-project",
            "warn-ms",
            "warn-phase",
            "warn-goal",
            None,
        )
        .with_subscriber(capture.clone())
        .await;
    // 写入告警不得覆盖原始门禁错误，也不能把其他执行失败误认成门禁成功。
    assert_critical_gate_blocked(result.map(|(output, report, _)| (output, report)));
    assert_eq!(simulator.calls.load(Ordering::SeqCst), 3);

    let events = capture.events.lock().clone();
    assert_eq!(
        events.len(),
        1,
        "只应出现所注入失败分支的告警，实际 {events:?}"
    );
    let warning = &events[0];
    assert_eq!(
        warning.get("project_id").map(String::as_str),
        Some("warn-project")
    );
    let error = warning.get("error").expect("告警必须携带实际写入错误");
    if fail_outcome {
        assert_eq!(
            warning.get("message").map(String::as_str),
            Some("Failed to persist execution outcome; health evaluation will use stale data")
        );
        assert_eq!(
            warning.get("goal_id").map(String::as_str),
            Some("warn-goal")
        );
        assert!(
            error.contains("channel closed"),
            "告警必须包含闭合发送通道错误：{error}"
        );
        let experience =
            recorder.last_record.lock().clone().expect("结果写入失败后仍须尝试记录经验");
        assert_eq!(experience.action_id, "warn-sop");
        assert!(!experience.outcome_success);
    } else {
        assert_eq!(
            warning.get("message").map(String::as_str),
            Some("Failed to record experience")
        );
        assert!(
            error.contains("experience-write-sentinel"),
            "告警必须包含经验写入错误：{error}"
        );
        let outcomes = kernel.roadmap_manager.get_outcomes("warn-project").await.expect("outcomes");
        let outcome = outcomes
            .iter()
            .find(|outcome| outcome.goal_id == "warn-goal")
            .expect("经验写入失败不得影响已保存的结果");
        assert!(!outcome.success);
        assert_eq!(outcome.deviation_score, None);
    }
}

#[tokio::test]
pub(crate) async fn test_execute_and_record_warns_when_outcome_write_fails() {
    assert_recording_failure_warns(true).await;
}

#[tokio::test]
pub(crate) async fn test_execute_and_record_warns_when_experience_write_fails() {
    assert_recording_failure_warns(false).await;
}

#[tokio::test]
pub(crate) async fn test_concurrent_loops_have_independent_depth_history() {
    let manager = setup_manager(vec![0.5, 0.6, 0.7, 0.8]).await;
    manager.depth_controller.observe_iteration(0.37);
    let depth_before = manager.depth_controller.confidence_history();
    // 预置可从公共报告查询到的非空历史，防止 reset 后的空历史造成假阳性。
    let anomaly_before = {
        let detector = manager.anomaly_detector.lock();
        for _ in 0..4 {
            detector.observe("shared-history-sentinel", 100, 10, false);
        }
        detector.generate_report()
    };
    assert_eq!(anomaly_before.anomalies.len(), 1);
    assert_eq!(anomaly_before.anomalies[0].observed, 4.0);

    let config_sop = SOPGraphConfig {
        nodes: vec![SOPNodeConfig {
            name: "n0".into(),
            kind: NodeKind::Wasm {
                tool_id: "t".into(),
                fuel_limit: 100,
                args: Vec::new(),
            },
        }],
        edges: vec![],
    };
    let graph_a = make_sop_graph(&config_sop);
    let graph_b = make_sop_graph(&config_sop);

    // 两个循环并发执行。共享控制器下，B 启动时 reset() 会清掉
    // A 的置信度历史；隔离实现下互不影响。
    let (a, b) = tokio::join!(
        manager.run_cognitive_loop(
            graph_a,
            "sop-a",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        ),
        manager.run_cognitive_loop(
            graph_b,
            "sop-b",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        ),
    );
    assert!(
        a.is_ok(),
        "loop a failed: {:?}",
        a.as_ref().err().map(|e| e.to_string())
    );
    assert!(
        b.is_ok(),
        "loop b failed: {:?}",
        b.as_ref().err().map(|e| e.to_string())
    );

    assert_eq!(
        manager.depth_controller.confidence_history(),
        depth_before,
        "运行不得触碰或重置管理器共享的深度控制器历史"
    );
    // 公共报告不暴露完整燃料/耗时历史，但新增节点或清空历史会改变此错误率摘要。
    let anomaly_after = manager.anomaly_detector.lock().generate_report();
    assert_eq!(
        anomaly_after.overall_severity,
        anomaly_before.overall_severity
    );
    assert_eq!(
        anomaly_after.should_extra_reflect,
        anomaly_before.should_extra_reflect
    );
    assert_eq!(
        anomaly_after.anomalies.len(),
        anomaly_before.anomalies.len()
    );
    for (after, before) in anomaly_after.anomalies.iter().zip(&anomaly_before.anomalies) {
        assert_eq!(after.node_name, before.node_name);
        assert_eq!(after.severity, before.severity);
        assert_eq!(after.metric, before.metric);
        assert_eq!(after.observed, before.observed);
        assert_eq!(after.expected, before.expected);
        assert_eq!(after.description, before.description);
    }
}

pub(crate) struct MockSimulator {
    probs: parking_lot::Mutex<VecDeque<f64>>,
}
impl MockSimulator {
    pub(crate) fn new(p: Vec<f64>) -> Self {
        Self {
            probs: parking_lot::Mutex::new(VecDeque::from(p)),
        }
    }
}
#[async_trait::async_trait]
impl noema_intel::Simulator for MockSimulator {
    async fn simulate(
        &self,
        _g: Arc<SOPGraph>,
        _ctx: &ExecutionContext,
        _id: &str,
        _sop_id: &str,
        _goal: Option<&str>,
    ) -> Result<noema_intel::SimulationResult, noema_types::IntelError> {
        let p = self.probs.lock().pop_front().unwrap_or(0.5);
        Ok(noema_intel::SimulationResult {
            path_id: "p1".into(),
            success_probability: p,
            estimated_cost: 100,
            predicted_stability: 1.0,
            predicted_effort: 50,
            predicted_outcome: "ok".into(),
        })
    }
}

use crate::strategic_manager::StrategicManager;
pub(crate) use noema_config::CognitiveLoopConfig;
use std::collections::VecDeque;

pub(crate) async fn setup_manager(probs: Vec<f64>) -> StrategicManager {
    let simulator = Arc::new(MockSimulator::new(probs));
    let intel = Arc::new(noema_intel::NoemaIntel::new(
        simulator,
        Arc::new(MockLogicalSimulator),
        Arc::new(MockReflector),
        Arc::new(MockEvolver),
    ));

    let llm: Arc<dyn noema_llm_traits::LlmClient> =
        Arc::new(noema_tools_llm_contract::DummyLlmClient);
    let synthesizer: Arc<dyn noema_intel::FlowSynthesizer> = Arc::new(
        noema_intel::GoalDrivenSynthesizer::new(Arc::new(MockToolExecutor)),
    );

    let intelligence_manager = Arc::new(IntelligenceManager::new(
        intel,
        synthesizer,
        llm.clone(),
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
    ));

    let state_store = Arc::new(
        noema_mem::MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default())
            .await
            .expect("in-memory MfsStore"),
    );
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.expect("sqlite pool");
    let sop_store = Arc::new(noema_mem::SopSqlStore::new(pool.clone()).await.expect("sop store"));
    let knowledge = Arc::new(noema_knowledge::AssetManager::new(
        std::path::PathBuf::from(".omo/test_knowledge"),
    ));
    let intervention = Arc::new(crate::intervention_manager::InterventionManager::new());
    let internalization = Arc::new(crate::internalization_manager::InternalizationManager::new(
        llm.clone(),
        knowledge.clone(),
    ));
    let execution_manager = Arc::new(ExecutionManager::new(
        state_store.clone(),
        sop_store,
        Arc::new(MockToolExecutor),
        Arc::new(MockTestExecutor),
        intervention.clone(),
        internalization.clone(),
        None,
    ));

    let config = CognitiveLoopConfig {
        max_iterations: 1,
        convergence_threshold: 0.01,
        llm_stage_timeout_secs: 30,
        adaptive_depth: noema_config::AdaptiveDepthConfig::default(),
        anomaly_detector: noema_config::AnomalyDetectorConfig::default(),
        token_budget: noema_config::TokenBudgetConfig::default(),
    };

    let benchmark = Arc::new(parking_lot::Mutex::new(
        noema_benchmark::ContinuousBenchmark::new(".omo/test_bench"),
    ));
    let meta_learner = Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
        ".omo/test_meta",
    )));
    let roadmap = Arc::new(noema_roadmap::RoadmapManager::new(
        state_store.clone(),
        Arc::new({
            let store = noema_mem::RoadmapSqlStore::new(pool.clone()).await.expect("roadmap store");
            store.init_schema().await.expect("init roadmap schema");
            store
        }),
        Arc::new(noema_roadmap::proposal_manager::ProposalManager::new(
            state_store.clone(),
        )),
    ));

    StrategicManager::new(
        intelligence_manager,
        execution_manager,
        config,
        Arc::new(crate::AgentChannel::new()),
        benchmark,
        meta_learner,
        Arc::new(MockExperienceBank),
        knowledge,
        roadmap,
        intervention,
        internalization,
        None,
        Arc::new(noema_tools_executor::executor::test_cmds::TestExecutor::new()),
    )
}
