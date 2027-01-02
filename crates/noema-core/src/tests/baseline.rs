use super::legacy::CognitiveLoopConfig;
use super::legacy::*;

/// P1 固定样本集基线：多样本汇总收敛率/迭代/偏差/token 预算快照（不启用自适应配额）。
#[test]
fn test_cognitive_loop_baseline_multi_sample_report() {
    use metrics_util::debugging::DebuggingRecorder;
    use noema_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig};

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();

    let mut reports = Vec::new();
    metrics::with_local_recorder(&recorder, || {
        let rt =
            tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async {
            let samples = vec![
                ("sample_a_accept", vec![0.5, 0.8]),
                ("sample_b_reject", vec![0.5, 0.3]),
                ("sample_c_converge", vec![0.0]),
            ];
            for (name, deviations) in samples {
                let manager = setup_manager(deviations).await;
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
                let sop_id = format!("test_stage_baseline_{name}");
                let (_res, report, _evolved) = manager
                    .run_cognitive_loop(
                        sop_graph,
                        &sop_id,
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
                reports.push(serde_json::json!({
                    "sample": name,
                    "sop_id": sop_id,
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "final_deviation": report.final_deviation,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                }));
            }

            // pivot/恢复边界
            let manager = setup_manager_with_sequenced_reflector(
                [0.9, 0.0],
                2,
                ".omo/test_knowledge_stage_baseline_pivot",
            )
            .await;
            let (_res, report, _evolved) = manager
                .run_cognitive_loop(
                    single_node_sop(),
                    "test_stage_baseline_pivot_recovery",
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await
                .expect("pivot recovery should complete");
            let budget = manager.token_budget.read().snapshot();
            reports.push(serde_json::json!({
                "sample": "sample_d_pivot_recovery",
                "sop_id": "test_stage_baseline_pivot_recovery",
                "iterations": report.iterations,
                "converged": report.converged,
                "final_deviation": report.final_deviation,
                "token_usage": budget.usage,
                "token_cap": budget.cap,
                "token_exhausted": budget.exhausted,
            }));

            // 未收敛边界（达到迭代上限）
            let manager = setup_manager_with_seq_threshold(
                [0.9, 0.9, 0.9],
                2,
                ".omo/test_knowledge_stage_baseline_non_converge",
                false,
                0.01,
            )
            .await;
            let (_res, report, _evolved) = manager
                .run_cognitive_loop(
                    single_node_sop(),
                    "test_stage_baseline_non_converged",
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await
                .expect("non-converged loop should still return report");
            let budget = manager.token_budget.read().snapshot();
            reports.push(serde_json::json!({
                "sample": "sample_e_non_converged",
                "sop_id": "test_stage_baseline_non_converged",
                "iterations": report.iterations,
                "converged": report.converged,
                "final_deviation": report.final_deviation,
                "token_usage": budget.usage,
                "token_cap": budget.cap,
                "token_exhausted": budget.exhausted,
            }));
        });
    });

    let snapshot = snapshotter.snapshot().into_vec();
    let total_stage_series = snapshot
        .iter()
        .filter(|(key, _, _, _)| key.key().name() == "cognitive_loop_stages_total")
        .count();
    let total_stage_token_series = snapshot
        .iter()
        .filter(|(key, _, _, _)| key.key().name() == "cognitive_loop_stage_tokens_total")
        .count();
    let stage_token_by_stage = |stage: &str| {
        snapshot
            .iter()
            .filter(|(key, _, _, _)| {
                key.key().name() == "cognitive_loop_stage_tokens_total"
                    && key.key().labels().any(|l| l.key() == "stage" && l.value() == stage)
            })
            .count()
    };
    let converged_count = reports.iter().filter(|r| r["converged"] == true).count();

    assert_eq!(reports.len(), 5);
    assert!(
        total_stage_series >= 5,
        "expected stage counters, got {total_stage_series}"
    );
    assert!(
        total_stage_token_series >= 1,
        "expected stage token counters, got {total_stage_token_series}"
    );

    println!(
        "COGNITIVE_STAGE_BASELINE_MULTI {}",
        serde_json::json!({
            "sample_count": reports.len(),
            "converged_count": converged_count,
            "success_rate": (converged_count as f64) / (reports.len() as f64),
            "stage_counter_series_total": total_stage_series,
            "stage_token_counter_series_total": total_stage_token_series,
            "stage_token_counter_series_by_stage": {
                "predict": stage_token_by_stage("predict"),
                "reflect": stage_token_by_stage("reflect"),
                "critique": stage_token_by_stage("critique"),
            },
            "samples": reports,
        })
    );
}

/// P1 固定样本：按图规模（小/中/大）记录迭代/收敛/token 预算快照（Mock，可复现）。
#[test]
fn test_cognitive_loop_baseline_graph_size_report() {
    use metrics_util::debugging::DebuggingRecorder;
    use noema_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig};

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();
    let mut reports = Vec::new();

    metrics::with_local_recorder(&recorder, || {
        let rt =
            tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async {
            let samples = [
                ("small_1n", 1usize),
                ("medium_5n", 5usize),
                ("large_20n", 20usize),
            ];
            for (name, node_count) in samples {
                let manager = setup_manager(vec![0.5, 0.8]).await;
                let nodes: Vec<SOPNodeConfig> = (0..node_count)
                    .map(|i| SOPNodeConfig {
                        name: format!("n{i}"),
                        kind: NodeKind::Wasm {
                            tool_id: "t".into(),
                            fuel_limit: 100,
                            args: Vec::new(),
                        },
                    })
                    .collect();
                let edges: Vec<(usize, usize)> =
                    (0..node_count.saturating_sub(1)).map(|i| (i, i + 1)).collect();
                let config_sop = SOPGraphConfig { nodes, edges };
                let sop_graph = make_sop_graph(&config_sop);
                let sop_id = format!("test_stage_baseline_graph_{name}");
                let (_res, report, _evolved) = manager
                    .run_cognitive_loop(
                        sop_graph,
                        &sop_id,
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
                reports.push(serde_json::json!({
                    "sample": name,
                    "node_count": node_count,
                    "sop_id": sop_id,
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "final_deviation": report.final_deviation,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                }));
            }
        });
    });

    let _ = snapshotter.snapshot();
    assert_eq!(reports.len(), 3);
    assert!(reports.iter().all(|r| r["converged"] == true));

    println!(
        "COGNITIVE_STAGE_BASELINE_GRAPH_SIZES {}",
        serde_json::json!({
            "sample_count": reports.len(),
            "success_rate": 1.0,
            "samples": reports,
        })
    );
}

/// P1 固定样本：失败/边界模式（Mock）——用于观察异常路径下的迭代与 token 记录。
#[test]
fn test_cognitive_loop_baseline_failure_mode_report() {
    use metrics_util::debugging::DebuggingRecorder;

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();
    let mut reports = Vec::new();

    metrics::with_local_recorder(&recorder, || {
        let rt =
            tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async {
            // 逻辑缺陷信号：预测期触发 pivot_reason；该配置下可能返回 AllIterationsPivoted（失败路径）。
            let manager = setup_manager_with_critical_flaw_reflector(0.9).await;
            let result = manager
                .run_cognitive_loop(
                    single_node_sop(),
                    "test_stage_baseline_failure_critical_flaw",
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await;
            let budget = manager.token_budget.read().snapshot();
            match result {
                Ok((_res, report, _evolved)) => reports.push(serde_json::json!({
                    "sample": "critical_flaw_signal",
                    "sop_id": "test_stage_baseline_failure_critical_flaw",
                    "outcome": "ok",
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "final_deviation": report.final_deviation,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                })),
                Err(e) => reports.push(serde_json::json!({
                    "sample": "critical_flaw_signal",
                    "sop_id": "test_stage_baseline_failure_critical_flaw",
                    "outcome": "error",
                    "error": e.to_string(),
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                })),
            }

            // 未收敛边界：连续高偏差达到迭代上限。
            let manager = setup_manager_with_seq_threshold(
                [0.9, 0.9, 0.9],
                2,
                ".omo/test_knowledge_stage_baseline_failure_non_converge",
                false,
                0.01,
            )
            .await;
            let result = manager
                .run_cognitive_loop(
                    single_node_sop(),
                    "test_stage_baseline_failure_non_converged",
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await;
            let budget = manager.token_budget.read().snapshot();
            match result {
                Ok((_res, report, _evolved)) => reports.push(serde_json::json!({
                    "sample": "max_iterations_non_converged",
                    "sop_id": "test_stage_baseline_failure_non_converged",
                    "outcome": "ok",
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "final_deviation": report.final_deviation,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                })),
                Err(e) => reports.push(serde_json::json!({
                    "sample": "max_iterations_non_converged",
                    "sop_id": "test_stage_baseline_failure_non_converged",
                    "outcome": "error",
                    "error": e.to_string(),
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                })),
            }
        });
    });

    let _ = snapshotter.snapshot();
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|r| {
        match r["outcome"].as_str() {
            Some("ok") => r["iterations"].as_u64().unwrap_or(0) >= 1,
            Some("error") => !r["error"].as_str().unwrap_or("").is_empty(),
            _ => r["iterations"].as_u64().unwrap_or(0) >= 1,
        }
    }));

    println!(
        "COGNITIVE_STAGE_BASELINE_FAILURE_MODES {}",
        serde_json::json!({
            "sample_count": reports.len(),
            "samples": reports,
        })
    );
}

/// P1 静态预算上限对照：同一固定样本矩阵下开启 cap（实验配置，默认 off）观察影响。
#[test]
fn test_cognitive_loop_baseline_multi_sample_report_with_static_cap() {
    use metrics_util::debugging::DebuggingRecorder;
    use noema_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig};

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();

    let mut reports = Vec::new();
    metrics::with_local_recorder(&recorder, || {
        let rt =
            tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async {
            let samples = vec![
                ("sample_a_accept", vec![0.5, 0.8]),
                ("sample_b_reject", vec![0.5, 0.3]),
                ("sample_c_converge", vec![0.0]),
            ];
            for (name, deviations) in samples {
                let manager = setup_manager(deviations).await;
                let mut cfg = CognitiveLoopConfig::default();
                cfg.token_budget.cap = Some(100);
                cfg.token_budget.reserve_ratio = 0.0;
                manager.apply_cognitive_loop_config(cfg);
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
                let sop_id = format!("test_stage_baseline_cap_{name}");
                let (_res, report, _evolved) = manager
                    .run_cognitive_loop(
                        sop_graph,
                        &sop_id,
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
                reports.push(serde_json::json!({
                    "sample": name,
                    "sop_id": sop_id,
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "final_deviation": report.final_deviation,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                }));
            }

            let manager = setup_manager_with_sequenced_reflector(
                [0.9, 0.0],
                2,
                ".omo/test_knowledge_stage_baseline_pivot_cap",
            )
            .await;
            let mut cfg = CognitiveLoopConfig::default();
            cfg.token_budget.cap = Some(100);
            cfg.token_budget.reserve_ratio = 0.0;
            manager.apply_cognitive_loop_config(cfg);
            let (_res, report, _evolved) = manager
                .run_cognitive_loop(
                    single_node_sop(),
                    "test_stage_baseline_pivot_recovery_cap",
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await
                .expect("pivot recovery should complete");
            let budget = manager.token_budget.read().snapshot();
            reports.push(serde_json::json!({
                "sample": "sample_d_pivot_recovery",
                "sop_id": "test_stage_baseline_pivot_recovery_cap",
                "iterations": report.iterations,
                "converged": report.converged,
                "final_deviation": report.final_deviation,
                "token_usage": budget.usage,
                "token_cap": budget.cap,
                "token_exhausted": budget.exhausted,
            }));

            let manager = setup_manager_with_seq_threshold(
                [0.9, 0.9, 0.9],
                2,
                ".omo/test_knowledge_stage_baseline_non_converge_cap",
                false,
                0.01,
            )
            .await;
            let mut cfg = CognitiveLoopConfig::default();
            cfg.token_budget.cap = Some(100);
            cfg.token_budget.reserve_ratio = 0.0;
            manager.apply_cognitive_loop_config(cfg);
            let (_res, report, _evolved) = manager
                .run_cognitive_loop(
                    single_node_sop(),
                    "test_stage_baseline_non_converged_cap",
                    None,
                    None,
                    None,
                    None,
                    |_id, _e| {},
                    None,
                    None,
                )
                .await
                .expect("non-converged loop should still return report");
            let budget = manager.token_budget.read().snapshot();
            reports.push(serde_json::json!({
                "sample": "sample_e_non_converged",
                "sop_id": "test_stage_baseline_non_converged_cap",
                "iterations": report.iterations,
                "converged": report.converged,
                "final_deviation": report.final_deviation,
                "token_usage": budget.usage,
                "token_cap": budget.cap,
                "token_exhausted": budget.exhausted,
            }));
        });
    });

    let snapshot = snapshotter.snapshot().into_vec();
    let total_stage_token_series = snapshot
        .iter()
        .filter(|(key, _, _, _)| key.key().name() == "cognitive_loop_stage_tokens_total")
        .count();
    let stage_token_by_stage = |stage: &str| {
        snapshot
            .iter()
            .filter(|(key, _, _, _)| {
                key.key().name() == "cognitive_loop_stage_tokens_total"
                    && key.key().labels().any(|l| l.key() == "stage" && l.value() == stage)
            })
            .count()
    };
    let converged_count = reports.iter().filter(|r| r["converged"] == true).count();
    let exhausted_count = reports.iter().filter(|r| r["token_exhausted"] == true).count();

    assert_eq!(reports.len(), 5);
    assert!(
        total_stage_token_series >= 1,
        "expected stage token counters, got {total_stage_token_series}"
    );

    println!(
        "COGNITIVE_STAGE_BASELINE_MULTI_CAP {}",
        serde_json::json!({
            "sample_count": reports.len(),
            "converged_count": converged_count,
            "success_rate": (converged_count as f64) / (reports.len() as f64),
            "token_exhausted_count": exhausted_count,
            "stage_token_counter_series_total": total_stage_token_series,
            "stage_token_counter_series_by_stage": {
                "predict": stage_token_by_stage("predict"),
                "reflect": stage_token_by_stage("reflect"),
                "critique": stage_token_by_stage("critique"),
            },
            "samples": reports,
        })
    );
}

/// P1 静态预算候选 cap 对照（实验配置，默认 off）：同一 5 样本矩阵比较候选上限影响。
#[test]
fn test_cognitive_loop_baseline_multi_sample_report_with_candidate_caps() {
    use metrics_util::debugging::DebuggingRecorder;
    use noema_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig};

    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();
    let mut comparisons = Vec::new();

    metrics::with_local_recorder(&recorder, || {
        let rt =
            tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async {
            for cap in [4096_u64, 8192, 16384] {
                let mut reports = Vec::new();
                let samples = vec![
                    ("sample_a_accept", vec![0.5, 0.8]),
                    ("sample_b_reject", vec![0.5, 0.3]),
                    ("sample_c_converge", vec![0.0]),
                ];
                for (name, deviations) in samples {
                    let manager = setup_manager(deviations).await;
                    let mut cfg = CognitiveLoopConfig::default();
                    cfg.token_budget.cap = Some(cap);
                    cfg.token_budget.reserve_ratio = 0.1;
                    manager.apply_cognitive_loop_config(cfg);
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
                    let sop_id = format!("test_stage_baseline_cap_{cap}_{name}");
                    let (_res, report, _evolved) = manager
                        .run_cognitive_loop(
                            sop_graph,
                            &sop_id,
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
                    reports.push(serde_json::json!({
                        "sample": name,
                        "iterations": report.iterations,
                        "converged": report.converged,
                        "token_usage": budget.usage,
                        "token_cap": budget.cap,
                        "token_exhausted": budget.exhausted,
                    }));
                }

                let manager = setup_manager_with_sequenced_reflector(
                    [0.9, 0.0],
                    2,
                    ".omo/test_knowledge_stage_baseline_candidate_pivot",
                )
                .await;
                let mut cfg = CognitiveLoopConfig::default();
                cfg.token_budget.cap = Some(cap);
                cfg.token_budget.reserve_ratio = 0.1;
                manager.apply_cognitive_loop_config(cfg);
                let (_res, report, _evolved) = manager
                    .run_cognitive_loop(
                        single_node_sop(),
                        &format!("test_stage_baseline_cap_{cap}_pivot_recovery"),
                        None,
                        None,
                        None,
                        None,
                        |_id, _e| {},
                        None,
                        None,
                    )
                    .await
                    .expect("pivot recovery should complete");
                let budget = manager.token_budget.read().snapshot();
                reports.push(serde_json::json!({
                    "sample": "sample_d_pivot_recovery",
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                }));

                let manager = setup_manager_with_seq_threshold(
                    [0.9, 0.9, 0.9],
                    2,
                    ".omo/test_knowledge_stage_baseline_candidate_non_converge",
                    false,
                    0.01,
                )
                .await;
                let mut cfg = CognitiveLoopConfig::default();
                cfg.token_budget.cap = Some(cap);
                cfg.token_budget.reserve_ratio = 0.1;
                manager.apply_cognitive_loop_config(cfg);
                let (_res, report, _evolved) = manager
                    .run_cognitive_loop(
                        single_node_sop(),
                        &format!("test_stage_baseline_cap_{cap}_non_converged"),
                        None,
                        None,
                        None,
                        None,
                        |_id, _e| {},
                        None,
                        None,
                    )
                    .await
                    .expect("non-converged loop should still return report");
                let budget = manager.token_budget.read().snapshot();
                reports.push(serde_json::json!({
                    "sample": "sample_e_non_converged",
                    "iterations": report.iterations,
                    "converged": report.converged,
                    "token_usage": budget.usage,
                    "token_cap": budget.cap,
                    "token_exhausted": budget.exhausted,
                }));

                let converged_count = reports.iter().filter(|r| r["converged"] == true).count();
                let exhausted_count =
                    reports.iter().filter(|r| r["token_exhausted"] == true).count();
                comparisons.push(serde_json::json!({
                    "cap": cap,
                    "reserve_ratio": 0.1,
                    "sample_count": reports.len(),
                    "converged_count": converged_count,
                    "success_rate": (converged_count as f64) / (reports.len() as f64),
                    "token_exhausted_count": exhausted_count,
                    "samples": reports,
                }));
            }
        });
    });

    let _ = snapshotter.snapshot();
    // 候选 cap 对该 mock 基线不应触发耗尽或成功率回退（单样本上界 ~4104 tokens）。
    for row in &comparisons {
        assert_eq!(row["sample_count"], 5);
        assert_eq!(
            row["token_exhausted_count"], 0,
            "unexpected exhaustion: {row}"
        );
        assert_eq!(row["converged_count"], 4, "success rate regressed: {row}");
    }

    println!(
        "COGNITIVE_STAGE_BASELINE_CANDIDATE_CAPS {}",
        serde_json::json!({ "comparisons": comparisons })
    );
}
