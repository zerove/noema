# sisyphus-config — 配置类型与加载

从 `sisyphus-types` 拆出的配置 crate：集中定义 `Config` 及其子配置类型，以及 TOML 加载、校验、写回与环境变量覆盖。仅依赖 `sisyphus-types`。

## 关键类型

| 类型 | 说明 |
|------|-------------|
| `Config` | 顶层配置（`llm`、`cognitive_loop`、`executor`、`cache`、`metrics`、`sandbox`、`mcp`、`registry`、`jcode`、`chaos`、`cluster`、`visual`、`team` 等） |
| `LlmConfig` / `ProviderConfig` / `ProviderKind` | LLM 与 provider 配置 |
| `ExecutorConfig` / `CacheConfig` | 执行器与两级缓存配置 |
| `MetricsConfig` / `OtelConfig` | Prometheus / OpenTelemetry 配置 |
| `SandboxConfig` / `ClusterConfig` | WASM 沙箱与集群 peer 配置 |
| `CognitiveLoopConfig` / `TokenBudgetConfig` / `AdaptiveDepthConfig` | 认知循环与预算配置 |
| `VisualConfig` | 视觉 provider（`simulated` / `http`）配置 |
| `ConfigWatcher` | 配置文件变更监听 |

## 加载与覆盖

```rust
use sisyphus_config::Config;

let mut config = Config::from_file("config.toml")?;
config.apply_env_overrides();
config.validate()?;
```

环境变量采用 `SISYPHUS_<SECTION>__<FIELD>` 约定（例如 `SISYPHUS_METRICS__PROMETHEUS_PORT=9090`），完整键名与含义见 [配置](../configuration.md)。

## 测试

```bash
justrust test -p sisyphus-config
```
