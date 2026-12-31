# 视觉结构化输出 VLM 端到端验收包（无凭据可准备部分）

> 对应 TODO `#visual-structured-output`。当前状态：**BLOCKED** — 缺真实 VLM 凭据与真实样本。
> 代码侧 provider 配置接线已完成（2026-12-31）：`[visual]` / `SISYPHUS_VISUAL_*` 由 Bridge
> 传入 `KernelBuilder`，默认 `simulated` 保持离线；非法配置会使内核/桥接构造失败而非静默降级。
> 本文件固定验收清单、样本 manifest schema 与展示字段对照，凭据就绪后直接执行。

## 1. 已有离线契约（无需凭据，当前可复跑）

- 结构化响应 fixture：`crates/sisyphus-visual/tests/fixtures/vlm_structured_response.json`
  （`expected` + `display_contract`：result 字段 `description` / `detected_elements` / `confidence`，
  element 字段 `label` / `bounding_box` / `confidence`，bbox 归一化为 0..1）。
- 解析契约：`crates/sisyphus-visual/src/lib.rs::parse_visual_offline_fixture_contract`
  - 纯 JSON 或文本内嵌 JSON 都能解析（字符串内 `}` 不截断）；
  - 空 label、缺/非法 `bounding_box` 的元素被跳过；
  - 元素 `confidence` 缺失兜底 `0.9`；结果级 `confidence` 缺失取留存元素平均，无元素兜底 `0.9`；
  - 无 JSON 时回退原文描述 + 空元素 + `0.9`，不报错。
- HTTP 回环契约：`crates/sisyphus-visual/tests/integration_tests.rs::test_http_provider_offline_fixture_display_contract`
  - `HttpVlmProvider` → `parse_visual_content` → `VisualPerceptionManager` JSON 输出字段锁定展示字段。
- 复跑命令：
  ```bash
  cargo test -p sisyphus-visual --lib parse_visual
  cargo test -p sisyphus-visual --test integration_tests
  ```

## 2. 真实 e2e 前置清单（全部满足才可执行）

- [ ] **凭据与端点**：真实 OpenAI-compatible VLM 端点、API key、model 名；仅用环境变量注入，
      不写入仓库、不打印到日志/证据文件。
- ✅ **Provider 接线（已完成，2026-12-31）**：`[visual]`（`SISYPHUS_VISUAL_*`）由
      `crates/sisyphus-bridge/src/bridge_service/construction.rs` 传入
      `KernelBuilder::visual_config`，经 `VisualConfig::validate` + `provider_from_config`
      选择 provider；默认 `simulated` 不发起网络，非法配置直接返回错误。配置字段已同步
      `config.example.toml`、`apply_env_overrides()`、`book/src/configuration.md`。
      其余凭据/样本/展示条目仍需满足后才可执行真实 e2e。
- [ ] **真实 PNG 样本**：必须是真实 PNG（`VisualPerceptionManager::is_png` 为真）；非 PNG 会走
      占位模拟路径，不得当作真实结果。样本存放本地目录（如
      `/tmp/opencode/visual-e2e/<YYYY-MM-DD>/`），不入库。
- [ ] **本地样本 manifest**：按下节 schema 准备，记录 `image_sha256` 与期望断言。
- [ ] **驱动方式**：当前 `sisyphus-visual` 无 CLI 入口（`main.rs` 为占位）；使用临时本地 runner
      或新增 `#[ignore]` 集成测试读取环境变量，输出解析后的 `VisualAnalysisResult` JSON。
- [ ] **消费方确认**：bridge/webui 尚未发现对 `detected_elements` 的专门展示（见 §4）；
      执行输出至少应返回完整 JSON，专门展示如需要另立实现。

## 3. 本地样本 manifest schema

- Schema（Draft 2020-12）：`docs/plans/visual-e2e-manifest.schema.json`
- 最小示例（本地文件，不入库）：

```json
{
  "schema_version": 1,
  "captured_at": "2026-12-30T00:00:00Z",
  "provider": {
    "kind": "openai_compatible",
    "model": "<real-model-id>",
    "endpoint_host": "<host-only>"
  },
  "samples": [
    {
      "sample_id": "login-page-01",
      "image_path": "/tmp/opencode/visual-e2e/2026-12-30/login.png",
      "image_sha256": "<64-hex>",
      "prompt": "描述界面并标出可交互元素",
      "expected": {
        "min_elements": 2,
        "required_labels": ["登录按钮"],
        "bbox_normalized": true
      }
    }
  ]
}
```

校验建议：`python3 -m json.tool <manifest>` 至少保证 JSON 合法；正式执行时用
`jsonschema`（Draft 2020-12）或等价校验器校验。

## 4. 展示字段对照（消费方验收口径）

来源：`VisualAnalysisResult` / `DetectedElement`（`crates/sisyphus-visual/src/lib.rs`）与
fixture `display_contract`。

| 语义 | JSON 路径 | 类型/范围 | 展示/验收要点 | 当前消费方状态（待真实 e2e 确认） |
|---|---|---|---|---|
| 整体描述 | `description` | 非空字符串（回退时为原文） | 展示文本可读、无 JSON 残片 | 节点输出为 JSON 字符串；bridge/webui 专门展示待接线 |
| 元素列表 | `detected_elements` | 数组 | 逐元素渲染/可遍历；允许为空数组 | 同上 |
| 元素标签 | `detected_elements[].label` | 非空字符串 | 展示标签；空 label 应在解析层被过滤 | 同上 |
| 元素坐标 | `detected_elements[].bounding_box` | `[x1,y1,x2,y2]`，归一化 `0..1`，`x1<x2`、`y1<y2` | 叠加框/坐标展示须按图像宽高缩放；出现像素坐标或越界判失败 | 同上 |
| 元素置信度 | `detected_elements[].confidence` | `0..1` 有限数 | 展示数值；缺失兜底 `0.9` | 同上 |
| 整体置信度 | `confidence` | `0..1` 有限数 | 展示数值；缺失取元素平均/兜底 `0.9` | 同上 |

消费方确认步骤（真实 e2e 时执行）：

1. 通过 bridge/任务执行输出（或 webui 对应页面）触发 `NodeKind::VisualAnalysis`；
2. 确认输出可解析为上述 JSON，字段齐全且 bbox 归一化；
3. 记录展示路径（API 响应片段 / 页面截图或文本摘要）；若尚无专门展示，如实记录为
   “仅 JSON 输出可读，UI 展示未接线”，不宣称展示验收通过。

## 5. 验收清单（凭据就绪后逐项执行）

1. 准备真实 PNG 样本 + manifest；计算并核对 `image_sha256`。
2. 用真实凭据配置 `HttpVlmProvider`（或接线后的配置入口），调用 `analyze_image`；
   确认未走 “Simulated analysis” 占位路径（PNG magic + 非空真实响应）。
3. 校验响应：
   - HTTP 2xx；响应含 `choices[0].message.content`；
   - 解析成功且 `description` 非空；
   - `detected_elements.len() >= expected.min_elements`；
   - `expected.required_labels` 均出现（按展示口径可做大小写/空白规范化后比较）；
   - 所有 bbox 为 4 个有限数且在 `0..1`，满足 `x1<x2`、`y1<y2`；
   - 所有 confidence 为有限数且在 `0..1`；
   - 畸形元素跳过、缺省 confidence 兜底等离线契约仍成立。
4. 记录一次失败/异常响应（如超时或非 JSON content），确认错误可见（`VisualError` 而非静默空结果）。
5. 执行 §4 消费方确认，记录实际展示路径。
6. 归档证据到 `docs/benchmarks/vlm-e2e-<YYYY-MM-DD>-<commit>.md`（不包含密钥、不入库原始敏感图片）：
   - 日期 / commit / provider 类型与 model 名（不含 key）/ 样本 sha256；
   - manifest 期望与实际解析 JSON 摘要（元素数、bbox 合法性、confidence 范围）；
   - 展示确认结果与限制；
   - 结论：是否满足 `#visual-structured-output` 勾选条件（真实服务端到端 + 消费方展示）。
7. 更新 `TODO.md` 对应条目证据（仅当上述全部通过；否则保持未勾选并写明缺口）。

## 6. 当前不能宣称的部分

- 未执行真实 VLM 调用，不能宣称真实端到端通过；
- bridge/webui 无专门视觉展示时，不能宣称消费方展示确认通过；
- 离线 fixture 契约只证明解析与字段形状，不替代真实模型响应质量与真实图片验收。
