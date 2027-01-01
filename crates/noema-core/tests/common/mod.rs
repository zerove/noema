//! Shared test helpers for noema-core integration tests.
//!
//! Provides mock implementations and a builder for constructing a test
//! `NoemaKernel` without duplicating boilerplate across test files.

// 本模块被 12 个集成测试各自 `mod common;` 引入，每个测试只用到其中一部分
// 夹具，未使用的成员按文件维度被判为死代码。夹具集成本就是共享的，
// 因此在模块层级豁免，而不是给每个成员单独标注。
#![allow(dead_code)]

use async_trait::async_trait;
use noema_core::{Consensus, SOPGraph, WasmSOPNode};
use noema_intel::simulation::LogicalSimulationResult;
use noema_intel::simulation::LogicalSimulator;
use noema_intel::{ReflectionReport, SimulationResult};
use noema_sop_model::{ExecutionContext, ToolExecutor};
use noema_types::{experience::ExperienceTuple, WorkMode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Mock Consensus
// ---------------------------------------------------------------------------

/// Mock Consensus.
pub struct MockConsensus;

#[async_trait]
impl Consensus for MockConsensus {
    async fn is_leader(&self) -> bool {
        true
    }
    async fn get_leader(&self) -> String {
        "mock-leader".into()
    }
    async fn propose(
        &self,
        _key: &str,
        _value: serde_json::Value,
    ) -> Result<(), noema_types::TypesError> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Mock LogicalSimulator
// ---------------------------------------------------------------------------

/// Mock Logical Simulator.
pub struct MockLogicalSimulator;

#[async_trait]
impl LogicalSimulator for MockLogicalSimulator {
    async fn simulate_logic(
        &self,
        _graph: Arc<SOPGraph>,
        _context: &ExecutionContext,
        _sop_id: &str,
        _goal_text: Option<&str>,
    ) -> Result<LogicalSimulationResult, noema_types::IntelError> {
        Ok(LogicalSimulationResult {
            is_valid: true,
            flaws: vec![],
            predicted_path: vec!["mock".to_string()],
            confidence: 1.0,
        })
    }
}

// ---------------------------------------------------------------------------
// Mock Reflector
// ---------------------------------------------------------------------------

/// Mock Reflector.
pub struct MockReflector;

#[async_trait]
impl noema_intel::reflect::Reflector for MockReflector {
    async fn reflect(
        &self,
        _trace: &str,
        _predicted: &SimulationResult,
        _experiences: Option<&[ExperienceTuple]>,
    ) -> Result<ReflectionReport, noema_types::IntelError> {
        Ok(ReflectionReport {
            original_sop_id: "mock".into(),
            deviation_score: 0.0,
            suggested_improvements: vec![],
            improvement_signals: vec![],
            evolved_sop_structure: None,
            records: vec![],
        })
    }
}

// ---------------------------------------------------------------------------
// Mock SOPEvolver
// ---------------------------------------------------------------------------

/// Mock Evolver.
pub struct MockEvolver;

#[async_trait]
impl noema_intel::reflect::SOPEvolver for MockEvolver {
    async fn evolve(
        &self,
        graph: Arc<SOPGraph>,
        _report: &ReflectionReport,
        _prediction: &SimulationResult,
        _insights: Option<&str>,
    ) -> Result<Arc<SOPGraph>, noema_types::IntelError> {
        Ok(graph)
    }
}

// ---------------------------------------------------------------------------
// Mock ExperienceBank
// ---------------------------------------------------------------------------

/// Mock Experience Bank.
pub struct MockExperienceBank;

#[async_trait]
impl noema_types::experience::ExperienceBank for MockExperienceBank {
    async fn record(&self, _exp: ExperienceTuple) -> Result<(), noema_types::TypesError> {
        Ok(())
    }
    async fn query_similar(
        &self,
        _query: noema_types::experience::ExperienceQuery,
    ) -> Result<Vec<ExperienceTuple>, noema_types::TypesError> {
        Ok(vec![])
    }

    async fn export_version_vector(
        &self,
    ) -> Result<noema_types::experience::ExperienceDigest, noema_types::TypesError> {
        Err(noema_types::TypesError::ExperienceError(
            "mock experience bank: export_version_vector not supported".into(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Mock FlowSynthesizer — returns a single-node graph
// ---------------------------------------------------------------------------

/// Mock Synthesizer.
pub struct MockSynthesizer;

#[async_trait]
impl noema_intel::FlowSynthesizer for MockSynthesizer {
    async fn synthesize(
        &self,
        _goal: &str,
        _context: &ExecutionContext,
        _project_id: &str,
        _mode: WorkMode,
        _insights: Option<&str>,
    ) -> Result<noema_intel::SynthesisResult, noema_types::IntelError> {
        let mut graph = SOPGraph::new();
        let start_node = graph.add_node(Arc::new(WasmSOPNode {
            name: "mock_node".into(),
            tool_id: "mock_tool".into(),
            fuel_limit: 1_000_000,
            executor: Arc::new(MockExecutor::new()),
            args: Vec::new(),
        }));
        Ok(noema_intel::SynthesisResult {
            graph: Arc::new(graph),
            start_node,
            plan_description: "mock plan".into(),
        })
    }
}

/// Mock Executor.
pub struct MockExecutor {
    pub call_count: AtomicUsize,
}

impl MockExecutor {
    /// Create a fresh in-memory test fixture for noema-core integration tests.
    pub fn new() -> Self {
        Self {
            call_count: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl ToolExecutor for MockExecutor {
    async fn execute(
        &self,
        tool_id: &str,
        _args: Vec<u8>,
        _fuel_limit: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        Ok(format!("executed:{}", tool_id).into_bytes())
    }
}
