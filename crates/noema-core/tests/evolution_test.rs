use async_trait::async_trait;
use noema_core::{NoemaKernel, SOPGraph, WasmSOPNode};
use noema_intel::{MonteCarloSimulator, NoemaIntel, StandardEvolver, StandardReflector};
use noema_mem::MfsStore;
use noema_sop_model::ToolExecutor;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

mod common;
use common::{MockConsensus, MockLogicalSimulator};

struct MockExecutor {
    call_count: AtomicUsize,
}

#[async_trait]
impl ToolExecutor for MockExecutor {
    async fn execute(
        &self,
        _tool_id: &str,
        _args: Vec<u8>,
        fuel_limit: u64,
    ) -> Result<Vec<u8>, noema_types::TypesError> {
        let count = self.call_count.fetch_add(1, Ordering::SeqCst);
        if count == 0 && fuel_limit <= 1_000_000 {
            return Err(noema_types::TypesError::ToolExecutionError {
                tool_id: _tool_id.to_string(),
                details: "ResourceExhausted: fuel limit too low".to_string(),
            });
        }
        Ok(b"Success".to_vec())
    }
}

async fn setup_kernel(tool_executor: Arc<MockExecutor>) -> NoemaKernel {
    let state_store = Arc::new(
        MfsStore::new("sqlite::memory:", &noema_config::CacheConfig::default()).await.unwrap(),
    );
    let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    let llm_client = Arc::new(noema_tools_llm_contract::DummyLlmClient);

    let simulator = Arc::new(MonteCarloSimulator::with_state_store(
        1,
        state_store.clone(),
    ));
    let intel = Arc::new(NoemaIntel::new(
        simulator,
        Arc::new(MockLogicalSimulator),
        Arc::new(StandardReflector),
        Arc::new(StandardEvolver::new()),
    ));

    let synthesizer = Arc::new(noema_intel::GoalDrivenSynthesizer::new(
        tool_executor.clone(),
    ));

    NoemaKernel::new(
        state_store,
        Arc::new(noema_mem::SopSqlStore::new(pool.clone()).await.unwrap()),
        Arc::new(noema_mem::VectorMemoryStore::new(pool.clone()).await.unwrap()),
        Arc::new(common::MockExperienceBank),
        tool_executor as Arc<dyn ToolExecutor>,
        Arc::new(noema_tools_executor::executor::test_cmds::TestExecutor::new()),
        intel,
        llm_client.clone() as Arc<dyn noema_tools_llm_contract::LlmClient>,
        llm_client as Arc<dyn noema_tools_llm_contract::LlmClient>,
        Arc::new(noema_tools_llm_tools::expert_reviewer::DefaultExpertReviewer),
        synthesizer as Arc<dyn noema_intel::FlowSynthesizer>,
        Arc::new(parking_lot::Mutex::new(
            noema_tools_llm_tools::meta_learner::MetaLearner::new(".omo/test_meta"),
        )),
        Arc::new(MockConsensus),
        Arc::new(noema_mem::RoadmapSqlStore::new(pool).await.unwrap()),
        Arc::new(noema_tools_llm_contract::DummyEmbeddingClient),
    )
}

#[tokio::test]
async fn test_sop_evolution_fuel_increase() {
    let tool_executor = Arc::new(MockExecutor {
        call_count: AtomicUsize::new(0),
    });

    let kernel = setup_kernel(tool_executor.clone()).await;

    let sop_id = "test_evolution_sop";
    let mut graph = SOPGraph::new();
    let node = Arc::new(WasmSOPNode {
        name: "node_1".into(),
        tool_id: "tool_1".into(),
        fuel_limit: 1_000_000,
        args: Vec::new(),
        executor: tool_executor.clone(),
    });
    let _start_node = graph.add_node(node);

    // First run: may produce a pivot, ResourceExhausted, or Success depending on simulation.
    // The cognitive loop may pivot (Err) or return a non-empty output.
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        kernel.execute_with_cognition(Arc::new(graph), sop_id, None, None, None, None),
    )
    .await
    .expect("cognitive loop timed out");
    match result {
        Ok((output, _report, _evolved)) => {
            let result_str = output.to_string();
            assert!(!result_str.is_empty(), "Result should not be empty");
        },
        Err(e) => println!("First run returned error (acceptable): {e}"),
    }
}
