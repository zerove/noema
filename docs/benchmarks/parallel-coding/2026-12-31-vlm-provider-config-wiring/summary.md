# VLM provider 配置接线证据（默认模拟/离线）

- 日期（UTC）：2026-12-31
- 范围：Todo 5（VLM provider 配置接线）

## 实现

- `sisyphus-types`：新增 `VisualConfig`（`provider=simulated|http`，endpoint/model/api_key/timeout/retries）+ 默认值 + `validate()` + `apply_env_overrides()`（`SISYPHUS_VISUAL_*`）+ `Config.visual` 接入。
- `sisyphus_visual`：新增 `SimulatedVisualProvider` 与 `provider_from_config(&VisualConfig)` 选择器；默认 `simulated`，`http` 走现有 `HttpVlmProvider`。
- `sisyphus-core`：内核视觉管理器改为通过 `provider_from_config(VisualConfig::default())` 构建（默认仍为模拟/离线，无行为改变）。
- 文档同步：`config.example.toml`、`book/src/configuration.md` 新增 `[visual]`。

## 验证

见 `run.log`（`exit_code=0`）：
- `sisyphus-types --lib test_apply_env_overrides_visual_config`：1 passed
- `sisyphus_visual --lib provider_from_config`：2 passed

## 边界（未宣称）

- 未做真实 VLM 服务端到端验证（无真实凭据/样本）；默认保持模拟/离线。
- `SisyphusKernel::new` 未引入配置参数破坏性变更；当前内核默认仍走 simulated config，后续可在构造入口注入真实 `VisualConfig`。
