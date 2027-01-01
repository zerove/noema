# 旧 facade 路径使用基线（2026-12-31）

- 口径：统计 `crates/**/*.rs` 中 `noema_types::` / `noema_tools_llm::` 引用，排除 `noema-types` 与 `noema-tools-llm` 自身（兼容门面）。
- 命中总行数：722

## 按 crate 排序

- noema-core: 207
- noema-intel: 136
- noema-bridge: 86
- noema-mem: 81
- noema-tools-agent: 43
- noema-tests: 36
- noema-tools-executor: 23
- noema-tools-openai: 16
- noema-config: 16
- noema-sandbox: 14
- noema-tools-llm-dynamic: 14
- noema-tools-llm-tools: 11
- noema-roadmap: 9
- noema-tools-llm-contract: 7
- noema-tools-core: 5
- noema-benchmark: 5
- noema-tools-system: 4
- noema-tools-developer: 2
- noema-sandboxd: 2
- noema-tools-mcp: 1
- noema-sop-model: 1
- noema-tools-session: 1
- noema-cli: 1
- noema-tools-http: 1

## 分批迁移建议（不改语义，先收口新增）

1. **先立规则**：新增代码禁止再引入 `noema_tools_llm::` facade（已有子 crate）；`noema_types::` 仅允许过渡白名单。
2. **批次 A（低风险）**：`noema-tools-*`/`noema-mem`/`noema-roadmap`/`noema-knowledge` 中已存在明确子 crate 对应的符号（graph/node/execution/tool_spec/time/dirs/atomic_write/llm traits）。
3. **批次 B（中风险）**：`noema-core`/`noema-bridge`/`noema-cli`，按模块逐文件迁移，避免一次性大改。
4. **批次 C（收尾）**：清理剩余 `types.rs` 聚合导出依赖，评估哪些保留为稳定 facade。

## 明细（前 120 条）

- `crates/noema-tools-core/src/hook_tests.rs:2` use noema_types::TriggerDef;
- `crates/noema-tools-core/src/lib.rs:2` pub use noema_types::{ToolError, ToolResult};
- `crates/noema-tools-core/src/lib.rs:52` let via_types: noema_types::ToolError = via_core;
- `crates/noema-tools-core/src/lib.rs:56` fn takes_types_result(_: noema_types::ToolResult<u8>) {}
- `crates/noema-tools-core/src/hook.rs:130` triggers: &[noema_types::TriggerDef],
- `crates/noema-tests/tests/jcode_evolution_test.rs:6` use noema_types::TypesError;
- `crates/noema-tests/tests/jcode_evolution_test.rs:12` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/jcode_evolution_test.rs:23` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/isolation_test.rs:9` use noema_types::TypesError;
- `crates/noema-tests/tests/isolation_test.rs:27` ) -> Result<(), noema_types::TypesError> {
- `crates/noema-tests/tests/cross_project_sharing.rs:12` use noema_types::experience::{ExperienceBank, ExperienceQuery, ExperienceTuple};
- `crates/noema-tests/tests/cross_project_sharing.rs:13` use noema_types::TypesError;
- `crates/noema-tests/tests/single_node_full_stack.rs:24` use noema_types::experience::{
- `crates/noema-tests/tests/single_node_full_stack.rs:27` use noema_types::WorkMode;
- `crates/noema-tests/tests/single_node_full_stack.rs:38` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:52` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:88` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:103` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:138` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:203` ) -> Result<(), noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:216` async fn record(&self, _exp: ExperienceTuple) -> Result<(), noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:222` ) -> Result<Vec<ExperienceTuple>, noema_types::TypesError> {
- `crates/noema-tests/tests/single_node_full_stack.rs:225` async fn export_version_vector(&self) -> Result<ExperienceDigest, noema_types::TypesError> {
- `crates/noema-tests/tests/e2e_self_evolution.rs:22` use noema_types::errors::TypesError;
- `crates/noema-tests/tests/e2e_self_evolution.rs:23` use noema_types::tools::ToolSpec;
- `crates/noema-tests/tests/e2e_self_evolution.rs:39` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/e2e_self_evolution.rs:54` async fn generate(&self, _prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tests/tests/self_prog_retry_test.rs:29` use noema_types::errors::TypesError;
- `crates/noema-tests/tests/cross_project_isolation.rs:20` use noema_types::{experience::ExperienceBank, experience::ExperienceTuple, TypesError};
- `crates/noema-tests/tests/cross_project_isolation.rs:56` impl noema_types::experience::ExperienceBank for MockExperienceBank {
- `crates/noema-tests/tests/cross_project_isolation.rs:62` _query: noema_types::experience::ExperienceQuery,
- `crates/noema-tests/tests/cross_project_isolation.rs:69` ) -> Result<noema_types::experience::ExperienceDigest, TypesError> {
- `crates/noema-tests/tests/cross_project_isolation.rs:109` let experience_bank: Arc<dyn noema_types::experience::ExperienceBank> =
- `crates/noema-tests/tests/cross_project_isolation.rs:640` .record(noema_types::experience::ExperienceTuple {
- `crates/noema-tests/tests/cross_project_isolation.rs:660` .record(noema_types::experience::ExperienceTuple {
- `crates/noema-tests/tests/cross_project_isolation.rs:679` let query_a = noema_types::experience::ExperienceQuery {
- `crates/noema-tests/tests/cross_project_isolation.rs:697` let query_b = noema_types::experience::ExperienceQuery {
- `crates/noema-tests/src/lib.rs:20` use noema_types::{
- `crates/noema-tests/src/lib.rs:47` ) -> Result<noema_types::experience::ExperienceDigest, TypesError> {
- `crates/noema-tests/src/lib.rs:156` ) -> Result<(), noema_types::TypesError> {
- `crates/noema-tests/src/lib.rs:577` let msg = noema_types::AgentMessage {
- `crates/noema-tools-agent/tests/agent_team_e2e.rs:20` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/tests/agent_team_e2e.rs:29` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/tests/agent_team_e2e.rs:55` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-tools-agent/tests/agent_team_e2e.rs:59` Err(noema_types::TypesError::ToolExecutionError {
- `crates/noema-tools-agent/tests/team_interrupt_resume_integration.rs:40` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-tools-agent/src/jcode_executor.rs:3` use noema_types::TypesError;
- `crates/noema-tools-agent/src/workspace_manager.rs:6` use noema_types::TypesError;
- `crates/noema-tools-agent/src/skill_registry.rs:9` use noema_types::TypesError;
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:519` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:528` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:549` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:558` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:559` Err(noema_types::TypesError::LlmError(
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:864` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:873` "mock/fail" => Err(noema_types::TypesError::InternalError(
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:877` "mock/permission_denied" => Err(noema_types::TypesError::InternalError(
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:885` Err(noema_types::TypesError::InternalError(
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:2031` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:2041` Err(noema_types::TypesError::InternalError(
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:2063` async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:2073` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:2419` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/orchestrator_tests.rs:2442` Err(noema_types::TypesError::InternalError(
- `crates/noema-tools-agent/src/team/scoped_executor.rs:20` use noema_types::TypesError;
- `crates/noema-tools-agent/src/team/memory.rs:386` /// 适配 `noema_types::experience::ExperienceBank` 的团队记忆。
- `crates/noema-tools-agent/src/team/memory.rs:393` bank: Arc<dyn noema_types::experience::ExperienceBank>,
- `crates/noema-tools-agent/src/team/memory.rs:399` bank: Arc<dyn noema_types::experience::ExperienceBank>,
- `crates/noema-tools-agent/src/team/memory.rs:409` ) -> serde_json::Result<noema_types::experience::ExperienceTuple> {
- `crates/noema-tools-agent/src/team/memory.rs:411` Ok(noema_types::experience::ExperienceTuple {
- `crates/noema-tools-agent/src/team/memory.rs:432` ) -> noema_types::experience::ExperienceQuery {
- `crates/noema-tools-agent/src/team/memory.rs:434` noema_types::experience::ExperienceQuery {
- `crates/noema-tools-agent/src/team/memory.rs:647` tuples: Mutex<Vec<noema_types::experience::ExperienceTuple>>,
- `crates/noema-tools-agent/src/team/memory.rs:648` last_query: Mutex<Option<noema_types::experience::ExperienceQuery>>,
- `crates/noema-tools-agent/src/team/memory.rs:652` impl noema_types::experience::ExperienceBank for FakeBank {
- `crates/noema-tools-agent/src/team/memory.rs:655` exp: noema_types::experience::ExperienceTuple,
- `crates/noema-tools-agent/src/team/memory.rs:656` ) -> Result<(), noema_types::TypesError> {
- `crates/noema-tools-agent/src/team/memory.rs:663` query: noema_types::experience::ExperienceQuery,
- `crates/noema-tools-agent/src/team/memory.rs:664` ) -> Result<Vec<noema_types::experience::ExperienceTuple>, noema_types::TypesError>
- `crates/noema-tools-agent/src/team/memory.rs:681` ) -> Result<noema_types::experience::ExperienceDigest, noema_types::TypesError>
- `crates/noema-tools-agent/src/team/memory.rs:689` use noema_types::experience::ExperienceBank as _;
- `crates/noema-tools-agent/src/team/scheduler.rs:751` noema_types::TypesError::InternalError(
- `crates/noema-tools-agent/src/team/error.rs:49` impl From<noema_types::TypesError> for TeamError {
- `crates/noema-tools-agent/src/team/error.rs:50` fn from(e: noema_types::TypesError) -> Self {
- `crates/noema-tools-system/tests/agent_channel.rs:8` use noema_types::AgentMessage;
- `crates/noema-tools-system/src/lib.rs:2` pub use noema_types::AgentChannel;
- `crates/noema-tools-system/src/lib.rs:4` pub use noema_types::AgentChannel;
- `crates/noema-tools-system/src/system_executor.rs:6` use noema_types::TypesError;
- `crates/noema-tools-llm-tools/src/expert_reviewer.rs:6` //! [`ExpertReviewer`](noema_types::ExpertReviewer) seam (ADR-014).
- `crates/noema-tools-llm-tools/src/expert_reviewer.rs:16` use noema_types::ExpertReviewer;
- `crates/noema-tools-llm-tools/src/expert_reviewer.rs:102` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-llm-tools/src/expert_reviewer.rs:103` Err(noema_types::TypesError::ToolExecutionError {
- `crates/noema-tools-llm-tools/src/expert_reviewer.rs:108` async fn generate(&self, _p: &str) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-llm-tools/src/expert_reviewer.rs:109` Err(noema_types::TypesError::ToolExecutionError {
- `crates/noema-tools-llm-tools/src/lib.rs:5` pub use noema_types::meta_learner::*;
- `crates/noema-tools-llm-tools/src/lib.rs:7` pub use noema_types::{MetaLearner, StrategyInsight, StrategyStats};
- `crates/noema-tools-llm-tools/src/scribe.rs:44` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-llm-tools/src/scribe.rs:53` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-tools-llm-tools/src/librarian.rs:264` ) -> Result<String, noema_types::TypesError> {
- `crates/noema-benchmark/src/lib.rs:4` use noema_types::BenchmarkRun;
- `crates/noema-benchmark/src/lib.rs:5` use noema_types::ToolResult;
- `crates/noema-benchmark/src/lib.rs:176` std::fs::create_dir_all(&self.storage_path).map_err(noema_types::ToolError::Io)?;
- `crates/noema-benchmark/src/lib.rs:178` .map_err(|e| noema_types::ToolError::Generic(e.to_string()))?;
- `crates/noema-benchmark/src/lib.rs:180` .map_err(noema_types::ToolError::Io)
- `crates/noema-tools-mcp/src/custom_tool/loader.rs:2` use noema_types::CustomToolDefinition;
- `crates/noema-sop-model/src/node.rs:359` /// use noema_types::{ExecutorRouter, ToolExecutor, TypesError};
- `crates/noema-intel/benches/cognitive_benches.rs:20` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-intel/benches/cognitive_benches.rs:53` black_box(noema_types::WorkMode::Standard),
- `crates/noema-intel/benches/cognitive_benches.rs:68` black_box(noema_types::WorkMode::Standard),
- `crates/noema-intel/benches/cognitive_benches.rs:83` black_box(noema_types::WorkMode::Standard),
- `crates/noema-intel/tests/topological_evolver.rs:12` use noema_types::types::EvolutionOp;
- `crates/noema-intel/tests/topological_evolver.rs:28` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-intel/tests/evolution.rs:7` use noema_types::{EvolutionOp, TypesError};
- `crates/noema-intel/src/lib.rs:15` pub use noema_types::errors::IntelError;
- `crates/noema-intel/src/micro_reflector.rs:5` use noema_types::TypesError;
- `crates/noema-intel/src/topological_evolver.rs:7` use noema_types::EvolutionOp;
- `crates/noema-intel/src/topological_evolver.rs:258` ) -> Result<Arc<SOPGraph>, noema_types::IntelError> {
- `crates/noema-intel/src/topological_evolver.rs:321` ) -> Result<Vec<u8>, noema_types::TypesError> {
- `crates/noema-intel/src/failure_pattern_evolver.rs:7` use noema_types::EvolutionOp;
- `crates/noema-intel/src/mock.rs:3` use noema_types::TypesError;

... 其余 602 条省略
