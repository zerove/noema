# VLM 真实 e2e（BLOCKED）

状态：BLOCKED（无真实 VLM 凭据/样本/可访问端点）。

## 已具备（可直接执行）
- 配置入口：`[visual] provider=http` + `SISYPHUS_VISUAL_*`（见 `config.example.toml` / `book/src/configuration.md`）。
- 最小离线验证：`justrust test -p sisyphus-types --lib test_apply_env_overrides_visual_config`、`justrust test -p sisyphus_visual --lib provider_from_config`（exit_code=0，见 `run.log`）。

## 解除阻塞所需输入
- 可访问的 OpenAI-compatible vision endpoint（或兼容网关）与 API key。
- 至少 1 组真实图片样本 + 期望观察点（prompt/预期元素）。

## 解除阻塞后的最小验收
1. 配置 `provider="http"` + endpoint/model/api_key（或 env）。
2. 跑 `docs/runbooks/visual-vlm-e2e-acceptance.md` 的 e2e 清单，产出 manifest/截图/日志证据。
3. 回填本目录 `run.log`/`summary.md`，仅在真实样本通过后去掉 BLOCKED。
