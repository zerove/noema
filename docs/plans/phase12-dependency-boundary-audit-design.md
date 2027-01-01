# Phase 12：依赖边界审计规则设计（2026-12-31）

> 目标：防止已完成的 facade 拆分回归。先设计规则与落地顺序，不在本设计文档中直接改审计代码。

## 背景

- 已抽离：`noema-sop-model`、`noema-tool-spec`、`noema-llm-traits`、`noema-types-error`、`noema-time/dirs/atomic-write/roadmap-types/http-stats/trace/circuit-breaker` 等。
- `noema-types` 与 `noema-tools-llm` 仍保留兼容 re-export（门面）。
- 基线：`docs/benchmarks/facade-path-baseline-2026-12-31.md`（2026-12-31，命中 722 行，排除两个 facade crate 自身）。

## 拟新增规则（建议作为 `noema-audit facade-paths`）

### 规则 A（阻断新增，优先落地）
- **范围**：非 `noema-types` / `noema-tools-llm` crate 的 `*.rs`。
- **禁止新增**：`noema_tools_llm::`（已有 `contract/provider/dynamic/openai/types` 子 crate）。
- **方式**：baseline + ratchet（类似 dup-scan/todo-audit 思路）——现存 0 或小基线先清零；新增命中即失败。

### 规则 B（分阶段收口）
- **范围**：`noema_types::` 中已明确迁出的符号路径。
- **首批禁止新增路径**（已有替代 crate）：
  - `noema_types::graph::` / `node::` / `execution::` / `graph_dsl::` -> `noema_sop_model::*`
  - `noema_types::tools::` / `ToolSpec` / `PresetToolTemplates` -> `noema_tool_spec::*`
  - `noema_types::trace::` / `http_stats::` / `time::` / `dirs::` / `atomic_write::` / `roadmap::` / `circuit_breaker::`
- **方式**：先统计基线，按 crate 分批迁移；规则只拦“新增”。

### 规则 C（依赖层面，可选）
- 检查 `Cargo.toml`：新代码不应再新增对 `noema-tools-llm` 的直接依赖（已有 workspace 检查可扩展）。
- 对 `noema-types` 暂不做硬禁（门面仍承载未拆出的 experience/strategy/meta_learner/agent_channel）。

## 正/反例

- 反例：`use noema_tools_llm::LlmClient;`（新增）
- 正例：`use noema_tools_llm_contract::LlmClient;`
- 反例：`use noema_types::execution::ExecutionContext;`（新增）
- 正例：`use noema_sop_model::ExecutionContext;`
- 过渡允许（基线内）：现存 `noema_types::TypesError` / `AgentMessage` 等尚未拆出符号，待对应 B3 子任务完成后再收口。

## 落地顺序
1. 实现规则 A（`tools-llm` facade 零新增）+ 自检 + CI 接入。
2. 生成规则 B 基线文件（按路径模式计数）并接入 ratchet。
3. 按基线分批迁移（A: tools/mem/roadmap/knowledge，B: core/bridge/cli，C: tests/evals）。
4. 每批迁移后更新基线并跑 `check-all`/定向 tests/`machete`/`make audit`。

## 风险
- 误伤兼容导出：规则必须只看“非 facade crate”。
- 大批量改 import 造成冲突：按 crate 分批提交。
- 宏/字符串中的路径误报：首版只扫描 Rust `use`/限定路径的简单模式，并配自检样例。
