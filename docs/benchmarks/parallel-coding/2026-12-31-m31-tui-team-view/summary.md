# M3.1 TUI 并行视图补全（最小）证据

- 日期（UTC）：2026-12-31
- 范围：补全 TUI Dashboard 的并行团队视图（任务状态/日志），在已有冲突/影响展示基础上扩展。

## 实现

- `crates/sisyphus-cli/src/tui/background.rs`
  - `parse_team_sse_data` 扩展解析 `team_task_started` / `team_task_completed` 为 `BgOp::TeamTaskUpdated`，并将其他 `team_*` 事件记录为 `BgOp::TeamEventLogged`（冲突/影响原有语义保持）。
  - 新增 `TeamTaskRow` / `TeamEventRow`。
- `crates/sisyphus-cli/src/tui/app.rs`
  - 新增 `team_tasks` / `team_events` 状态；处理任务状态更新与事件日志（有界保留）。
- `crates/sisyphus-cli/src/tui/dashboard.rs`
  - Dashboard 团队面板改为“Team Tasks（状态/agent/tool/耗时/错误）+ Team Event Log”；无任务时回退显示冲突/影响摘要。

## 验证

见 `run.log`（`exit_code=0`）：
- `justrust test -p sisyphus-cli --lib team_sse_parse_tests`：4 passed, 0 failed（含新增生命周期/通用事件解析测试）。

## 边界

- 视图为 bridge SSE 驱动的扁平任务状态/日志视图（非完整依赖 DAG 图形化）；真实 bridge 端到端展示未在本证据中运行。
