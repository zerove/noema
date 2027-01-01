//! Integration tests for ADR-023 Phase 1:
//! scoped failure pattern persistence, mutation candidates and the structural gate.

use async_trait::async_trait;
use parking_lot::RwLock;
use serde_json::Value;
use sisyphus_intel::failure_pattern_evolver::{
    FailureCategory, FailurePatternEvolver, FailurePatternLibrary, FailureScope,
};
use sisyphus_intel::reflect::{RecordedNode, ReflectionReport};
use sisyphus_intel::sop_mutation::{
    canonical_ops_key, dedupe_key, graph_config_hash, validate_structure, CandidateState,
    FailureEvidence, GateRejection, InvalidCandidateTransition, MutationCandidate, MutationRisk,
    MAX_FUEL_LIMIT, MAX_NODE_COUNT, MAX_RETRIES_LIMIT,
};
use sisyphus_sop_model::{NodeKind, SOPGraphConfig, SOPNodeConfig, StateStore};
use sisyphus_types::{EvolutionOp, TypesError};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Mock StateStore
// ---------------------------------------------------------------------------

#[derive(Default)]
struct MockStateStore {
    values: Mutex<HashMap<(String, String), Value>>,
    keys_written: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl StateStore for MockStateStore {
    async fn get_state_json(
        &self,
        project_id: &str,
        key: &str,
    ) -> Result<Option<Value>, TypesError> {
        Ok(self.values.lock().unwrap().get(&(project_id.to_string(), key.to_string())).cloned())
    }

    async fn set_state_json(
        &self,
        project_id: &str,
        key: &str,
        value: Value,
    ) -> Result<(), TypesError> {
        self.keys_written.lock().unwrap().push((project_id.to_string(), key.to_string()));
        self.values.lock().unwrap().insert((project_id.to_string(), key.to_string()), value);
        Ok(())
    }

    async fn get(&self, project_id: &str, key: &str) -> Result<Option<Vec<u8>>, TypesError> {
        Ok(self
            .values
            .lock()
            .unwrap()
            .get(&(project_id.to_string(), key.to_string()))
            .map(|value| value.to_string().into_bytes()))
    }

    async fn set(&self, project_id: &str, key: &str, value: &[u8]) -> Result<(), TypesError> {
        let parsed = serde_json::from_slice(value).unwrap_or(Value::Null);
        self.values.lock().unwrap().insert((project_id.to_string(), key.to_string()), parsed);
        Ok(())
    }

    async fn get_traces_for_sop(
        &self,
        _project_id: &str,
        _sop_id: &str,
    ) -> Result<Vec<(String, String, String, i64, i64)>, TypesError> {
        Ok(Vec::new())
    }
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn wasm(name: &str, tool_id: &str, fuel: u64) -> SOPNodeConfig {
    SOPNodeConfig {
        name: name.to_string(),
        kind: NodeKind::Wasm {
            tool_id: tool_id.to_string(),
            fuel_limit: fuel,
            args: Vec::new(),
        },
    }
}

fn chain() -> SOPGraphConfig {
    SOPGraphConfig {
        nodes: vec![
            wasm("fetch", "web_fetch", 1000),
            wasm("process", "transform", 1000),
            wasm("sink", "store", 1000),
        ],
        edges: vec![(0, 1), (1, 2)],
    }
}

fn single_node() -> SOPGraphConfig {
    SOPGraphConfig {
        nodes: vec![wasm("only", "do_work", 1000)],
        edges: Vec::new(),
    }
}

fn failure_report(node: &str, output: &str) -> ReflectionReport {
    ReflectionReport {
        original_sop_id: "sop-1".to_string(),
        deviation_score: 0.5,
        suggested_improvements: Vec::new(),
        improvement_signals: Vec::new(),
        evolved_sop_structure: None,
        records: vec![RecordedNode {
            node: node.to_string(),
            status: "failed".to_string(),
            output: output.to_string(),
        }],
    }
}

fn sample_evidence() -> FailureEvidence {
    FailureEvidence {
        node_name: "process".to_string(),
        category: FailureCategory::Timeout,
        occurrence_count: 6,
        last_seen: 1_700_000_000,
        sample_errors: vec!["timed out".to_string()],
    }
}

fn sample_candidate() -> MutationCandidate {
    MutationCandidate::new(
        "proj-a",
        "sop-1",
        "graph-hash",
        sample_evidence(),
        vec![EvolutionOp::AdjustFuel {
            node_name: "process".to_string(),
            delta: 100,
        }],
        "reduce timeout failures",
    )
}

// ---------------------------------------------------------------------------
// FailurePatternLibrary: scoping + persistence
// ---------------------------------------------------------------------------

#[test]
fn test_failure_library_scopes_isolate_counts() {
    let mut lib = FailurePatternLibrary::new();
    let scope_a = FailureScope::new("proj-a", "sop-1");
    let scope_b = FailureScope::new("proj-b", "sop-1");
    let scope_other_sop = FailureScope::new("proj-a", "sop-2");

    lib.record_failure_scoped(&scope_a, "node1", FailureCategory::Timeout, "timed out");
    lib.record_failure_scoped(
        &scope_a,
        "node1",
        FailureCategory::Timeout,
        "timed out again",
    );

    assert_eq!(lib.get_node_patterns_scoped(&scope_a, "node1").len(), 1);
    assert_eq!(
        lib.get_node_patterns_scoped(&scope_a, "node1")[0].occurrence_count,
        2
    );
    assert_eq!(
        lib.most_common_failure_scoped(&scope_a, "node1"),
        Some(FailureCategory::Timeout)
    );
    assert_eq!(lib.get_hotspots_scoped(&scope_a).len(), 1);

    assert!(lib.get_node_patterns_scoped(&scope_b, "node1").is_empty());
    assert!(lib.most_common_failure_scoped(&scope_b, "node1").is_none());
    assert!(lib.get_node_patterns_scoped(&scope_other_sop, "node1").is_empty());
    // 旧无作用域 API 落在默认作用域，不与显式作用域混用
    assert!(lib.get_node_patterns("node1").is_empty());
    assert_eq!(lib.scope_count(), 1);

    lib.record_failure("node1", FailureCategory::LogicError, "legacy");
    assert_eq!(lib.get_node_patterns("node1").len(), 1);
    assert_eq!(lib.scope_count(), 2);
    assert_eq!(
        lib.get_node_patterns_scoped(&scope_a, "node1")[0].category,
        FailureCategory::Timeout
    );
}

#[tokio::test]
async fn test_failure_library_persists_scope_and_restores_after_restart() {
    let store = MockStateStore::default();
    let scope = FailureScope::new("proj-a", "sop-1");
    let mut lib = FailurePatternLibrary::new();
    lib.record_failure_scoped(&scope, "node1", FailureCategory::Timeout, "timed out");
    lib.record_failure_scoped(&scope, "node1", FailureCategory::Timeout, "timed out again");
    lib.record_failure_scoped(&scope, "node2", FailureCategory::ToolError, "tool error");
    lib.save_scope(&store, &scope).await.unwrap();

    let keys = store.keys_written.lock().unwrap().clone();
    assert_eq!(
        keys,
        vec![(
            "proj-a".to_string(),
            "sop_mutation:failure_patterns:sop-1".to_string()
        )]
    );

    // 模拟重启：新的空库从 StateStore 恢复
    let mut restored = FailurePatternLibrary::new();
    let restored_count = restored.load_scope(&store, &scope).await.unwrap();
    assert_eq!(restored_count, 2);
    let node1 = restored.get_node_patterns_scoped(&scope, "node1");
    assert_eq!(node1.len(), 1);
    assert_eq!(node1[0].occurrence_count, 2);
    assert_eq!(
        restored.most_common_failure_scoped(&scope, "node1"),
        Some(FailureCategory::Timeout)
    );
    assert_eq!(restored.get_hotspots_scoped(&scope).len(), 2);

    let other_project = FailureScope::new("proj-b", "sop-1");
    assert_eq!(
        restored.load_scope(&store, &other_project).await.unwrap(),
        0
    );
    assert!(restored.get_node_patterns_scoped(&other_project, "node1").is_empty());
}

// ---------------------------------------------------------------------------
// Candidate generation: scope isolation + evidence
// ---------------------------------------------------------------------------

#[test]
fn test_generate_candidates_is_scoped_and_carries_evidence() {
    let lib = Arc::new(RwLock::new(FailurePatternLibrary::new()));
    let scope = FailureScope::new("proj-a", "sop-1");
    let other_sop = FailureScope::new("proj-a", "sop-2");
    {
        let mut guard = lib.write();
        for _ in 0..6 {
            guard.record_failure_scoped(&scope, "process", FailureCategory::Timeout, "timed out");
        }
        for _ in 0..6 {
            guard.record_failure_scoped(
                &other_sop,
                "process",
                FailureCategory::Timeout,
                "timed out",
            );
        }
    }
    let evolver = FailurePatternEvolver::new(lib);
    let report = failure_report("process", "operation timed out");

    let candidates = evolver.generate_candidates(&scope, &report, "graph-hash-1");
    assert_eq!(candidates.len(), 1);
    let candidate = &candidates[0];
    assert_eq!(candidate.project_id, "proj-a");
    assert_eq!(candidate.sop_id, "sop-1");
    assert_eq!(candidate.base_graph_hash, "graph-hash-1");
    assert_eq!(candidate.evidence.node_name, "process");
    assert_eq!(candidate.evidence.category, FailureCategory::Timeout);
    assert_eq!(candidate.evidence.occurrence_count, 6);
    assert_eq!(
        candidate.evidence.sample_errors,
        vec!["operation timed out".to_string()]
    );
    assert_eq!(candidate.risk, MutationRisk::Low);
    assert_eq!(candidate.state, CandidateState::Candidate);
    assert_eq!(
        candidate.ops,
        vec![
            EvolutionOp::AdjustFuel {
                node_name: "process".to_string(),
                delta: 5000,
            },
            EvolutionOp::AddRetry {
                node_name: "process".to_string(),
                max_retries: 3,
            },
        ]
    );

    // 同一 SOP 在另一个项目下没有统计 → 不会继承失败模式
    let other_project = FailureScope::new("proj-b", "sop-1");
    assert!(evolver.generate_candidates(&other_project, &report, "graph-hash-1").is_empty());
    // 同一项目下另一个 SOP 只读取自己的统计
    let other_scope_candidates = evolver.generate_candidates(&other_sop, &report, "graph-hash-1");
    assert_eq!(other_scope_candidates.len(), 1);
    assert_eq!(other_scope_candidates[0].sop_id, "sop-2");
    assert_eq!(other_scope_candidates[0].evidence.occurrence_count, 6);
}

// ---------------------------------------------------------------------------
// Structural gate
// ---------------------------------------------------------------------------

#[test]
fn test_gate_accepts_valid_adjust_fuel_and_retry() {
    let ops = vec![
        EvolutionOp::AdjustFuel {
            node_name: "process".to_string(),
            delta: 500,
        },
        EvolutionOp::AddRetry {
            node_name: "process".to_string(),
            max_retries: 3,
        },
    ];
    assert_eq!(validate_structure(&chain(), &ops), Ok(()));
}

#[test]
fn test_gate_rejects_empty_ops() {
    assert_eq!(
        validate_structure(&chain(), &[]),
        Err(GateRejection::EmptyOps)
    );
}

#[test]
fn test_gate_rejects_unknown_node_and_type_mismatch() {
    let config = chain();
    let missing = [EvolutionOp::AdjustFuel {
        node_name: "nope".to_string(),
        delta: 1,
    }];
    assert_eq!(
        validate_structure(&config, &missing),
        Err(GateRejection::NodeNotFound {
            node_name: "nope".to_string()
        })
    );

    let retry_config = SOPGraphConfig {
        nodes: vec![
            SOPNodeConfig {
                name: "wrapped".to_string(),
                kind: NodeKind::Retry {
                    child: Box::new(NodeKind::Wasm {
                        tool_id: "work".to_string(),
                        fuel_limit: 1000,
                        args: Vec::new(),
                    }),
                    max_retries: 2,
                },
            },
            wasm("sink", "store", 1000),
        ],
        edges: vec![(0, 1)],
    };
    let fuel_on_retry = [EvolutionOp::AdjustFuel {
        node_name: "wrapped".to_string(),
        delta: 10,
    }];
    assert_eq!(
        validate_structure(&retry_config, &fuel_on_retry),
        Err(GateRejection::NodeTypeMismatch {
            node_name: "wrapped".to_string()
        })
    );
}

#[test]
fn test_gate_rejects_fuel_out_of_bounds() {
    let config = chain();
    let negative = [EvolutionOp::AdjustFuel {
        node_name: "process".to_string(),
        delta: -1001,
    }];
    assert!(matches!(
        validate_structure(&config, &negative),
        Err(GateRejection::FuelOutOfBounds { .. })
    ));
    let too_high = [EvolutionOp::AdjustFuel {
        node_name: "process".to_string(),
        delta: MAX_FUEL_LIMIT as i64,
    }];
    assert!(matches!(
        validate_structure(&config, &too_high),
        Err(GateRejection::FuelOutOfBounds { .. })
    ));
    let zero = [EvolutionOp::AdjustFuel {
        node_name: "process".to_string(),
        delta: -1000,
    }];
    assert_eq!(validate_structure(&config, &zero), Ok(()));
}

#[test]
fn test_gate_rejects_retry_bounds_and_duplicate_wrappers() {
    let config = chain();
    for max_retries in [0, MAX_RETRIES_LIMIT + 1] {
        let ops = [EvolutionOp::AddRetry {
            node_name: "process".to_string(),
            max_retries,
        }];
        assert_eq!(
            validate_structure(&config, &ops),
            Err(GateRejection::RetryCountOutOfBounds {
                node_name: "process".to_string(),
                max_retries,
            })
        );
    }

    let wrapped_config = SOPGraphConfig {
        nodes: vec![
            SOPNodeConfig {
                name: "process_retry".to_string(),
                kind: NodeKind::Retry {
                    child: Box::new(NodeKind::Wasm {
                        tool_id: "transform".to_string(),
                        fuel_limit: 1000,
                        args: Vec::new(),
                    }),
                    max_retries: 2,
                },
            },
            wasm("sink", "store", 1000),
        ],
        edges: vec![(0, 1)],
    };
    let wrap_again = [EvolutionOp::AddRetry {
        node_name: "process_retry".to_string(),
        max_retries: 1,
    }];
    assert_eq!(
        validate_structure(&wrapped_config, &wrap_again),
        Err(GateRejection::DuplicateRetryWrapper {
            node_name: "process_retry".to_string()
        })
    );

    // 包装后的名字冲突：已有 process_retry 节点时禁止再包装 process
    let collision_config = SOPGraphConfig {
        nodes: vec![
            wasm("process", "transform", 1000),
            wasm("process_retry", "other", 1000),
            wasm("sink", "store", 1000),
        ],
        edges: vec![(0, 1), (1, 2)],
    };
    let wrap_collision = [EvolutionOp::AddRetry {
        node_name: "process".to_string(),
        max_retries: 1,
    }];
    assert_eq!(
        validate_structure(&collision_config, &wrap_collision),
        Err(GateRejection::DuplicateNodeName {
            node_name: "process_retry".to_string()
        })
    );

    // 同批两次包裹同一节点：第二次因节点已改名而失败
    let double_wrap = [
        EvolutionOp::AddRetry {
            node_name: "process".to_string(),
            max_retries: 1,
        },
        EvolutionOp::AddRetry {
            node_name: "process".to_string(),
            max_retries: 1,
        },
    ];
    assert_eq!(
        validate_structure(&config, &double_wrap),
        Err(GateRejection::NodeNotFound {
            node_name: "process".to_string()
        })
    );
}

#[test]
fn test_gate_rejects_placeholder_tool_and_guessed_anchor() {
    let config = chain();
    let placeholder = [EvolutionOp::InsertNode {
        after_node: "fetch".to_string(),
        new_name: "verify".to_string(),
        tool_id: "generic_processor".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &placeholder),
        Err(GateRejection::PlaceholderTool {
            tool_id: "generic_processor".to_string()
        })
    );
    let blank_tool = [EvolutionOp::InsertNode {
        after_node: "fetch".to_string(),
        new_name: "verify".to_string(),
        tool_id: "   ".to_string(),
    }];
    assert!(matches!(
        validate_structure(&config, &blank_tool),
        Err(GateRejection::PlaceholderTool { .. })
    ));
    let guessed_anchor = [EvolutionOp::InsertNode {
        after_node: "start".to_string(),
        new_name: "verify".to_string(),
        tool_id: "type_check".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &guessed_anchor),
        Err(GateRejection::InvalidInsertAnchor {
            after_node: "start".to_string()
        })
    );
}

#[test]
fn test_gate_rejects_duplicate_names_and_accepts_valid_insert() {
    let config = chain();
    let duplicate = [EvolutionOp::InsertNode {
        after_node: "fetch".to_string(),
        new_name: "process".to_string(),
        tool_id: "schema_check".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &duplicate),
        Err(GateRejection::DuplicateNodeName {
            node_name: "process".to_string()
        })
    );
    let valid = [EvolutionOp::InsertNode {
        after_node: "fetch".to_string(),
        new_name: "verify".to_string(),
        tool_id: "schema_check".to_string(),
    }];
    assert_eq!(validate_structure(&config, &valid), Ok(()));
    let blank_name = [EvolutionOp::InsertNode {
        after_node: "fetch".to_string(),
        new_name: " ".to_string(),
        tool_id: "schema_check".to_string(),
    }];
    assert!(matches!(
        validate_structure(&config, &blank_name),
        Err(GateRejection::InvalidNodeName { .. })
    ));
}

#[test]
fn test_gate_remove_node_boundaries() {
    let config = chain();
    let entry = [EvolutionOp::RemoveNode {
        node_name: "fetch".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &entry),
        Err(GateRejection::RemoveEntryNode {
            node_name: "fetch".to_string()
        })
    );
    let exit = [EvolutionOp::RemoveNode {
        node_name: "sink".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &exit),
        Err(GateRejection::RemoveExitNode {
            node_name: "sink".to_string()
        })
    );
    let middle = [EvolutionOp::RemoveNode {
        node_name: "process".to_string(),
    }];
    assert_eq!(validate_structure(&config, &middle), Ok(()));

    let only = [EvolutionOp::RemoveNode {
        node_name: "only".to_string(),
    }];
    assert_eq!(
        validate_structure(&single_node(), &only),
        Err(GateRejection::RemoveOnlyNode {
            node_name: "only".to_string()
        })
    );
}

#[test]
fn test_gate_swap_node_boundaries() {
    let config = chain();
    let same = [EvolutionOp::SwapNodes {
        node_a: "fetch".to_string(),
        node_b: "fetch".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &same),
        Err(GateRejection::SwapSameNode {
            node_name: "fetch".to_string()
        })
    );
    let non_adjacent = [EvolutionOp::SwapNodes {
        node_a: "fetch".to_string(),
        node_b: "sink".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &non_adjacent),
        Err(GateRejection::SwapNodesNotAdjacent {
            node_a: "fetch".to_string(),
            node_b: "sink".to_string()
        })
    );
    let adjacent = [EvolutionOp::SwapNodes {
        node_a: "fetch".to_string(),
        node_b: "process".to_string(),
    }];
    assert_eq!(validate_structure(&config, &adjacent), Ok(()));

    let mixed_config = SOPGraphConfig {
        nodes: vec![
            wasm("fetch", "web_fetch", 1000),
            SOPNodeConfig {
                name: "check".to_string(),
                kind: NodeKind::Test {
                    command: "cargo test".to_string(),
                    workdir: None,
                },
            },
        ],
        edges: vec![(0, 1)],
    };
    let incompatible = [EvolutionOp::SwapNodes {
        node_a: "fetch".to_string(),
        node_b: "check".to_string(),
    }];
    assert_eq!(
        validate_structure(&mixed_config, &incompatible),
        Err(GateRejection::SwapIncompatibleNodes {
            node_a: "fetch".to_string(),
            node_b: "check".to_string()
        })
    );
}

#[test]
fn test_gate_rejects_invalid_base_graph_invariants() {
    let op = [EvolutionOp::AdjustFuel {
        node_name: "a".to_string(),
        delta: 1,
    }];

    let cycle = SOPGraphConfig {
        nodes: vec![wasm("a", "tool_a", 100), wasm("b", "tool_b", 100)],
        edges: vec![(0, 1), (1, 0)],
    };
    assert_eq!(
        validate_structure(&cycle, &op),
        Err(GateRejection::CycleDetected)
    );

    let duplicate = SOPGraphConfig {
        nodes: vec![wasm("a", "tool_a", 100), wasm("a", "tool_b", 100)],
        edges: Vec::new(),
    };
    assert_eq!(
        validate_structure(&duplicate, &op),
        Err(GateRejection::DuplicateNodeName {
            node_name: "a".to_string()
        })
    );

    let bad_edge = SOPGraphConfig {
        nodes: vec![wasm("a", "tool_a", 100)],
        edges: vec![(0, 1)],
    };
    assert_eq!(
        validate_structure(&bad_edge, &op),
        Err(GateRejection::InvalidEdge {
            source: 0,
            target: 1
        })
    );

    assert_eq!(
        validate_structure(&SOPGraphConfig::default(), &op),
        Err(GateRejection::EmptyGraph)
    );
}

#[test]
fn test_gate_rejects_node_count_limit() {
    let mut nodes = Vec::with_capacity(MAX_NODE_COUNT);
    let mut edges = Vec::with_capacity(MAX_NODE_COUNT - 1);
    for i in 0..MAX_NODE_COUNT {
        nodes.push(wasm(&format!("n{i}"), "tool", 100));
        if i > 0 {
            edges.push((i - 1, i));
        }
    }
    let config = SOPGraphConfig { nodes, edges };
    let insert = [EvolutionOp::InsertNode {
        after_node: "n0".to_string(),
        new_name: "extra".to_string(),
        tool_id: "real_tool".to_string(),
    }];
    assert_eq!(
        validate_structure(&config, &insert),
        Err(GateRejection::NodeCountLimitExceeded {
            limit: MAX_NODE_COUNT
        })
    );
}

// ---------------------------------------------------------------------------
// Candidate types: risk, lifecycle, serialization, dedupe/hash
// ---------------------------------------------------------------------------

#[test]
fn test_mutation_risk_classification() {
    let low = [
        EvolutionOp::AdjustFuel {
            node_name: "n".to_string(),
            delta: 1,
        },
        EvolutionOp::AddRetry {
            node_name: "n".to_string(),
            max_retries: 1,
        },
    ];
    assert_eq!(MutationRisk::classify(&low), MutationRisk::Low);

    let high = [
        EvolutionOp::InsertNode {
            after_node: "a".to_string(),
            new_name: "b".to_string(),
            tool_id: "t".to_string(),
        },
        EvolutionOp::RemoveNode {
            node_name: "b".to_string(),
        },
        EvolutionOp::SwapNodes {
            node_a: "a".to_string(),
            node_b: "b".to_string(),
        },
    ];
    for op in high {
        assert_eq!(MutationRisk::classify(&[op]), MutationRisk::High);
    }
}

#[test]
fn test_candidate_state_machine_happy_path_and_terminal_lock() {
    let mut candidate = sample_candidate();
    assert_eq!(candidate.state, CandidateState::Candidate);
    assert_eq!(candidate.scope(), FailureScope::new("proj-a", "sop-1"));
    assert!(candidate.try_transition(CandidateState::Validated).is_ok());
    assert!(candidate.try_transition(CandidateState::PendingApproval).is_ok());
    assert!(candidate.try_transition(CandidateState::Approved).is_ok());
    assert!(candidate.try_transition(CandidateState::Applied).is_ok());
    assert!(candidate.try_transition(CandidateState::RolledBack).is_ok());
    assert!(candidate.state.is_terminal());

    let err = candidate.try_transition(CandidateState::Applied).unwrap_err();
    assert_eq!(
        err,
        InvalidCandidateTransition {
            from: CandidateState::RolledBack,
            to: CandidateState::Applied
        }
    );
    assert_eq!(candidate.state, CandidateState::RolledBack);
}

#[test]
fn test_candidate_state_rejects_illegal_transitions() {
    let mut candidate = sample_candidate();
    assert!(candidate.try_transition(CandidateState::Applied).is_err());
    assert_eq!(candidate.state, CandidateState::Candidate);
    // 同状态不构成合法转换
    assert!(candidate.try_transition(CandidateState::Candidate).is_err());
    assert!(candidate.try_transition(CandidateState::Rejected).is_ok());

    for next in [
        CandidateState::Candidate,
        CandidateState::Validated,
        CandidateState::Applied,
    ] {
        assert!(candidate.try_transition(next).is_err());
    }
    assert_eq!(candidate.state, CandidateState::Rejected);
    assert!(!CandidateState::Rejected.can_transition_to(CandidateState::Applied));
}

#[test]
fn test_candidate_state_low_risk_auto_approval_path() {
    let mut candidate = sample_candidate();
    candidate.try_transition(CandidateState::Validated).unwrap();
    candidate.try_transition(CandidateState::Approved).unwrap();
    candidate.try_transition(CandidateState::Applied).unwrap();
    assert_eq!(candidate.state, CandidateState::Applied);
}

#[test]
fn test_candidate_serde_roundtrip() {
    let candidate = sample_candidate();
    let json = serde_json::to_value(&candidate).unwrap();
    let restored: MutationCandidate = serde_json::from_value(json).unwrap();
    assert_eq!(restored, candidate);
}

#[test]
fn test_candidate_validate_structure_uses_config() {
    let candidate = MutationCandidate::new(
        "proj-a",
        "sop-1",
        "graph-hash",
        sample_evidence(),
        vec![EvolutionOp::InsertNode {
            after_node: "fetch".to_string(),
            new_name: "verify".to_string(),
            tool_id: "generic_processor".to_string(),
        }],
        "invalid insert",
    );
    assert_eq!(candidate.risk, MutationRisk::High);
    assert_eq!(
        candidate.validate_structure(&chain()),
        Err(GateRejection::PlaceholderTool {
            tool_id: "generic_processor".to_string()
        })
    );
}

#[test]
fn test_canonical_ops_key_is_order_independent() {
    let ops_a = vec![
        EvolutionOp::AdjustFuel {
            node_name: "n".to_string(),
            delta: 10,
        },
        EvolutionOp::AddRetry {
            node_name: "n".to_string(),
            max_retries: 2,
        },
    ];
    let ops_b = vec![ops_a[1].clone(), ops_a[0].clone()];
    assert_eq!(canonical_ops_key(&ops_a), canonical_ops_key(&ops_b));

    let swap_ab = [EvolutionOp::SwapNodes {
        node_a: "a".to_string(),
        node_b: "b".to_string(),
    }];
    let swap_ba = [EvolutionOp::SwapNodes {
        node_a: "b".to_string(),
        node_b: "a".to_string(),
    }];
    assert_eq!(canonical_ops_key(&swap_ab), canonical_ops_key(&swap_ba));

    assert_eq!(
        dedupe_key("sop-1", "hash", &ops_a),
        dedupe_key("sop-1", "hash", &ops_b)
    );
    assert_ne!(
        dedupe_key("sop-1", "hash", &ops_a),
        dedupe_key("sop-2", "hash", &ops_a)
    );
    assert_ne!(
        dedupe_key("sop-1", "hash-a", &ops_a),
        dedupe_key("sop-1", "hash-b", &ops_a)
    );
    assert_eq!(
        sample_candidate().dedupe_key(),
        dedupe_key(
            "sop-1",
            "graph-hash",
            &[EvolutionOp::AdjustFuel {
                node_name: "process".to_string(),
                delta: 100,
            }]
        )
    );
}

#[test]
fn test_graph_config_hash_is_deterministic_and_sensitive_to_changes() {
    let config = chain();
    let hash_a = graph_config_hash(&config).unwrap();
    let hash_b = graph_config_hash(&chain()).unwrap();
    assert_eq!(hash_a, hash_b);

    let mut changed_tool = chain();
    changed_tool.nodes[1] = wasm("process", "transform_v2", 1000);
    assert_ne!(graph_config_hash(&changed_tool).unwrap(), hash_a);

    let mut reordered_nodes = chain();
    reordered_nodes.nodes.swap(0, 1);
    assert_ne!(graph_config_hash(&reordered_nodes).unwrap(), hash_a);
}

#[test]
fn test_gate_rejection_reason_codes_are_stable() {
    assert_eq!(GateRejection::EmptyOps.reason_code(), "empty_ops");
    assert_eq!(GateRejection::CycleDetected.reason_code(), "cycle_detected");
    assert_eq!(
        GateRejection::PlaceholderTool {
            tool_id: "generic_processor".to_string()
        }
        .reason_code(),
        "placeholder_tool"
    );
}
