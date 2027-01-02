use super::*;

// ---------------------------------------------------------------------------
// 零真实产出的硬失败拦截（AllIterationsPivoted）
// ---------------------------------------------------------------------------

/// 恒定返回指定偏差分的反射器，用来把 supervisor 的 pivot 判定变成确定行为。
///
/// 偏差阈值在 `setup_manager` 中是 `convergence_threshold = 0.01`，
/// 因此返回值 >0.01 即稳定触发 `SupervisorDecision::Pivot`。
pub(crate) struct ScriptedReflector(f64);
#[async_trait::async_trait]
impl noema_intel::reflect::Reflector for ScriptedReflector {
    async fn reflect(
        &self,
        _trace: &str,
        _predicted: &noema_intel::SimulationResult,
        _experiences: Option<&[noema_types::experience::ExperienceTuple]>,
    ) -> Result<noema_intel::reflect::ReflectionReport, noema_types::IntelError> {
        Ok(noema_intel::reflect::ReflectionReport {
            original_sop_id: "scripted".into(),
            deviation_score: self.0,
            suggested_improvements: vec![],
            improvement_signals: vec![],
            evolved_sop_structure: None,
            records: vec![],
        })
    }
}

/// 构造一个只差反射器与仿真概率的 StrategicManager。
///
/// 与 `setup_manager` 同构，区别有二：
/// 1. 注入脚本化偏差分，从而能精确控制 supervisor 是否触发 StrategicPivot；
/// 2. `success_probability` 固定为 0.1，低于 `NoemaSupervisor` 的
///    快速放行门槛（`>= 0.5`）。若输出被判定为健康且概率达标，
///    supervisor 会直接返回 `Continue{deviation: 0.05}` 并**跳过反射器**，
///    脚本化偏差分将完全不起作用。
pub(crate) async fn setup_manager_with_reflector(deviation: f64) -> StrategicManager {
    let simulator = Arc::new(MockSimulator::new(vec![0.1]));
    let intel = Arc::new(noema_intel::NoemaIntel::new(
        simulator,
        Arc::new(MockLogicalSimulator),
        Arc::new(ScriptedReflector(deviation)),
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
        std::path::PathBuf::from(".omo/test_knowledge_pivot"),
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
        noema_benchmark::ContinuousBenchmark::new(".omo/test_bench_pivot"),
    ));
    let meta_learner = Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
        ".omo/test_meta_pivot",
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

/// 单节点成功图：执行器烘焙进节点，返回 `Ok("mock")`。
///
/// P0.1 的脚本化 reflector 用例依赖它，让偏差完全由注入的 reflector 决定。
pub(crate) fn single_node_sop() -> Arc<SOPGraph> {
    make_sop_graph(&SOPGraphConfig {
        nodes: vec![SOPNodeConfig {
            name: "n0".into(),
            kind: NodeKind::Wasm {
                tool_id: "t".into(),
                fuel_limit: 100,
                args: Vec::new(),
            },
        }],
        edges: vec![],
    })
}

/// 单节点失败图，执行器**烘焙进节点**——这是让真实执行真正失败的唯一途径。
///
/// `SOPGraph::from_config` 会把执行器绑进每个 `WasmSOPNode`
/// （`noema-types/src/graph.rs:263-268`），因此给 `ExecutionManager`
/// 换执行器对 `run_cognitive_loop` 无效，必须在这里建图。
pub(crate) fn failing_node_sop() -> Arc<SOPGraph> {
    SOPGraph::from_config(
        &SOPGraphConfig {
            nodes: vec![SOPNodeConfig {
                name: "n0".into(),
                kind: NodeKind::Wasm {
                    tool_id: "t".into(),
                    fuel_limit: 100,
                    args: Vec::new(),
                },
            }],
            edges: vec![],
        },
        Arc::new(FailingToolExecutor),
        Arc::new(MockTestExecutor),
    )
    .expect("failing graph from config")
}

/// 用**真实** `StandardReflector` 复验零产出守卫（非合成夹具）。
///
/// 覆盖动机：P0.1 的其余用例都用 `ScriptedReflector`/`SequencedReflector`
/// 直接返回脚本化偏差，属合成夹具——它锁的是「守卫读的那个数」，而不是
/// 「真实反思器会不会产出那个数」。本用例不注入任何脚本化 reflector，
/// 改用生产 `StandardReflector`，其偏差完全由真实 trace 推导。
///
/// 实际走通的链路（由变异验证反推得出，**不要按直觉写**）：
///
/// 1. `FailingToolExecutor` 执行失败 → 节点不写成功 trace，轨迹为空；
/// 2. `NoemaSupervisor` 的 `output.indicates_failure()` 为真，
///    跳过快速通道，`build_trace(&ctx)` 得到空字符串；
/// 3. `StandardReflector::reflect` 走 `records.is_empty()` 兜底分支，
///    空串既不含 `Error` 也不含 `ResourceExhausted`，因此命中的是
///    **`else` 臂的 0.1**，而不是同一 `if` 的 0.8 臂；
/// 4. `effective_threshold = base * max(success_prob, 0.1)`，
///    `MockSimulator` 首次给 0.1，队列耗尽后回退 0.5；
///    探针实测两次调用的 base 均为 **0.01**（不是 Low 档的 0.2），
///    effective 分别为 0.001 与 0.005，0.1 > 二者均触发 `StrategicPivot`；
/// 5. 唯一迭代只产出 pivot 占位文本 → `AllIterationsPivoted`。
///
/// 变异证据（已实测，均使本用例失败）：
/// - 把 `else` 臂的 0.1 改成 0.0 → 失败，错误变为 `NodeExecutionFailed`；
/// - 让 `FailingToolExecutor` 改返回 `Ok` → 失败，`got Ok: "success"`。
///
/// 反之，把 0.8 臂改成 0.1、或把 `analyze()` 的偏差改坏，**本用例仍全绿**
/// ——说明这两处与本路径无关。这正是「测试通过 ≠ 测试有效」的实例。
#[tokio::test]
pub(crate) async fn test_all_pivoted_with_real_reflector_is_error() {
    let manager = setup_manager_with_real_reflector(".omo/test_knowledge_real_reflector").await;

    let err = match manager
        .run_cognitive_loop(
            failing_node_sop(),
            "test_real_reflector_pivot",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
    {
        Ok((res, _, _)) => {
            panic!("real reflector must detect the failure and pivot, got Ok: {res}")
        },
        Err(e) => e,
    };

    assert!(
        matches!(err, CoreError::AllIterationsPivoted(..)),
        "expected AllIterationsPivoted from the real reflector path, got: {err:?}"
    );

    let msg = err.to_string();
    assert!(
        !msg.contains("SUCCESS"),
        "error message must not claim success: {msg}"
    );
}

#[tokio::test]
pub(crate) async fn test_predict_failure_short_circuits_before_logical_sim() {
    struct FailingSimulator;
    #[async_trait::async_trait]
    impl noema_intel::Simulator for FailingSimulator {
        async fn simulate(
            &self,
            _graph: Arc<SOPGraph>,
            _context: &ExecutionContext,
            _project_id: &str,
            _sop_id: &str,
            _goal: Option<&str>,
        ) -> Result<noema_intel::SimulationResult, noema_types::IntelError> {
            Err(noema_types::IntelError::Internal("sim boom".into()))
        }
    }

    let logical = Arc::new(CountingLogicalSimulator {
        calls: AtomicUsize::new(0),
    });

    let intel = Arc::new(noema_intel::NoemaIntel::new(
        Arc::new(FailingSimulator),
        logical.clone(),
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
        std::path::PathBuf::from(".omo/test_knowledge_predict_short_circuit"),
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
        noema_benchmark::ContinuousBenchmark::new(".omo/test_bench_predict_short_circuit"),
    ));
    let meta_learner = Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
        ".omo/test_meta_predict_short_circuit",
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

    let manager = StrategicManager::new(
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
    );

    let err = match manager
        .run_cognitive_loop(
            Arc::new(SOPGraph::default()),
            "predict-short-circuit",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
    {
        Ok(_) => panic!("simulate failure should propagate"),
        Err(e) => e,
    };

    assert!(
        err.to_string().contains("sim boom"),
        "unexpected error: {err}"
    );
    assert_eq!(
        logical.calls.load(Ordering::SeqCst),
        0,
        "logical simulator must not run when MonteCarlo simulate fails (sequential short-circuit contract)"
    );
}

/// 构造使用生产 `StandardReflector` 的 manager（不注入任何脚本化偏差）。
///
/// 与 `setup_manager_with_reflector` 的唯一区别是 reflector 实例；其余
/// 夹具（内存 store、DummyLlm、MockToolExecutor）保持一致，以便对比。
///
/// 注意：这里给 `ExecutionManager` 传 `FailingToolExecutor` 是**多余**的——
/// `run_cognitive_loop` 执行时用的是「调用方传入的图」，而图在
/// `SOPGraph::from_config` 时就把执行器绑进了每个 `WasmSOPNode`
/// （`noema-types/src/graph.rs:263-268`）。真正生效的是
/// `failing_node_sop()` 建图时用的执行器。保留此处是为了让 manager
/// 自身与图保持一致。
pub(crate) async fn setup_manager_with_real_reflector(knowledge_dir: &str) -> StrategicManager {
    let simulator = Arc::new(MockSimulator::new(vec![0.1]));
    let intel = Arc::new(noema_intel::NoemaIntel::new(
        simulator,
        Arc::new(MockLogicalSimulator),
        Arc::new(noema_intel::StandardReflector),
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
        std::path::PathBuf::from(knowledge_dir),
    ));
    let intervention = Arc::new(crate::intervention_manager::InterventionManager::new());
    let internalization = Arc::new(crate::internalization_manager::InternalizationManager::new(
        llm.clone(),
        knowledge.clone(),
    ));
    let execution_manager = Arc::new(ExecutionManager::new(
        state_store.clone(),
        sop_store,
        Arc::new(FailingToolExecutor),
        Arc::new(MockTestExecutor),
        intervention.clone(),
        internalization.clone(),
        None,
    ));

    let config = CognitiveLoopConfig {
        max_iterations: 2,
        convergence_threshold: 0.01,
        llm_stage_timeout_secs: 30,
        adaptive_depth: noema_config::AdaptiveDepthConfig::default(),
        anomaly_detector: noema_config::AnomalyDetectorConfig::default(),
        token_budget: noema_config::TokenBudgetConfig::default(),
    };

    let benchmark = Arc::new(parking_lot::Mutex::new(
        noema_benchmark::ContinuousBenchmark::new(".omo/test_bench_real_refl"),
    ));
    let meta_learner = Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
        ".omo/test_meta_real_refl",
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

/// 全部迭代都在执行期 pivot 时，必须返回 `AllIterationsPivoted` 而不是 Ok。
///
/// 回归动机（71b01ac）：此前 `execute_phase` 把 StrategicPivot 吞掉并构造
/// `"Strategic Pivot: ..."` 占位文本，`final_result` 非空，于是上层
/// `execute_sop_impl` 直接返回 `status="SUCCESS"`——所有节点都没真正执行成功
/// 却被伪装成成功。
#[tokio::test]
pub(crate) async fn test_all_iterations_pivoted_is_error_not_placeholder_success() {
    let manager = setup_manager_with_reflector(0.9).await;

    // SOPGraph 未实现 Debug，不能用 expect_err/expect（它们要求 Ok 类型: Debug），
    // 改为显式 match 取出错误。
    let err = match manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_all_pivot",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
    {
        Ok((res, _, _)) => panic!("every iteration pivoted, yet the loop returned Ok: {res}"),
        Err(e) => e,
    };

    assert!(
        matches!(err, CoreError::AllIterationsPivoted(..)),
        "expected AllIterationsPivoted, got: {err:?}"
    );

    let msg = err.to_string();
    assert!(
        !msg.contains("SUCCESS"),
        "error message must not claim success: {msg}"
    );
}

/// 偏差分低于阈值时执行真实成功，必须仍然返回 Ok。
///
/// 这是 `AllIterationsPivoted` 拦截的反向保护：若统计条件写错（例如把
/// 预测期的 pivot_reason 也算作「零真实执行」），合法执行会被误判为失败。
#[tokio::test]
pub(crate) async fn test_successful_execution_is_not_flagged_as_all_pivoted() {
    // 0.0 < convergence_threshold(0.01)，supervisor 放行，节点产出真实结果。
    let manager = setup_manager_with_reflector(0.0).await;

    let (res, report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_no_pivot",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("legitimate execution must still succeed");

    assert!(
        !res.to_string().is_empty(),
        "successful execution must return a real result"
    );
    assert!(
        !res.to_string().contains("Strategic Pivot"),
        "successful execution must not return pivot placeholder text: {res}"
    );
    assert!(report.iterations >= 1);
}

/// 预测期「Logical Flaw Detected」不等于「零真实执行」。
///
/// `pivot_reason` 有两个来源：预测阶段的逻辑缺陷（第 723 行）与执行阶段的
/// StrategicPivot（第 855 行）。若统计条件误用 `pivot_reason` 而不是执行期
/// 信号，则一次「预测期发现缺陷、但执行阶段正常产出」的健康迭代会被判为
/// 失败——这是本用例要防的误伤。
#[tokio::test]
pub(crate) async fn test_prediction_phase_logical_flaw_is_not_counted_as_zero_execution() {
    let manager = setup_manager_with_critical_flaw_reflector(0.0).await;

    let (res, _report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_predict_flaw",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("prediction-phase logical flaw must not be treated as zero real execution");

    assert!(
        !res.to_string().contains("Strategic Pivot"),
        "prediction-phase flaw must not produce pivot placeholder: {res}"
    );
}

/// 反射器按调用次序返回脚本化的偏差序列，用尽后重复最后一个值。
///
/// 用于构造「先 pivot、随后恢复」的多轮场景：单轮夹具无法表达
/// 「中途失败但整体成功」这条合法路径。
pub(crate) struct SequencedReflector {
    deviations: std::sync::Mutex<std::collections::VecDeque<f64>>,
}

impl SequencedReflector {
    fn new(deviations: impl IntoIterator<Item = f64>) -> Self {
        Self {
            deviations: std::sync::Mutex::new(deviations.into_iter().collect()),
        }
    }
}

#[async_trait::async_trait]
impl noema_intel::reflect::Reflector for SequencedReflector {
    async fn reflect(
        &self,
        _trace: &str,
        _predicted: &noema_intel::SimulationResult,
        _experiences: Option<&[noema_types::experience::ExperienceTuple]>,
    ) -> Result<noema_intel::reflect::ReflectionReport, noema_types::IntelError> {
        let deviation = {
            let mut queue = self
                .deviations
                .lock()
                .map_err(|_| noema_types::IntelError::Internal("reflector lock poisoned".into()))?;
            if queue.len() > 1 {
                // More scripted deviations remain: consume one but keep the tail
                // so later calls still have something to fall back on.
                queue.pop_front().unwrap_or(0.0)
            } else {
                // Last scripted value (or an empty sequence) repeats forever, so
                // extra iterations behave deterministically.
                queue.front().copied().unwrap_or(0.0)
            }
        };
        Ok(noema_intel::reflect::ReflectionReport {
            original_sop_id: "sequenced".into(),
            deviation_score: deviation,
            suggested_improvements: vec![],
            improvement_signals: vec![],
            evolved_sop_structure: None,
            records: vec![],
        })
    }
}

/// 构造一个反射器按次序返回 `deviations`、迭代上限为 `max_iterations` 的 manager。
///
/// 与 `setup_manager_with_reflector` 同构，但支持多轮：偏差序列里较大的值
/// 会触发执行期 StrategicPivot，较小的值则放行，从而覆盖
/// 「中途 pivot 后恢复」这条合法路径。
pub(crate) async fn setup_manager_with_sequenced_reflector(
    deviations: impl IntoIterator<Item = f64>,
    max_iterations: u32,
    knowledge_dir: &str,
) -> StrategicManager {
    setup_manager_with_sequenced_reflector_and_logic(
        deviations,
        max_iterations,
        knowledge_dir,
        false,
    )
    .await
}

/// 与 `setup_manager_with_sequenced_reflector` 相同，但可让逻辑仿真报告一个
/// Critical 缺陷，从而使**预测期**的 `pivot_reason` 也被赋值。
///
/// 三个信号源必须能同时存在才能验证占位文本判定：
/// - 预测期 `pivot_reason`（Logical Flaw）
/// - 执行期 `exec_pivot`（StrategicPivot）
/// - 执行成功（`exec_pivot == false` 且 `pivot_reason.is_some()`）
///
/// 若夹具不报 flaw，则 `pivot_reason` 恒为 `None`，此时
/// `pivot_reason.is_some()` 与 `exec_pivot` 在行为上完全等价，
/// 占位判定的变异无法被任何用例发现。
pub(crate) async fn setup_manager_with_sequenced_reflector_and_logic(
    deviations: impl IntoIterator<Item = f64>,
    max_iterations: u32,
    knowledge_dir: &str,
    critical_flaw: bool,
) -> StrategicManager {
    setup_manager_with_seq_threshold(
        deviations,
        max_iterations,
        knowledge_dir,
        critical_flaw,
        0.01,
    )
    .await
}

/// [`setup_manager_with_sequenced_reflector_and_logic`] 的变体，
/// 允许指定 `convergence_threshold`，用于验证用户阈值真的参与生效。
pub(crate) async fn setup_manager_with_seq_threshold(
    deviations: impl IntoIterator<Item = f64>,
    max_iterations: u32,
    knowledge_dir: &str,
    critical_flaw: bool,
    threshold: f64,
) -> StrategicManager {
    let simulator = Arc::new(MockSimulator::new(vec![0.1]));
    let logic: Arc<dyn noema_intel::simulation::LogicalSimulator> = if critical_flaw {
        Arc::new(CriticalFlawSimulator::default())
    } else {
        Arc::new(MockLogicalSimulator)
    };
    let intel = Arc::new(noema_intel::NoemaIntel::new(
        simulator,
        logic,
        Arc::new(SequencedReflector::new(deviations)),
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
        std::path::PathBuf::from(knowledge_dir),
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
        max_iterations,
        convergence_threshold: threshold,
        llm_stage_timeout_secs: 30,
        adaptive_depth: noema_config::AdaptiveDepthConfig::default(),
        anomaly_detector: noema_config::AnomalyDetectorConfig::default(),
        token_budget: noema_config::TokenBudgetConfig::default(),
    };

    let benchmark = Arc::new(parking_lot::Mutex::new(
        noema_benchmark::ContinuousBenchmark::new(".omo/test_bench_seq"),
    ));
    let meta_learner = Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
        ".omo/test_meta_seq",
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

/// 中途 pivot、随后恢复并成功，必须仍然返回 Ok。
///
/// 回归动机（71b01ac）：`AllIterationsPivoted` 守卫的注释明确写着
/// 「中途 pivot 后恢复是合法路径」，但此前没有任何测试覆盖这条路径——
/// 只有「全部 pivot」和「全部成功」两个极端，守卫条件写错（例如写成
/// `exec_pivot == true` 即失败）不会被任何用例发现。
#[tokio::test]
pub(crate) async fn test_partial_pivot_then_recovery_still_succeeds() {
    // 第 1 轮偏差 0.9（> convergence_threshold）→ 执行期 StrategicPivot；
    // 第 2 轮偏差 0.0 → 放行并产出真实执行结果。
    let manager =
        setup_manager_with_sequenced_reflector([0.9, 0.0], 2, ".omo/test_knowledge_partial_pivot")
            .await;

    let (res, report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_partial_pivot",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("a later real execution must make the loop succeed despite an earlier pivot");

    assert!(
        !res.to_string().is_empty(),
        "successful execution must return a real result"
    );
    assert!(
        !res.to_string().contains("Strategic Pivot"),
        "the final result must be the recovered execution, not the pivot placeholder: {res}"
    );
    assert_eq!(
        report.iterations, 2,
        "both iterations should have run: one pivoted, one recovered"
    );
}

/// 用户配置的 `convergence_threshold` 必须真正参与生效（接线回归）。
///
/// **缺陷背景**：ADR 005 用自适应深度取代了 v1 的静态阈值，实际阈值改由
/// `ComplexityAnalyzer` 按复杂度分档给出（Low 0.2 / Medium 0.05 /
/// High 0.01 / Ultra 0.005）。但顶层 `cognitive_loop.convergence_threshold`
/// 仍被文档、配置模板与环境变量承诺为可用旋钮，实际只被写进日志——
/// 用户设的值从不生效。
///
/// **可观测性分析**（决定了本用例为何只锁定一个方向）：
/// 本夹具实测命中自适应 **High 档 0.01**。因为修复采用 min 语义
/// （见 `effective_convergence_threshold`），有效阈值 = min(0.01, user)：
/// - `user = 0.001`（更严）→ 有效 0.001，偏差 0.05 无法收敛；
/// - `user = 0.9`（更松）→ 有效仍被拉到 0.01，偏差 0.05 同样不收敛。
///
/// 也就是说**放宽方向在行为上不可观测**（这是 min 语义的刻意安全属性：
/// 用户写大数不能放松严格判定）。未接线的旧版本同样表现为「不收敛」，
/// 因此本用例改用**诊断文本**作为接线证据：pivot 原因里回显的
/// `base {:.2}` 在接线后是 0.001（渲染为 `0.00`），未接线时则是
/// 自适应档位 0.01（渲染为 `0.01`）。两者可直接区分。
#[tokio::test]
pub(crate) async fn test_user_configured_threshold_tightens_convergence() {
    // 偏差恒为 0.05；用户把阈值压到 0.001，远严于自适应档位。
    let manager = setup_manager_with_seq_threshold(
        [0.05],
        3,
        ".omo/test_knowledge_threshold_tighten",
        false,
        0.001,
    )
    .await;

    let (_res, report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_threshold_tighten",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("loop should complete without pivoting");

    assert!(
        !report.converged,
        "deviation 0.05 exceeds the user-tightened threshold 0.001, so it must NOT converge: {report:?}"
    );
    // 不能断言具体迭代次数：循环可能因自适应深度控制器的置信度平台期
    // 而提前跳出，那与阈值无关。真正的不变量是「未收敛」。
    // 接线生效的旁证：pivot 诊断里的 base 阈值为 0.001（被 {:.2} 舍入成 0.00），
    // 而非未接线时恒定的自适应档位 0.01（会显示为 0.01）。
    let pivot_hint = report
        .history
        .iter()
        .flat_map(|it| it.suggestions.iter())
        .find(|s| s.contains("effective threshold"))
        .expect("a pivot at this threshold must record the supervisor diagnostic");
    assert!(
        pivot_hint.contains("base 0.00"),
        "effective base threshold must come from the user setting 0.001 (rendered as 0.00), \
         not the unwired adaptive tier 0.01: {pivot_hint}"
    );
}

/// min 语义的对偶：放宽用户阈值不能绕过自适应档位。
///
/// 与上一个用例成对，锁定「用户写大数也不能把严格判定放松」这一侧。
/// 注意它在**未接线**的旧版本下也会通过（有效阈值恒为 0.01），
/// 因此不作为接线证据，只用于防止后人把 min 误改成 max。
#[tokio::test]
pub(crate) async fn test_loosening_user_threshold_cannot_bypass_adaptive() {
    let manager = setup_manager_with_seq_threshold(
        [0.05],
        3,
        ".omo/test_knowledge_threshold_loosen",
        false,
        0.9,
    )
    .await;

    let (_res, report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_threshold_loosen",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("loop should complete without pivoting");

    assert!(
        !report.converged,
        "adaptive tier must not be loosened by a large user threshold: {report:?}"
    );
}

/// 中途 pivot 后恢复时，`pivot_reason` 诊断信息不得出现在最终结果里。
///
/// 覆盖 `execute_phase` 占位文本判定的第二个来源：即使本轮是**成功**的
/// 执行，只要历史上曾发生执行期 pivot，最终返回的就必须是真实产出，
/// 而不是任何形式的 pivot 说明文本。
#[tokio::test]
pub(crate) async fn test_pivot_diagnostics_do_not_leak_into_recovered_result() {
    let manager =
        setup_manager_with_sequenced_reflector([0.9, 0.0], 2, ".omo/test_knowledge_pivot_leak")
            .await;

    let (res, _report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_pivot_leak",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("recovery after pivot must succeed");

    let text = res.to_string();
    assert!(
        !text.contains("Strategic Pivot"),
        "pivot placeholder leaked into a recovered result: {text}"
    );
    assert!(
        !text.contains("Logical Flaw"),
        "prediction-phase diagnostics leaked into a recovered result: {text}"
    );
}

/// 预测期 flaw 与「中途 pivot 后恢复」同时出现时，占位判定必须只认执行期信号。
///
/// 这是本组用例里**唯一**能捕获占位判定变异的一个。实测证据：
/// 把 `execute_phase` 的判定从 `*exec_pivot` 改回 `pivot_reason.is_some()`
/// 后，本文件其余 4 个 pivot 用例**全部照常通过**——因为它们用
/// `MockLogicalSimulator`（不报 flaw），此时 `pivot_reason` 恒为 `None`，
/// `None.is_some()` 恒为 `false`，与 `exec_pivot` 行为完全一致。
///
/// 只有当预测期 `pivot_reason` 与执行期 `exec_pivot` **取值相反**时，
/// 两种写法才会产生可观测的差异：
/// - 第 2 轮：预测期报 flaw（`pivot_reason = Some`），但 supervisor 放行
///   （`exec_pivot = false`）→ 真实执行成功 → 必须返回真实产出。
#[tokio::test]
pub(crate) async fn test_prediction_flaw_plus_recovery_uses_execution_signal_only() {
    let manager = setup_manager_with_sequenced_reflector_and_logic(
        [0.9, 0.0],
        2,
        ".omo/test_knowledge_flaw_recovery",
        true,
    )
    .await;

    let (res, _report, _evolved) = manager
        .run_cognitive_loop(
            single_node_sop(),
            "test_flaw_recovery",
            None,
            None,
            None,
            None,
            |_id, _e| {},
            None,
            None,
        )
        .await
        .expect("recovery must succeed even with a prediction-phase flaw present");

    let text = res.to_string();
    assert!(
        !text.contains("Strategic Pivot"),
        "a successful iteration was replaced by pivot placeholder text: {text}"
    );
    assert!(
        !text.contains("Logical Flaw"),
        "prediction-phase diagnostics leaked into an executed result: {text}"
    );
    assert!(
        !text.is_empty(),
        "successful execution must return a real result, not diagnostics"
    );
}

/// 与 `setup_manager_with_reflector` 相同，但逻辑仿真报告一个 Critical 缺陷，
/// 从而在预测期把 `pivot_reason` 置为 `Logical Flaw Detected: ...`。
///
/// 执行期反射器返回 0.0，supervisor 放行，因此本轮确有真实执行结果。
pub(crate) async fn setup_manager_with_critical_flaw_reflector(deviation: f64) -> StrategicManager {
    let simulator = Arc::new(MockSimulator::new(vec![0.1]));
    let intel = Arc::new(noema_intel::NoemaIntel::new(
        simulator,
        Arc::new(CriticalFlawSimulator::default()),
        Arc::new(ScriptedReflector(deviation)),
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
        std::path::PathBuf::from(".omo/test_knowledge_flaw"),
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
        noema_benchmark::ContinuousBenchmark::new(".omo/test_bench_flaw"),
    ));
    let meta_learner = Arc::new(parking_lot::Mutex::new(noema_types::MetaLearner::new(
        ".omo/test_meta_flaw",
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
