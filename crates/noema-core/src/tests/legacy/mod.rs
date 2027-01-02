//! 其余 lib 级测试（非 DAG）。

#![allow(clippy::double_must_use)]
pub(crate) use crate::*;
pub(crate) use noema_sop_model::{NodeKind, NodeOutput, SOPGraphConfig, SOPNodeConfig};
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::atomic::{AtomicUsize, Ordering};
pub(crate) use tokio::sync::mpsc;

// ---------------------------------------------------------------------------
// 共享 mock
// ---------------------------------------------------------------------------

pub(crate) struct MockToolExecutor;
#[async_trait::async_trait]
impl ToolExecutor for MockToolExecutor {
    async fn execute(
        &self,
        _tool_id: &str,
        _args: Vec<u8>,
        _fuel_limit: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        Ok(b"mock".to_vec())
    }
}

/// 总是执行失败的工具执行器。
///
/// 用途：让**真实** `StandardReflector` 有真实失败可观察。
/// `MockToolExecutor` 永远返回 `Ok("mock")`，trace 里不会出现错误，
/// 因此用真实反思器验证 pivot 链路时必须换成会失败的那个。
///
/// 注意：触发偏差的不是 `reflect.rs:730-736` 那个「trace 含 Error 就 0.8」
/// 的兜底（实测该分支不生效，见 `test_all_pivoted_with_real_reflector_is_error`
/// 的注释），而是同一个 `else` 臂里的 **0.1**。
pub(crate) struct FailingToolExecutor;

#[async_trait::async_trait]
impl noema_sop_model::ToolExecutor for FailingToolExecutor {
    async fn execute(
        &self,
        _tool_id: &str,
        _args: Vec<u8>,
        _fuel_limit: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        Err(noema_types::TypesError::NodeExecutionError(
            "mock tool failure for real-reflector pivot test".into(),
        ))
    }
}

pub(crate) struct MockTestExecutor;
#[async_trait::async_trait]
impl noema_sop_model::TestExecutor for MockTestExecutor {
    async fn run_test(
        &self,
        _command: &str,
        _workdir: Option<&str>,
    ) -> Result<noema_sop_model::TestResult, noema_types::TypesError> {
        Ok(noema_sop_model::TestResult {
            success: true,
            stdout: "Mock Success".into(),
            stderr: "".into(),
            exit_code: 0,
            duration_ms: 10,
            error_summary: None,
        })
    }
}

pub(crate) struct MockConsensus;
#[async_trait::async_trait]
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

pub(crate) struct CountingLogicalSimulator {
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl noema_intel::simulation::LogicalSimulator for CountingLogicalSimulator {
    async fn simulate_logic(
        &self,
        _graph: Arc<SOPGraph>,
        _context: &ExecutionContext,
        _sop_id: &str,
        _goal_text: Option<&str>,
    ) -> Result<noema_intel::simulation::LogicalSimulationResult, noema_types::IntelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(noema_intel::simulation::LogicalSimulationResult {
            is_valid: true,
            flaws: vec![],
            predicted_path: vec!["mock".to_string()],
            confidence: 1.0,
        })
    }
}

pub(crate) struct MockLogicalSimulator;
#[async_trait::async_trait]
impl noema_intel::simulation::LogicalSimulator for MockLogicalSimulator {
    async fn simulate_logic(
        &self,
        _graph: Arc<SOPGraph>,
        _context: &ExecutionContext,
        _sop_id: &str,
        _goal_text: Option<&str>,
    ) -> Result<noema_intel::simulation::LogicalSimulationResult, noema_types::IntelError> {
        Ok(noema_intel::simulation::LogicalSimulationResult {
            is_valid: true,
            flaws: vec![],
            predicted_path: vec!["mock".to_string()],
            confidence: 1.0,
        })
    }
}

pub(crate) struct MockReflector;
#[async_trait::async_trait]
impl noema_intel::reflect::Reflector for MockReflector {
    async fn reflect(
        &self,
        _trace: &str,
        _predicted: &noema_intel::SimulationResult,
        _experiences: Option<&[noema_types::experience::ExperienceTuple]>,
    ) -> Result<noema_intel::reflect::ReflectionReport, noema_types::IntelError> {
        Ok(noema_intel::reflect::ReflectionReport {
            original_sop_id: "mock".into(),
            deviation_score: 0.0,
            suggested_improvements: vec![],
            improvement_signals: vec![],
            evolved_sop_structure: None,
            records: vec![],
        })
    }
}

pub(crate) struct MockEvolver;
#[async_trait::async_trait]
impl noema_intel::reflect::SOPEvolver for MockEvolver {
    async fn evolve(
        &self,
        graph: Arc<SOPGraph>,
        _report: &noema_intel::reflect::ReflectionReport,
        _prediction: &noema_intel::SimulationResult,
        _insights: Option<&str>,
    ) -> Result<Arc<SOPGraph>, noema_types::IntelError> {
        Ok(graph)
    }
}

pub(crate) struct MockExperienceBank;
#[async_trait::async_trait]
impl noema_types::experience::ExperienceBank for MockExperienceBank {
    async fn record(
        &self,
        _exp: noema_types::experience::ExperienceTuple,
    ) -> Result<(), noema_types::TypesError> {
        Ok(())
    }
    async fn query_similar(
        &self,
        _query: noema_types::experience::ExperienceQuery,
    ) -> Result<Vec<noema_types::experience::ExperienceTuple>, noema_types::TypesError> {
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

/// 使用 mock 依赖构建测试用 `Executor`。
pub(crate) fn build_executor() -> Executor {
    let llm: Arc<dyn noema_llm_traits::LlmClient> =
        Arc::new(noema_tools_llm_contract::DummyLlmClient);
    let knowledge = Arc::new(noema_knowledge::AssetManager::new(
        std::path::PathBuf::from(".omo/test_knowledge"),
    ));
    Executor::new(
        Arc::new(MockTestExecutor),
        Arc::new(crate::intervention_manager::InterventionManager::new()),
        Arc::new(crate::internalization_manager::InternalizationManager::new(
            llm, knowledge,
        )),
        None,
    )
}

pub(crate) fn make_sop_graph(config: &SOPGraphConfig) -> Arc<SOPGraph> {
    SOPGraph::from_config(
        config,
        Arc::new(MockToolExecutor),
        Arc::new(MockTestExecutor),
    )
    .expect("graph from config")
}

mod core;
mod critique;
mod failure;
mod regression;
mod wiring;

pub(crate) use self::failure::*;
pub(crate) use self::regression::*;
pub(crate) use crate::strategic_manager::StrategicManager;
pub(crate) use noema_config::CognitiveLoopConfig;
