# M2.3 团队失败经验记忆（最小闭环）证据

- 日期（UTC）：2026-12-30
- 场景：M2.3 上下文与记忆（失败经验回注，避免重复错误）
- 目标：将失败根因（复用 `team/recovery.rs` 的 `classify_failure`/`recovery_action`）沉淀为可召回经验，并在后续执行前回注 `args["_failure_hints"]`。

## 实现（最小闭环）

- 新增 `crates/sisyphus-tools-agent/src/team/memory.rs`：
  - `FailureExperience` / `FailureHint` / `FailureQuery` / `TeamMemory` trait
  - `InMemoryTeamMemory`（进程内聚合）
  - `JsonFileTeamMemory`（单文件 JSON，`sisyphus_types::atomic_write::write_atomic` 原子写，跨运行复用）
  - `ExperienceBankTeamMemory`（适配 `sisyphus_types::experience::ExperienceBank`，可接 `sisyphus-mem::VectorExperienceBank`；本次用内存 fake bank 单测验证映射/聚合）
  - 召回按任务签名 `agent_id:tool_id` 精确匹配，按累计失败次数降序；建议文本由根因确定性映射（不调用 LLM）
- `TeamOrchestrator` 新增可选 `memory`（`with_memory`）；`scheduler` 在执行前召回并注入 `_failure_hints`，失败后按根因记录经验；`TeamReport` 新增 `failure_hints_injected` / `failure_experiences_recorded`（`#[serde(default)]`，兼容旧数据）。
- CLI `team run`：当 `Config.team.experience_file`（或 `SISYPHUS_TEAM_EXPERIENCE_FILE`）非空时挂载 `JsonFileTeamMemory`；文件不可用仅告警并禁用记忆，不阻断执行；报告打印回注/沉淀计数。
- 配置同步：`TeamRunConfig.experience_file` + `apply_env_overrides()` + `config.example.toml` + `book/src/configuration.md` + `sisyphus-types` 配置测试更新。

## 确定性验证

命令与输出见 `run.log`（`exit_code=0`）：

| 命令 | 结果 |
|---|---|
| `justrust test -p sisyphus-types --lib test_apply_env_overrides_team_run_config` | 1 passed, 0 failed |
| `justrust test -p sisyphus-types --lib test_team_config_deserializes_with_defaults_and_validates` | 1 passed, 0 failed |
| `justrust test -p sisyphus-tools-agent --lib team::memory` | 7 passed, 0 failed |
| `justrust test -p sisyphus-tools-agent --lib failure_experience_is_recorded_and_reinjected_on_next_run` | 1 passed, 0 failed |

关键闭环断言（`failure_experience_is_recorded_and_reinjected_on_next_run`）：
- 首次执行：任务因超时类错误失败，`failure_experiences_recorded=1`，记忆中记录 `mock:mock/flaky` / `failure_kind=timeout`。
- 再次执行同一 `agent:tool`：调度器回注 `_failure_hints`（`failure_hints_injected=1`），执行器观测到提示后走避错分支成功，`failure_experiences_recorded=0`。

## 未覆盖 / 边界

- 未做真实 LLM/真实生产任务的端到端验证（本证据为确定性单测/库内集成）。
- 未把 `sisyphus-knowledge` KnowledgeGraph 接入本次闭环（当前闭环使用 team memory 文件 / ExperienceBank 适配；KnowledgeGraph 接入留待后续深化）。
- Bridge/team API 路径未默认挂载记忆（本次最小闭环先接入 CLI `team run`）；记忆为可选增强，不改变未启用时行为。
