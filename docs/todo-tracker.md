# 代码内 TODO 追踪（桥接/CLI/Core）

> 目的：把源码中的编号 TODO 收敛为可追踪清单，避免长期悬空。  
> 口径：本文件记录编号追踪项（含源码中的 TODO/FIXME 与已降级为说明但仍需后续决策/验收的项）；是否完成以代码+测试+门禁为准。  
> 更新方式：新增/关闭编号 TODO 时同步更新本表（计数以 `rg -n "TODO|FIXME" crates/noema-core/src crates/noema-cli/src crates/noema-bridge/src` 实跑为准）。

| 编号 | 位置 | 主题 | 状态/说明 |
|---|---|---|---|
| 8.1.2 | `crates/noema-bridge/src/grpc/execution.rs`（execute_sop） | unary `execute_sop` 大 payload 检测/处理 | **已落地（兼容方案）**：保留 unary + >1MiB warn；大结果走已有 `StreamExecution`（server-streaming）RPC。无契约破坏。 |
| 8.1.2 | `crates/noema-bridge/src/grpc/execution.rs`（execute_tool） | `ExecuteToolResponse.result_json` 大 payload 检测/处理 | **已落地（兼容方案）**：保留 unary + >1MiB warn；新增 additive RPC `StreamExecuteTool`（`ExecuteToolChunk` 分块流，64KiB）供大结果使用。验证：bridge check + clippy + lib tests 211 passed/3 ignored；新增分块单测 3 passed（`stream_execute_tool_tests`）；`cargo fmt --all` 已跑（本轮）。 |
| 8.1.3 | `crates/noema-cli/src/main.rs` | CLI 启动 runtime/并行度优化 | **已落地**：multi_thread(worker_threads=2) + platform detect `spawn_blocking`；TODO 标记已降级为普通说明（本轮） |
| 8.3.1 | `crates/noema-bridge/src/peer/{mod,manager,service,discovery,fallback}.rs` + `main.rs` | Peer 协议模块/接线（ADR-009 §1, Phase B） | **代码已落地**（模块+接线+单测存在；bridge lib 测试已覆盖并通过）；TODO 标记已降级（本轮）。后续仅保留 ADR-009 场景验收/运维证据 |
| 8.3.2 | `crates/noema-bridge/src/peer/manager.rs` | Experience sync 事件（与 8.3.1 集成） | **代码已落地**（`ClusterEvent::ExperienceSync` + kind/接线）；定向集成证据：`cluster_integration::test_two_node_experience_sync_round_trip_persists` PASS（本轮本地运行）。 |
| 9.1.1 | `crates/noema-bridge/src/peer/experience_sync.rs` | Experience sync 模块 | **代码已落地**；定向集成证据：`cluster_integration::test_two_node_experience_sync_round_trip_persists` PASS、`test_duplicate_delivery_does_not_duplicate_experience` PASS；`anti_entropy_integration::paging_loop_delivers_every_exactly_once` PASS（本轮本地运行）。仍可补更多跨节点场景作为后续验收。 |

## 维护规则

- 新增编号 TODO：必须包含编号、上下文、验收条件（在 issue/ADR/roadmap 中至少一处可追踪）。
- 关闭编号 TODO：删除代码注释或改为普通说明，并在本表标记完成（附 PR/提交/测试证据）。
- 非编号临时 TODO：禁止进入主分支；如必须保留，补编号并登记。
## 后续建议拆分 TODO（2027-01-02）

### P0 交付/契约（本轮可落地）
- [x] **8.1.2 gRPC round-trip 集成测试**：补 `StreamExecuteTool` 真实 gRPC round-trip（小错误单块、>64KiB 分块、末块 `done=true`、`CHUNK/SUCCESS` 状态）。证据：`crates/noema-bridge/tests/bridge_integration_test.rs::test_stream_execute_tool_small_error_single_chunk`、`crates/noema-bridge/tests/bridge_integration_test.rs::test_stream_execute_tool_large_result_chunked`（`justrust test -p noema-bridge --no-default-features --test bridge_integration_test -- test_stream_execute_tool_*`，2 passed）。
- [x] **文档边界说明**：补充 bridge/SDK 文档说明 unary 保留兼容，大结果走 gRPC streaming（`StreamExecuteTool` / `StreamExecution`）；REST SDK 不变。证据：`book/src/sdk-reference.md`（文档变更，无自动化测试）。
- [x] **8.3.2/9.1.1 补充验收证据**：追加跨节点去重/反熵分页场景。证据：`crates/noema-bridge/tests/cluster_integration.rs::test_duplicate_delivery_does_not_duplicate_experience`、`crates/noema-bridge/tests/anti_entropy_integration.rs::paging_loop_delivers_every_exactly_once`（本轮 PASS）。
- [x] **门禁验证**：`make ci-parity` PASS（smoke PASS，2027-01-02 本轮实跑）。

### P0 交付整理（需人工确认，禁止自动 commit）
- [ ] **按逻辑拆分提交**（当前工作树 144 项变更/未跟踪，ahead 6）：建议分组 (1) 8.1.2 proto+bridge streaming + 测试 + tracker/docs (2) `noema-tools-audit` workspace-version 兼容修复 (3) 机械拆分/陈旧 TODO 证据路径/panic-baseline 同步 (4) 其余既有工作树变更单独审视。每组提交前重跑对应定向门禁。（无测试：操作流程；仓库规则禁止本 agent commit/push）

### P1 热点拆分（后续）
- [ ] `crates/noema-bridge/src/http/sse_handlers/broadcast.rs`（~1101 行）：按 payload 构造/事件映射/广播状态拆分，保持 `sse_handlers::broadcast::*` 路径。
- [ ] `crates/noema-bridge/src/http/handlers_ext.rs`（~1006 行）：按路由域拆分，保持 REST 路径/响应契约。
- [x] `crates/noema-cli/src/permission.rs`（890 行）→ `permission/{mod,tests}.rs`（先拆测试块，保持 `crate::permission::*` 路径不变）。证据：`justrust test -p noema-cli --lib -- permission` 29 passed；`justrust clippy -p noema-cli --lib` PASS。
- [ ] `crates/noema-core/src/executor.rs`（~885 行）与 `crates/noema-core/src/cognitive_loop_v2.rs`（~765 行）：按阶段/策略拆分，需先补/确认定向测试。

### P2 治理/验收
- [ ] **TODO 证据漂移防护**：为拆分后证据路径迁移提供脚本化检查/修复建议（降低 TODO.md 手工维护成本）。
- [ ] **重型 crate 按触达面验收**：触达 sandbox/sandboxd/noema-tests 时单独跑对应测试（`cargo test-all` 不覆盖它们）。

## 重构待办（大文件拆分 / 可测试化）

已完成（2027-01-02，证据：各 crate lib 测试/定向 clippy 通过 + `cargo fmt --all -- --check` exit 0）：

- `crates/noema-core/src/strategic_manager/cognitive_loop/mod.rs` → `phases/{hot_start,predict,execute,reflect,evolve}.rs` + `support.rs`。
- `crates/noema-core/src/kernel/execution.rs` → `execution/{prepare_metrics,goal_context,record,composite}.rs`。
- `crates/noema-core/src/tests/legacy.rs` → `tests/legacy/{core,critique,regression,failure,wiring}.rs`。
- `crates/noema-bridge/src/http/types.rs` → `http/types/{execution,roadmap,ops,sessions,state,mcp}.rs`。
- `crates/noema-bridge/src/http_openapi/{paths,schemas}.rs` → `http_openapi/{paths,schemas}/<name>_chunk_N.rs`（每块含顶层包装键，递归深度约束不变）。
- `crates/noema-cli/src/tui/app.rs` → `tui/app/{types,palette,boulder,events}.rs`。
- `crates/noema-cli/src/tui/dialog/renders.rs` → `tui/dialog/renders/{lists,help,forms,dev,trace,health}.rs` + `prelude`。
- `crates/noema-cli/src/tui/background/mod.rs` → `background/{types,sops,dev,traces,skills,workspaces,health}.rs`（`health_parse`/`team_sse`/`topology` 保留）。
- `crates/noema-cli/src/tui/dialog/handlers.rs` → `dialog/handlers/{lists,forms,dev,trace,health}.rs`（`mod.rs` 统一 re-export，保持 `handlers::handle_*` 与 `format_cognitive_event` 路径）。
- `crates/noema-bridge/src/http_openapi/schemas/schemas_chunk_1.rs` → 按领域拆分为 `schemas_chunk_1..4`（原 chunk 2..5 顺延为 5..8），同步 `http_openapi.rs` chunk 列表；新增 `chunks_merge_without_loss_or_duplicates` 契约测试（顶层包装键唯一且非空、跨块键无重复、最终文档键集合等于分块并集）。
- `crates/noema-core/src/strategic_manager/cognitive_loop/mod.rs` → `engine.rs`（trait + `PreparedLogicalSimulation`）、`run.rs`（循环编排）、`guards.rs`（Drop guard）、`hooks.rs`（工具缺口自编程 / 战略转移提案），`mod.rs` 仅保留模块声明与 re-export。
- `crates/noema-tools-developer/src/lib.rs` → `developer/{mod,config,plan,execute,checkpoint,develop,gates,parsing}.rs`（保持 `Developer`/`DevApprover`/`format_report`/public API 路径；测试内联/外联路径不变）。
- `crates/noema-tools-audit/src/workflows.rs` → `workflows/{mod,parse,checks,self_check}.rs`（保持 `audit_workflows` 入口与 `noema_tools_audit::workflows` 路径）。
- `crates/noema-core/src/self_programming_manager.rs` → `self_programming_manager/{mod,manager,tests}.rs`（保持 `SelfProgrammingManager`/`PresetToolTemplates`/质量与回归类型路径）。
- `crates/noema-cli/src/tui/mod_tests.rs` → `tui/mod_tests/{mod,basic,cognitive,self_programming,dev_approval,dirty_and_checkpoint}.rs`（保持 `#[path = "mod_tests/mod.rs"]` 接入，测试名/行为不变）。
- `crates/noema-bridge/src/http/sse_handlers/core.rs` → `sse_handlers/core/{mod,tests}.rs`（先做最小安全拆分：生产逻辑与大测试块分离，保持 `sse_handlers::core::*`/`sse_handler` 路径与过滤行为）。
- `crates/noema-mem/src/sql_store.rs` → `sql_store/{mod,store,state_impl,support,tests}.rs`（按初始化/写缓冲/查询、StateStore impl、辅助函数、测试拆分，保持 `SqlStore`/`SqlStoreConfig`/`CacheStats` 路径）。
- `crates/noema-tools-session/src/collaboration.rs`（1099 行）→ `collaboration/{mod,version,diff,share,branch,event,tests}.rs`（保持 `noema_tools_session::collaboration::*` 与 `lib.rs` re-export 路径不变）。
- `crates/noema-tools-session/src/session.rs`（857 行）→ `session/{mod,compress,checkpoint,export,crud}.rs`（保持 `session::*`/`lib.rs` re-export 路径不变；`session_tests.rs` 通过 `#[path = "../session_tests.rs"]` 保留原位置与测试体）。
- `crates/noema-tools-session/src/session_tests.rs`（817 行）→ `session_tests/{mod,basic,compress,checkpoint,export}.rs`（保持 `session/mod.rs` 测试挂载路径行为不变）。
- `crates/noema-tools-llm-dynamic/src/dynamic.rs`（1268 行）→ `dynamic/{mod,llm_impl,tests}.rs`（保持 `noema_tools_llm_dynamic::dynamic::DynamicLlmClient` 与 crate root re-export 路径不变；`impl LlmClient` 与测试拆离）。
- `crates/noema-cli/src/tui/app/mod.rs`（933 行）→ `app/{mod,actions,boulder_tests}.rs`（提取 mark_dirty/log/dev/approval/toast/search/todo/session 动作方法与 boulder_save_tests；`App`/构造/状态字段/事件入口路径不变）。
- `crates/noema-cli/src/tui/app/events.rs`（547 行）→ `events/{mod,bg_ops,fetch}.rs`（`process_events` 保留在 mod，`apply_bg_op` 与 fetch/toggle 入口按职责拆分；`App` 方法路径不变）。
- `crates/noema-bridge/src/http/sse_handlers/core/mod.rs`（284 行）→ `core/{mod,filter,handler,tests}.rs`（`filter` 承载查询维度归一化/Last-Event-ID/过滤；`handler` 承载 `SseQuery`/SSE 常量/渲染/`sse_handler`；`mod.rs` 保持对外 re-export 与 tests 可见性桥接）。
- 修复残留：`crates/noema-mem/src/sql_store/support.rs`（未跟踪拆分残留文件末尾损坏 + 函数可见性）已修复；`justrust test -p noema-mem --lib` 77 passed / 1 ignored。
- 本轮验证（定向）：`noema-tools-developer` lib 61 passed + clippy PASS；`noema-tools-audit` lib 24 passed + clippy PASS；`noema-core` lib 131 passed + clippy PASS；`noema-cli` lib 188 passed + clippy PASS；`noema-bridge --no-default-features` check PASS + lib 211 passed / 3 ignored + clippy PASS；`noema-mem` lib 77 passed / 1 ignored + clippy PASS；`noema-tools-session` lib 187 passed + clippy PASS；`noema-tools-llm-dynamic` lib 26 passed + clippy PASS。
