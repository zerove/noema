use super::*;

// ---------------------------------------------------------------------------
// 配置接线回归：apply_cognitive_loop_config 不得自死锁
// ---------------------------------------------------------------------------

/// ADR-022 P1 评估：静态 token 预算上限开关默认关闭，且配置可显式启用。
#[tokio::test]
pub(crate) async fn test_token_budget_static_cap_default_off_and_configurable() {
    let manager = setup_manager(vec![0.5]).await;

    let default_snapshot = manager.token_budget.read().snapshot();
    assert_eq!(default_snapshot.cap, None);
    assert!(!default_snapshot.exhausted);

    let mut cfg = CognitiveLoopConfig::default();
    cfg.token_budget.cap = Some(100);
    cfg.token_budget.reserve_ratio = 0.2;
    manager.apply_cognitive_loop_config(cfg);

    let configured = manager.token_budget.read().snapshot();
    assert_eq!(configured.cap, Some(100));
    assert_eq!(configured.usage, 0);
    assert!(!configured.exhausted);
}

/// 回归测试：`apply_cognitive_loop_config` 曾把同一个 `parking_lot::Mutex`
/// 在一条 `tracing::info!` 语句里连续锁三次（三个字段各一次）。Rust 会把
/// 语句内的临时值保持到语句结束，因此三个 guard 同时存活，而
/// `parking_lot::Mutex` 不可重入 —— 第二次 lock 永久阻塞。
///
/// 后果不是单元测试失败，而是 **bridge 启动即挂死**：该函数由
/// `MyNoemaBridge::new` 在绑定 HTTP/gRPC 监听之前调用，所以两个端口
/// 都不会 listen，进程静默卡住。
#[test]
pub(crate) fn apply_cognitive_loop_config_completes_without_deadlock() {
    let (tx, rx) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_writer(std::io::sink)
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);

        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(_) => return,
        };
        rt.block_on(async {
            let manager = setup_manager(vec![0.5]).await;
            manager.apply_cognitive_loop_config(CognitiveLoopConfig::default());
        });
        let _ = tx.send(());
    });

    assert!(
        rx.recv_timeout(std::time::Duration::from_secs(20)).is_ok(),
        "apply_cognitive_loop_config deadlocked"
    );
}

/// P1 基线护栏：认知循环执行时必须发出阶段耗时指标（predict/execute/reflect）。
///
/// 该测试只锁“观测存在且带 stage/sop_id 标签”，不锁具体数值；默认行为不变。
#[test]
pub(crate) fn test_cognitive_loop_records_stage_cost_metrics() {
    use metrics_util::debugging::{DebugValue, DebuggingRecorder};
    use noema_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig};

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();
    let sop_id = "test_stage_metrics";

    metrics::with_local_recorder(&recorder, || {
        let rt =
            tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async {
            let manager = setup_manager(vec![0.5, 0.8]).await;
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
            let (_res, report, _evolved) = manager
                .run_cognitive_loop(
                    sop_graph,
                    sop_id,
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await
                .expect("loop should complete");

            assert!(report.iterations >= 1);
        });
    });

    let snapshot = snapshotter.snapshot().into_vec();
    let has_stage = |metric_name: &str, stage: &str| {
        snapshot.iter().any(|(key, _, _, value)| {
            key.key().name() == metric_name
                && key.key().labels().any(|l| l.key() == "stage" && l.value() == stage)
                && key.key().labels().any(|l| l.key() == "sop_id" && l.value() == sop_id)
                && matches!(value, DebugValue::Histogram(_) | DebugValue::Counter(_))
        })
    };

    for stage in ["predict", "execute", "reflect"] {
        assert!(
            has_stage("cognitive_loop_stage_duration_seconds", stage),
            "missing duration metric for stage {stage}"
        );
        assert!(
            has_stage("cognitive_loop_stages_total", stage),
            "missing counter metric for stage {stage}"
        );
    }
}

/// P1 固定样本基线：输出认知循环可复现摘要（迭代/收敛/偏差/token 预算快照）。
///
/// 只用于基线采集口径，不改变默认策略；断言固定样本关键字段存在。
#[test]
pub(crate) fn test_cognitive_loop_baseline_sample_report() {
    use metrics_util::debugging::DebuggingRecorder;
    use noema_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig};

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();
    let sop_id = "test_stage_baseline_sample";

    let (iterations, converged, final_deviation, token_budget_cap_configured) =
        metrics::with_local_recorder(&recorder, || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime");
            rt.block_on(async {
                let manager = setup_manager(vec![0.5, 0.8]).await;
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
                let (_res, report, _evolved) = manager
                    .run_cognitive_loop(
                        sop_graph,
                        sop_id,
                        None,
                        None,
                        None,
                        None,
                        |_id, _e| {},
                        None,
                        None,
                    )
                    .await
                    .expect("loop should complete");
                let budget = manager.token_budget.read().snapshot();
                (
                    report.iterations,
                    report.converged,
                    report.final_deviation,
                    budget.cap.is_some(),
                )
            })
        });

    let snapshot = snapshotter.snapshot().into_vec();
    let stage_metrics = snapshot
        .iter()
        .filter(|(key, _, _, _)| {
            key.key().name() == "cognitive_loop_stages_total"
                && key.key().labels().any(|l| l.key() == "sop_id" && l.value() == sop_id)
        })
        .count();

    assert!(iterations >= 1);
    assert!(
        stage_metrics >= 3,
        "expected >=3 stage counter series, got {stage_metrics}"
    );

    println!(
        "COGNITIVE_STAGE_BASELINE {}",
        serde_json::json!({
            "sop_id": sop_id,
            "iterations": iterations,
            "converged": converged,
            "final_deviation": final_deviation,
            "token_budget_cap_configured": token_budget_cap_configured,
            "stage_counter_series": stage_metrics,
        })
    );
}
