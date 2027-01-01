# Crate 参考

Sisyphus 以 Rust 工作区组织，包含 **53 个成员**：`crates/` 下的 **51 个 crate**（含 17 个 `sisyphus-tools-*` 子 crate）加 `webui` 与 `evals`。

## 基础层

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| [sisyphus-types](crates/types.md) | 核心数据结构：SOP 图、执行上下文、trait | 无（独立） |
| sisyphus-types-error | 共享错误类型（`TypesError/ToolError/SandboxError/IntelError`） | thiserror, serde, toml |
| sisyphus-llm-traits | LLM trait 契约与 usage scope（`LlmClient/EmbeddingClient/BudgetProvider/usage_scope`） | types-error, circuit-breaker, http-stats |
| sisyphus-time | UTC 时间戳工具（`now_iso`） | jiff |
| sisyphus-dirs | 用户目录解析（home/config/skill/command） | 无 |
| sisyphus-atomic-write | 原子写文件与存储锁（`write_atomic/StorageLock`） | types-error |
| sisyphus-roadmap-types | 路线图数据类型（Milestone/Phase/GoalRef/Project 等） | serde |
| sisyphus-tool-spec | ToolSpec 与预置工具模板 | serde, serde_json |
| sisyphus-sop-model | SOP 运行时模型（graph/node/execution/Notepad/CognitiveEvent） | types-error, serde, petgraph, tokio |
| sisyphus-experience | 经验类型与 trait（ExperienceTuple/Bank/Retriever/Store） | types-error, async-trait, serde, serde_json |
| sisyphus-learning-types | 学习/元学习共享类型（MetaLearningSample/LearningInsight/StrategyStats） | serde, serde_json |
| sisyphus-meta-learner | MetaLearner（策略学习/洞察）与样本持久化 | learning-types, types-error, atomic-write, serde, tracing |
| sisyphus-strategy-weights | 联邦策略权重聚合与选择配置 | learning-types, serde, serde_json |
| sisyphus-env-guard | 测试环境变量守卫（RAII，恢复原值） | 无 |
| sisyphus-http-stats | 共享 HTTP 运行时统计类型（`HttpClientStats`） | 无 |
| sisyphus-trace | trace id 生成/校验/请求上下文 | uuid |
| sisyphus-circuit-breaker | 熔断器状态与实现（`CircuitState/BreakerConfig/CircuitBreaker`） | serde, tracing |
| [sisyphus-config](crates/config.md) | 配置类型、加载/校验、环境变量覆盖 | types |
| [sisyphus-benchmark](crates/benchmark.md) | 基准趋势跟踪（`ContinuousBenchmark`）与计时工具 | types |
| [sisyphus-metrics](crates/metrics.md) | Prometheus/OpenTelemetry 可观测性埋点 | types |
| sisyphus-bridge-api | gRPC API 定义（prost/tonic） | types |

## 认知层

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| [sisyphus-core](crates/core.md) | 内核：DAG 执行器、认知循环 v1/v2、编排 | types, benchmark, intel, mem, sandbox, tools, metrics |
| sisyphus-dag-renderer | DAG ASCII 渲染器（纯展示） | 无 |
| [sisyphus-intel](crates/intel.md) | 认知：模拟、反思、SOP 演进、形式化验证 | types, metrics |
| sisyphus-roadmap | 战略规划：项目 → 里程碑 → 阶段 → 目标 | types, intel, mem, metrics |

## 存储层

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| [sisyphus-mem](crates/mem.md) | 多级缓存（L1 DashMap + L2 SQLite/PostgreSQL + pgvector） | types, metrics |
| [sisyphus-knowledge](crates/knowledge.md) | 知识图谱与认知资产管理 | types, mem |
| [sisyphus-visual](crates/visual.md) | 视觉感知与嵌入 | types, mem |

## 工具层（17 个子 crate）

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| sisyphus-tools-core | 工具核心基础设施（错误、反馈、钩子） | types, metrics |
| sisyphus-tools-http | 共享 HTTP 客户端（连接池、超时、统计、优雅关闭） | types |
| sisyphus-tools-llm | LLM 门面/兼容再导出（dynamic/provider/contract/openai） | types, config, http, openai, llm-contract, llm-provider, llm-dynamic |
| sisyphus-tools-llm-contract | LLM 契约与测试替身（`LlmClient`/Metis/Dummy/Fixed） | types |
| sisyphus-tools-llm-dynamic | 动态 LLM 客户端（DynamicLlmClient/ModelRouter/RequestContext） | types, config, http, contract, provider, core |
| sisyphus-tools-llm-provider | LLM provider 实现与 registry/fallback | config, http |
| sisyphus-tools-openai | OpenAI 兼容 chat/embedding 客户端 | types, http |
| sisyphus-tools-llm-tools | 高阶 LLM 工具（librarian、oracle、momus、metis、scribe） | types, llm, intel |
| sisyphus-tools-agent | 代理注册、委托、团队编排 | types, llm, intel |
| sisyphus-tools-developer | 自主开发代理：LLM 规划、步骤执行、审批、检查点恢复 | types, llm, core, system |
| sisyphus-tools-build | 构建/测试/LSP 工具 | types, llm |
| sisyphus-tools-system | 文件、bash、web、探索、权限、脚手架工具 | types |
| sisyphus-tools-mcp | MCP 服务器集成（stdio/HTTP） | types |
| sisyphus-tools-session | 会话与待办管理 | types |
| sisyphus-tools-executor | 任务执行与委托 | types, llm |
| sisyphus-tools-scm | SCM（git/GitHub）操作 | types |
| sisyphus-tools-audit | 治理审计（`sisyphus-audit`：todo / llm-spawns / test-paths） | 无（独立） |

## 沙箱层

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| [sisyphus-sandbox](crates/sandbox.md) | 工具执行的 WASM 沙箱运行时（wasmtime） | types, metrics |
| sisyphus-sandboxd | 独立的 WASM 沙箱守护进程（stdio/gRPC 双模式） | sandbox |
| [sisyphus-wasm-sdk](crates/wasm-sdk.md) | WASM 工具 SDK（guest crate） | types |

## 接口层

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| [sisyphus-bridge](crates/bridge.md) | HTTP/gRPC API 服务器、入口点 | core, tools（全部传递依赖） |
| [sisyphus-cli](crates/cli.md) | 命令行界面 + 带代理子命令的 TUI | types, tools（11 个子 crate） |


> 配置类型（`Config`、`LlmConfig`、`ProviderConfig` 等）已从 `sisyphus-types` 拆出到 `sisyphus-config`，各上层 crate 通过它读写配置。
> 基准跟踪类型（`ContinuousBenchmark`、`BaselineComparison`、`Timer`）已从 `sisyphus-types` 拆出到 `sisyphus-benchmark`。

> 2026-08-26 归档：`sisyphus-api`（独立 REST API，4 端点与 bridge 的 HTTP 端点面重叠；实跑 `rg '\.route\(' crates/sisyphus-bridge/src/http/mod.rs | wc -l` 计数，计数以实跑输出为准）与 `sisyphus-sdk`（其 Rust 客户端，无下游使用者）移至 `ide/api`、`ide/sdk`，不再是 workspace 成员。活跃 API 面为 `sisyphus-bridge`。

## 测试与评测

| Crate | 说明 | 依赖 |
|-------|-------------|-------------|
| sisyphus-tests | 跨 crate 集成测试 | 全部核心 crate |
| evals | 代理能力评测（metis/momus/librarian/scribe/security） | types, llm |
| webui | Web 仪表盘（axum + HTMX + SSE） | bridge, types |

## Crate 依赖图

```
sisyphus-bridge → sisyphus-core
                    ├── sisyphus-types
                    ├── sisyphus-benchmark → sisyphus-types
                    ├── sisyphus-intel → sisyphus-types, sisyphus-metrics
                    ├── sisyphus-mem   → sisyphus-types, sisyphus-metrics
                    ├── sisyphus-sandbox → sisyphus-types, sisyphus-metrics
                    ├── sisyphus-sandboxd → sisyphus-sandbox
                    ├── sisyphus-roadmap → sisyphus-types, sisyphus-intel, sisyphus-mem, sisyphus-metrics
                    ├── sisyphus-knowledge → sisyphus-types, sisyphus-mem
                    ├── sisyphus-visual → sisyphus-types, sisyphus-mem
                    ├── sisyphus-tools-{14 sub-crates} → sisyphus-types
                    ├── sisyphus-cli   → sisyphus-types, sisyphus-tools-*
                    ├── sisyphus-bridge-api → sisyphus-types
                    ├── sisyphus-wasm-sdk → sisyphus-types
                    ├── sisyphus-webui → sisyphus-bridge, sisyphus-types
                    └── sisyphus-metrics → sisyphus-types
```