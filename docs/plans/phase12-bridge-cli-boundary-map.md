# Phase 12：Bridge/CLI 子系统边界与拆分清单（2026-12-31）

> 目的：先明确边界与后续拆分顺序，再做代码迁移。本文不改变行为。

## Bridge（`crates/sisyphus-bridge`，约 24.6k LOC src）

### 当前子系统
- `grpc/`：gRPC 服务实现（execution/manage/misc/composite/health），入口 `grpc_service.rs`/`grpc_exec.rs`。
- `http/`：REST + SSE（`handlers/`, `sse_handlers/`, `types.rs`, `mod.rs` 路由注册）。
- `peer/`：集群 peer 协议（discovery/fallback/manager/service/experience_sync/anti-entropy）。
- `strategic_executor.rs` / `builtin_tool_executor.rs` / `tools.rs`：执行与工具桥接。
- `sandboxd_client.rs`：sandboxd 客户端。
- `swarm_orchestrator.rs` / `swarm_store.rs`：swarm 编排与持久化。
- `http_openapi.rs`：OpenAPI 生成/校验。

### 建议拆分顺序（低风险优先）
1. **文档/契约稳定**：保持 `http_openapi` 与 proto 为契约源，新增路由必须同步 OpenAPI（已有门禁）。
2. **HTTP handlers 按域拆目录**：`handlers/{workspace,goals,swarm,cluster,tools,...}` 已有雏形，继续把超长 handler 文件按资源拆分（不改路由）。
3. **Peer 子系统内聚**：`peer/` 已相对独立，后续可评估抽 crate（需先确认与 bridge state 的依赖）。
4. **SSE 事件模型收敛**：`sse_event.rs`/`sse_handlers/*` 统一事件类型映射与测试。
5. **最后考虑 crate 拆分**：仅在模块边界稳定后再评估 `sisyphus-bridge-http`/`sisyphus-bridge-peer`。

### 验证入口
- `scripts/with-cargo-lock.sh cargo check -p sisyphus-bridge --no-default-features --all-targets`
- 定向测试按子系统选择（见 `crates/sisyphus-bridge/tests/`）。

## CLI（`crates/sisyphus-cli`，约 26.0k LOC src）

### 当前子系统
- `main.rs` + `cmd_*.rs`：命令解析与子命令分发。
- `tui/`：ratatui UI（`app.rs`, `background.rs`, `dialog/`, `topology.rs`, `mod.rs`）。
- `build.rs`：后端解析/构建辅助。
- `checkpoints.rs` / `tool_call.rs` / `tools.rs`：会话与工具调用支撑。

### 建议拆分顺序
1. **TUI 大文件机械拆分**：优先 `tui/background.rs`、`tui/app.rs`（按状态/事件/渲染/命令处理拆）。
2. **命令层与执行层分离**：`cmd_*` 只做参数/输出，业务逻辑下沉到可测试函数。
3. **TUI 纯函数测试扩面**：对状态转换/事件映射补单测，减少手工回归。
4. **最后考虑 crate 拆分**：仅在 TUI 与命令边界清晰后评估 `sisyphus-cli-tui`。

### 验证入口
- `scripts/with-cargo-lock.sh cargo test -p sisyphus-cli --lib`
- 需要时补 `cargo check -p sisyphus-cli --all-targets`

## 不做项（本阶段）
- 不改 gRPC/HTTP 外部契约。
- 不在未建立基线前做跨 crate 大搬迁。
- 不并行运行 cargo（遵守 `scripts/with-cargo-lock.sh`）。
