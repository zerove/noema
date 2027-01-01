use noema_core::NoemaKernel;
use noema_intel::{MonteCarloSimulator, NoemaIntel, StandardEvolver, StandardReflector};
use noema_mem::MfsStore;
use noema_sop_model::ToolExecutor;
use noema_tools_llm_contract::LlmClient;
use std::sync::Arc;

mod common;
use common::{MockConsensus, MockExperienceBank, MockLogicalSimulator};

// --- Mocks ---

struct MockLlmClient;
#[async_trait::async_trait]
impl LlmClient for MockLlmClient {
    async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
        if prompt.contains("critical_findings") || prompt.contains("Task: Identify") {
            return Ok(r#"{"critical_findings": [], "risk_score": 0.1, "suggested_refinement": "none", "should_proceed": true}"#.to_string());
        }
        Ok(r#"{"nodes": [{"name": "standard_node", "kind": {"Wasm": {"tool_id": "fast_tool", "fuel_limit": 1000000}}}], "edges": []}"#.to_string())
    }

    async fn chat(
        &self,
        _system: &str,
        user: &str,
        _stream: bool,
    ) -> Result<String, noema_types::TypesError> {
        if user.contains("Please review this proposal")
            || user.contains("Return a JSON object with fields 'approved'")
        {
            return Ok(r#"{"approved": true, "feedback": "Looks good"}"#.to_string());
        }
        Ok(r#"{"nodes": [{"name": "standard_node", "kind": {"Wasm": {"tool_id": "fast_tool", "fuel_limit": 1000000}}}], "edges": []}"#.to_string())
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

struct MockExecutor;
#[async_trait::async_trait]
impl ToolExecutor for MockExecutor {
    async fn execute(
        &self,
        _id: &str,
        _args: Vec<u8>,
        _fuel: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        Ok(b"success".to_vec())
    }
}

async fn setup_kernel(
    llm: Arc<dyn LlmClient>,
    synthesizer: Arc<dyn noema_intel::FlowSynthesizer>,
) -> NoemaKernel {
    let state_store = Arc::new(
        MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default()).await.unwrap(),
    );
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    let tool_exec = Arc::new(MockExecutor);

    let simulator = Arc::new(MonteCarloSimulator::new(10));
    let intel = Arc::new(NoemaIntel::new(
        simulator,
        Arc::new(MockLogicalSimulator),
        Arc::new(StandardReflector),
        Arc::new(StandardEvolver::new()),
    ));

    NoemaKernel::new(
        state_store,
        Arc::new(noema_mem::SopSqlStore::new(pool.clone()).await.unwrap()),
        Arc::new(noema_mem::VectorMemoryStore::new(pool.clone()).await.unwrap()),
        Arc::new(MockExperienceBank),
        tool_exec as Arc<dyn ToolExecutor>,
        Arc::new(noema_tools_executor::executor::test_cmds::TestExecutor::new()),
        intel,
        llm.clone() as Arc<dyn LlmClient>,
        llm as Arc<dyn LlmClient>,
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
        synthesizer,
        Arc::new(parking_lot::Mutex::new(
            noema_tools_llm_tools::meta_learner::MetaLearner::new(".omo/test_meta"),
        )),
        Arc::new(MockConsensus),
        Arc::new(noema_mem::RoadmapSqlStore::new(pool).await.unwrap()),
        Arc::new(noema_tools_llm_contract::DummyEmbeddingClient),
    )
}

#[tokio::test]
async fn test_dynamic_synthesis_execution() {
    let llm = Arc::new(MockLlmClient);
    let tool_exec = Arc::new(MockExecutor);
    let synthesizer = Arc::new(noema_intel::GoalDrivenSynthesizer::new(
        tool_exec.clone() as Arc<dyn ToolExecutor>
    ));

    let kernel = setup_kernel(
        llm as Arc<dyn LlmClient>,
        synthesizer as Arc<dyn noema_intel::FlowSynthesizer>,
    )
    .await;

    // Test a "fetch, process, store" goal which should synthesize a multi-node DAG
    let (result, report) = kernel
        .execute_goal(
            "fetch process store task",
            "dyn_sop_1",
            "default",
            None,
            None,
        )
        .await
        .unwrap();

    assert!(!result.to_string().is_empty());
    assert!(report.contains("Plan:"));
}
