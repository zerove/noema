# 旧 facade 路径使用基线（2026-12-31）

- 口径：统计 `crates/**/*.rs` 中 `sisyphus_types::` / `sisyphus_tools_llm::` 引用，排除 `sisyphus-types` 与 `sisyphus-tools-llm` 自身（兼容门面）。
- 命中总行数：722

## 按 crate 排序

- sisyphus-core: 207
- sisyphus-intel: 136
- sisyphus-bridge: 86
- sisyphus-mem: 81
- sisyphus-tools-agent: 43
- sisyphus-tests: 36
- sisyphus-tools-executor: 23
- sisyphus-tools-openai: 16
- sisyphus-config: 16
- sisyphus-sandbox: 14
- sisyphus-tools-llm-dynamic: 14
- sisyphus-tools-llm-tools: 11
- sisyphus-roadmap: 9
- sisyphus-tools-llm-contract: 7
- sisyphus-tools-core: 5
- sisyphus-benchmark: 5
- sisyphus-tools-system: 4
- sisyphus-tools-developer: 2
- sisyphus-sandboxd: 2
- sisyphus-tools-mcp: 1
- sisyphus-sop-model: 1
- sisyphus-tools-session: 1
- sisyphus-cli: 1
- sisyphus-tools-http: 1

## 分批迁移建议（不改语义，先收口新增）

1. **先立规则**：新增代码禁止再引入 `sisyphus_tools_llm::` facade（已有子 crate）；`sisyphus_types::` 仅允许过渡白名单。
2. **批次 A（低风险）**：`sisyphus-tools-*`/`sisyphus-mem`/`sisyphus-roadmap`/`sisyphus-knowledge` 中已存在明确子 crate 对应的符号（graph/node/execution/tool_spec/time/dirs/atomic_write/llm traits）。
3. **批次 B（中风险）**：`sisyphus-core`/`sisyphus-bridge`/`sisyphus-cli`，按模块逐文件迁移，避免一次性大改。
4. **批次 C（收尾）**：清理剩余 `types.rs` 聚合导出依赖，评估哪些保留为稳定 facade。

## 明细（前 120 条）

- `crates/sisyphus-tools-core/src/hook_tests.rs:2` use sisyphus_types::TriggerDef;
- `crates/sisyphus-tools-core/src/lib.rs:2` pub use sisyphus_types::{ToolError, ToolResult};
- `crates/sisyphus-tools-core/src/lib.rs:52` let via_types: sisyphus_types::ToolError = via_core;
- `crates/sisyphus-tools-core/src/lib.rs:56` fn takes_types_result(_: sisyphus_types::ToolResult<u8>) {}
- `crates/sisyphus-tools-core/src/hook.rs:130` triggers: &[sisyphus_types::TriggerDef],
- `crates/sisyphus-tests/tests/jcode_evolution_test.rs:6` use sisyphus_types::TypesError;
- `crates/sisyphus-tests/tests/jcode_evolution_test.rs:12` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/jcode_evolution_test.rs:23` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/isolation_test.rs:9` use sisyphus_types::TypesError;
- `crates/sisyphus-tests/tests/isolation_test.rs:27` ) -> Result<(), sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/cross_project_sharing.rs:12` use sisyphus_types::experience::{ExperienceBank, ExperienceQuery, ExperienceTuple};
- `crates/sisyphus-tests/tests/cross_project_sharing.rs:13` use sisyphus_types::TypesError;
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:24` use sisyphus_types::experience::{
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:27` use sisyphus_types::WorkMode;
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:38` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:52` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:88` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:103` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:138` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:203` ) -> Result<(), sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:216` async fn record(&self, _exp: ExperienceTuple) -> Result<(), sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:222` ) -> Result<Vec<ExperienceTuple>, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/single_node_full_stack.rs:225` async fn export_version_vector(&self) -> Result<ExperienceDigest, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/e2e_self_evolution.rs:22` use sisyphus_types::errors::TypesError;
- `crates/sisyphus-tests/tests/e2e_self_evolution.rs:23` use sisyphus_types::tools::ToolSpec;
- `crates/sisyphus-tests/tests/e2e_self_evolution.rs:39` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/e2e_self_evolution.rs:54` async fn generate(&self, _prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tests/tests/self_prog_retry_test.rs:29` use sisyphus_types::errors::TypesError;
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:20` use sisyphus_types::{experience::ExperienceBank, experience::ExperienceTuple, TypesError};
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:56` impl sisyphus_types::experience::ExperienceBank for MockExperienceBank {
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:62` _query: sisyphus_types::experience::ExperienceQuery,
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:69` ) -> Result<sisyphus_types::experience::ExperienceDigest, TypesError> {
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:109` let experience_bank: Arc<dyn sisyphus_types::experience::ExperienceBank> =
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:640` .record(sisyphus_types::experience::ExperienceTuple {
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:660` .record(sisyphus_types::experience::ExperienceTuple {
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:679` let query_a = sisyphus_types::experience::ExperienceQuery {
- `crates/sisyphus-tests/tests/cross_project_isolation.rs:697` let query_b = sisyphus_types::experience::ExperienceQuery {
- `crates/sisyphus-tests/src/lib.rs:20` use sisyphus_types::{
- `crates/sisyphus-tests/src/lib.rs:47` ) -> Result<sisyphus_types::experience::ExperienceDigest, TypesError> {
- `crates/sisyphus-tests/src/lib.rs:156` ) -> Result<(), sisyphus_types::TypesError> {
- `crates/sisyphus-tests/src/lib.rs:577` let msg = sisyphus_types::AgentMessage {
- `crates/sisyphus-tools-agent/tests/agent_team_e2e.rs:20` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/tests/agent_team_e2e.rs:29` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/tests/agent_team_e2e.rs:55` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/tests/agent_team_e2e.rs:59` Err(sisyphus_types::TypesError::ToolExecutionError {
- `crates/sisyphus-tools-agent/tests/team_interrupt_resume_integration.rs:40` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/jcode_executor.rs:3` use sisyphus_types::TypesError;
- `crates/sisyphus-tools-agent/src/workspace_manager.rs:6` use sisyphus_types::TypesError;
- `crates/sisyphus-tools-agent/src/skill_registry.rs:9` use sisyphus_types::TypesError;
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:519` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:528` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:549` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:558` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:559` Err(sisyphus_types::TypesError::LlmError(
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:864` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:873` "mock/fail" => Err(sisyphus_types::TypesError::InternalError(
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:877` "mock/permission_denied" => Err(sisyphus_types::TypesError::InternalError(
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:885` Err(sisyphus_types::TypesError::InternalError(
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:2031` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:2041` Err(sisyphus_types::TypesError::InternalError(
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:2063` async fn generate(&self, prompt: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:2073` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:2419` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/orchestrator_tests.rs:2442` Err(sisyphus_types::TypesError::InternalError(
- `crates/sisyphus-tools-agent/src/team/scoped_executor.rs:20` use sisyphus_types::TypesError;
- `crates/sisyphus-tools-agent/src/team/memory.rs:386` /// 适配 `sisyphus_types::experience::ExperienceBank` 的团队记忆。
- `crates/sisyphus-tools-agent/src/team/memory.rs:393` bank: Arc<dyn sisyphus_types::experience::ExperienceBank>,
- `crates/sisyphus-tools-agent/src/team/memory.rs:399` bank: Arc<dyn sisyphus_types::experience::ExperienceBank>,
- `crates/sisyphus-tools-agent/src/team/memory.rs:409` ) -> serde_json::Result<sisyphus_types::experience::ExperienceTuple> {
- `crates/sisyphus-tools-agent/src/team/memory.rs:411` Ok(sisyphus_types::experience::ExperienceTuple {
- `crates/sisyphus-tools-agent/src/team/memory.rs:432` ) -> sisyphus_types::experience::ExperienceQuery {
- `crates/sisyphus-tools-agent/src/team/memory.rs:434` sisyphus_types::experience::ExperienceQuery {
- `crates/sisyphus-tools-agent/src/team/memory.rs:647` tuples: Mutex<Vec<sisyphus_types::experience::ExperienceTuple>>,
- `crates/sisyphus-tools-agent/src/team/memory.rs:648` last_query: Mutex<Option<sisyphus_types::experience::ExperienceQuery>>,
- `crates/sisyphus-tools-agent/src/team/memory.rs:652` impl sisyphus_types::experience::ExperienceBank for FakeBank {
- `crates/sisyphus-tools-agent/src/team/memory.rs:655` exp: sisyphus_types::experience::ExperienceTuple,
- `crates/sisyphus-tools-agent/src/team/memory.rs:656` ) -> Result<(), sisyphus_types::TypesError> {
- `crates/sisyphus-tools-agent/src/team/memory.rs:663` query: sisyphus_types::experience::ExperienceQuery,
- `crates/sisyphus-tools-agent/src/team/memory.rs:664` ) -> Result<Vec<sisyphus_types::experience::ExperienceTuple>, sisyphus_types::TypesError>
- `crates/sisyphus-tools-agent/src/team/memory.rs:681` ) -> Result<sisyphus_types::experience::ExperienceDigest, sisyphus_types::TypesError>
- `crates/sisyphus-tools-agent/src/team/memory.rs:689` use sisyphus_types::experience::ExperienceBank as _;
- `crates/sisyphus-tools-agent/src/team/scheduler.rs:751` sisyphus_types::TypesError::InternalError(
- `crates/sisyphus-tools-agent/src/team/error.rs:49` impl From<sisyphus_types::TypesError> for TeamError {
- `crates/sisyphus-tools-agent/src/team/error.rs:50` fn from(e: sisyphus_types::TypesError) -> Self {
- `crates/sisyphus-tools-system/tests/agent_channel.rs:8` use sisyphus_types::AgentMessage;
- `crates/sisyphus-tools-system/src/lib.rs:2` pub use sisyphus_types::AgentChannel;
- `crates/sisyphus-tools-system/src/lib.rs:4` pub use sisyphus_types::AgentChannel;
- `crates/sisyphus-tools-system/src/system_executor.rs:6` use sisyphus_types::TypesError;
- `crates/sisyphus-tools-llm-tools/src/expert_reviewer.rs:6` //! [`ExpertReviewer`](sisyphus_types::ExpertReviewer) seam (ADR-014).
- `crates/sisyphus-tools-llm-tools/src/expert_reviewer.rs:16` use sisyphus_types::ExpertReviewer;
- `crates/sisyphus-tools-llm-tools/src/expert_reviewer.rs:102` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-llm-tools/src/expert_reviewer.rs:103` Err(sisyphus_types::TypesError::ToolExecutionError {
- `crates/sisyphus-tools-llm-tools/src/expert_reviewer.rs:108` async fn generate(&self, _p: &str) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-llm-tools/src/expert_reviewer.rs:109` Err(sisyphus_types::TypesError::ToolExecutionError {
- `crates/sisyphus-tools-llm-tools/src/lib.rs:5` pub use sisyphus_types::meta_learner::*;
- `crates/sisyphus-tools-llm-tools/src/lib.rs:7` pub use sisyphus_types::{MetaLearner, StrategyInsight, StrategyStats};
- `crates/sisyphus-tools-llm-tools/src/scribe.rs:44` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-llm-tools/src/scribe.rs:53` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-tools-llm-tools/src/librarian.rs:264` ) -> Result<String, sisyphus_types::TypesError> {
- `crates/sisyphus-benchmark/src/lib.rs:4` use sisyphus_types::BenchmarkRun;
- `crates/sisyphus-benchmark/src/lib.rs:5` use sisyphus_types::ToolResult;
- `crates/sisyphus-benchmark/src/lib.rs:176` std::fs::create_dir_all(&self.storage_path).map_err(sisyphus_types::ToolError::Io)?;
- `crates/sisyphus-benchmark/src/lib.rs:178` .map_err(|e| sisyphus_types::ToolError::Generic(e.to_string()))?;
- `crates/sisyphus-benchmark/src/lib.rs:180` .map_err(sisyphus_types::ToolError::Io)
- `crates/sisyphus-tools-mcp/src/custom_tool/loader.rs:2` use sisyphus_types::CustomToolDefinition;
- `crates/sisyphus-sop-model/src/node.rs:359` /// use sisyphus_types::{ExecutorRouter, ToolExecutor, TypesError};
- `crates/sisyphus-intel/benches/cognitive_benches.rs:20` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-intel/benches/cognitive_benches.rs:53` black_box(sisyphus_types::WorkMode::Standard),
- `crates/sisyphus-intel/benches/cognitive_benches.rs:68` black_box(sisyphus_types::WorkMode::Standard),
- `crates/sisyphus-intel/benches/cognitive_benches.rs:83` black_box(sisyphus_types::WorkMode::Standard),
- `crates/sisyphus-intel/tests/topological_evolver.rs:12` use sisyphus_types::types::EvolutionOp;
- `crates/sisyphus-intel/tests/topological_evolver.rs:28` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-intel/tests/evolution.rs:7` use sisyphus_types::{EvolutionOp, TypesError};
- `crates/sisyphus-intel/src/lib.rs:15` pub use sisyphus_types::errors::IntelError;
- `crates/sisyphus-intel/src/micro_reflector.rs:5` use sisyphus_types::TypesError;
- `crates/sisyphus-intel/src/topological_evolver.rs:7` use sisyphus_types::EvolutionOp;
- `crates/sisyphus-intel/src/topological_evolver.rs:258` ) -> Result<Arc<SOPGraph>, sisyphus_types::IntelError> {
- `crates/sisyphus-intel/src/topological_evolver.rs:321` ) -> Result<Vec<u8>, sisyphus_types::TypesError> {
- `crates/sisyphus-intel/src/failure_pattern_evolver.rs:7` use sisyphus_types::EvolutionOp;
- `crates/sisyphus-intel/src/mock.rs:3` use sisyphus_types::TypesError;

... 其余 602 条省略
