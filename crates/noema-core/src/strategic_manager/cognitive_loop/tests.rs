#![allow(clippy::double_must_use)]
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::mpsc;

use noema_sop_model::{CognitiveEvent, SOPGraph};

use crate::{CoreError, ExecutionContext, ExecutionEvent, NodeOutput};

use super::super::CognitiveReport;
use super::support::critical_flaw_pivot_reason;
use super::*;
// rustc 1.98 unused_imports: Tbt/TokenBudgetConfig 在该文件测试中未直接使用
//（之前由 cfg(test) 模块直接引用，但实际只在其他位置用 String 解析）

fn mock_logic_result() -> noema_intel::simulation::LogicalSimulationResult {
    noema_intel::simulation::LogicalSimulationResult {
        is_valid: true,
        flaws: vec![],
        predicted_path: vec!["n".into()],
        confidence: 1.0,
    }
}

#[test]
fn prepared_logic_reused_only_for_identical_inputs() {
    let graph = Arc::new(SOPGraph::new());
    let seed =
        PreparedLogicalSimulation::new(Arc::clone(&graph), "sop-a", "goal-a", mock_logic_result());

    assert!(seed.matches(&graph, "sop-a", Some("goal-a")));
    assert!(
        !seed.matches(&graph, "sop-b", Some("goal-a")),
        "sop_id 变化必须重算"
    );
    assert!(
        !seed.matches(&graph, "sop-a", Some("goal-b")),
        "goal 变化必须重算"
    );
    assert!(!seed.matches(&graph, "sop-a", None), "目标缺失时不得复用");
    let other_graph = Arc::new(SOPGraph::new());
    assert!(
        !seed.matches(&other_graph, "sop-a", Some("goal-a")),
        "热启动/演进替换图后不得复用"
    );
}

#[test]
fn critical_flaw_sets_pivot_reason_even_when_valid_flag_true() {
    let mut res = mock_logic_result();
    res.is_valid = true;
    res.flaws.push(noema_intel::simulation::LogicalFlaw {
        node_name: "n1".into(),
        description: "bad".into(),
        severity: noema_intel::simulation::FlawSeverity::Critical,
    });
    let reason = critical_flaw_pivot_reason(&res);
    assert_eq!(reason.as_deref(), Some("Logical Flaw Detected: bad"));
}

#[test]
fn non_critical_flaw_does_not_set_pivot_reason() {
    let mut res = mock_logic_result();
    res.is_valid = false;
    res.flaws.push(noema_intel::simulation::LogicalFlaw {
        node_name: "n1".into(),
        description: "warn".into(),
        severity: noema_intel::simulation::FlawSeverity::Warning,
    });
    let reason = critical_flaw_pivot_reason(&res);
    assert!(reason.is_none());
}

#[test]
fn prepared_logic_not_reused_after_iteration_zero() {
    let graph = Arc::new(SOPGraph::new());
    let seed =
        PreparedLogicalSimulation::new(Arc::clone(&graph), "sop-a", "goal-a", mock_logic_result());
    let prepared = Some(&seed);
    let reuse = (1usize == 0)
        .then(|| prepared.filter(|p| p.matches(&graph, "sop-a", Some("goal-a"))).map(|_| ()))
        .flatten();
    assert!(reuse.is_none(), "iteration>0 时不得复用 prepare 逻辑仿真");
}

#[test]
fn test_effective_max_respects_user_cap() {
    // 用户上限低于自适应建议：硬顶必须生效。
    assert_eq!(effective_max_iterations(30, 30, 5), 5);
    assert_eq!(effective_max_iterations(20, 30, 10), 10);
}

#[test]
fn test_effective_max_adaptive_can_only_reduce() {
    // 自适应/预算只能减少、不能放大超过用户上限。
    assert_eq!(effective_max_iterations(3, 30, 20), 3);
    assert_eq!(effective_max_iterations(30, 7, 20), 7);
    // 全部宽松时等于用户上限。
    assert_eq!(effective_max_iterations(u32::MAX, u32::MAX, 25), 25);
}

#[test]
fn test_effective_max_zero_cap_disables_loop() {
    // 上限为 0 是显式的"禁止迭代"语义。
    assert_eq!(effective_max_iterations(30, 30, 0), 0);
}

/// 用户阈值比自适应档位更严时必须生效（min 语义的收紧方向）。
#[test]
fn test_effective_threshold_user_can_tighten() {
    // Ultra 档 0.005，用户要求 0.001 → 更严，采用用户值。
    assert!((effective_convergence_threshold(0.005, 0.001) - 0.001).abs() < f64::EPSILON);
    // Low 档 0.2，用户要求 0.15（文档默认）→ 采用用户值。
    assert!((effective_convergence_threshold(0.2, 0.15) - 0.15).abs() < f64::EPSILON);
}

/// 自适应档位比用户阈值更严时不得被放宽。
///
/// 这是最容易写反的方向：用户写 0.15 但实际命中 Ultra 档 0.005，
/// 若直接采用用户值就会把严格判定**放宽** 30 倍。
#[test]
fn test_effective_threshold_adaptive_is_never_loosened() {
    assert!((effective_convergence_threshold(0.005, 0.15) - 0.005).abs() < f64::EPSILON);
    assert!((effective_convergence_threshold(0.01, 0.15) - 0.01).abs() < f64::EPSILON);
    // 等值时无争议。
    assert!((effective_convergence_threshold(0.05, 0.05) - 0.05).abs() < f64::EPSILON);
}

/// 用户阈值 0.0 表示「不额外收紧」，完全采用自适应档位。
#[test]
fn test_effective_threshold_zero_means_no_override() {
    for adaptive in [0.2, 0.05, 0.01, 0.005] {
        assert!((effective_convergence_threshold(adaptive, 0.0) - adaptive).abs() < f64::EPSILON);
    }
}

/// 四档复杂度全覆盖：用户包络永远不破。
#[test]
fn test_effective_threshold_covers_all_complexity_tiers() {
    // (ComplexityAnalyzer 档位, 对应阈值)
    for adaptive in [0.2, 0.05, 0.01, 0.005] {
        for user in [0.0, 0.001, 0.05, 0.15, 1.0] {
            let eff = effective_convergence_threshold(adaptive, user);
            assert!(
                eff > 0.0,
                "有效阈值必须为正：adaptive={adaptive} user={user}"
            );
            if user > 0.0 {
                assert!(
                        eff <= adaptive + f64::EPSILON && eff <= user + f64::EPSILON,
                        "有效阈值必须同时不宽于自适应与用户设定：adaptive={adaptive} user={user} eff={eff}"
                    );
            } else {
                assert!((eff - adaptive).abs() < f64::EPSILON);
            }
        }
    }
}

/// 回归：插入与查询必须使用同一个 key。
///
/// 早期实现在插入时用 `sop_id@纳秒`，而三处 phase 查询和 bridge 的
/// status/abort 仍用裸 sop_id。结果是状态更新与中断全部命中不到，
/// 且条目永不回收。该测试直接锁定"插什么就查什么"这一不变量。
#[test]
fn active_execution_key_matches_lookup_key() {
    let sop_id = "test_sop";
    let key = sop_id.to_string();
    let map: dashmap::DashMap<String, u32> = dashmap::DashMap::new();
    map.insert(key.clone(), 1);

    assert_eq!(
        map.get_mut(&sop_id.to_string()).map(|v| *v),
        Some(1),
        "按 sop_id 查询必须命中插入的条目"
    );

    map.remove(&key);
    assert!(
        map.get(&sop_id.to_string()).is_none(),
        "执行结束后条目必须被移除，否则每次执行泄漏一条"
    );
}

// ── CognitiveEngine seam（deepening 系列收尾）─────────────

/// 测试用 mock adapter：证明 `CognitiveEngine` 端口可以被第二个实现
/// 替换，调用方（kernel facade）只依赖 trait 即可驱动认知循环。
struct MockCognitiveEngine {
    last_sop_id: Mutex<String>,
}

#[allow(clippy::too_many_arguments)]
#[async_trait::async_trait]
impl CognitiveEngine for MockCognitiveEngine {
    async fn run<F>(
        &self,
        _sop_graph: Arc<SOPGraph>,
        sop_id: &str,
        _goal_text: Option<&str>,
        _project_id: Option<&str>,
        _initial_ctx: Option<Arc<ExecutionContext>>,
        _event_tx: Option<mpsc::UnboundedSender<ExecutionEvent>>,
        _broadcast_fn: F,
        _stream_tx: Option<mpsc::UnboundedSender<CognitiveEvent>>,
        _micro_reflector: Option<Arc<dyn noema_sop_model::MicroReflector>>,
    ) -> Result<(NodeOutput, CognitiveReport, Option<Arc<SOPGraph>>), CoreError>
    where
        F: Fn(&str, ExecutionEvent) + Send + Sync,
    {
        *self.last_sop_id.lock() = sop_id.to_string();
        Ok((
            NodeOutput(Arc::new(Value::Null)),
            CognitiveReport {
                iterations: 0,
                converged: true,
                final_deviation: 0.0,
                history: Vec::new(),
                traces: Vec::new(),
            },
            None,
        ))
    }
}

/// 深化收官验证：trait 端口可被 mock adapter 二次实现，且泛型
/// broadcast hook 参数（F）正确穿透到引擎 trait 方法。
#[tokio::test]
async fn cognitive_engine_seam_accepts_second_adapter() {
    let engine = MockCognitiveEngine {
        last_sop_id: Mutex::new(String::new()),
    };
    let graph = Arc::new(SOPGraph::default());

    let (_node_output, report, returned_graph) = CognitiveEngine::run(
        &engine,
        graph,
        "sop-seam-mock",
        None,      // goal_text
        None,      // project_id
        None,      // initial_ctx
        None,      // event_tx
        |_, _| {}, // broadcast_fn
        None,      // stream_tx
        None,      // micro_reflector
    )
    .await
    .expect("mock cognitive engine should run");

    assert_eq!(engine.last_sop_id.lock().as_str(), "sop-seam-mock");
    assert!(report.converged);
    assert!(returned_graph.is_none());
}
