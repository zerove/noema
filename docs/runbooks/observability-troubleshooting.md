# 可观测性排障手册（`:health` / 阶段成本指标 / OTEL）

> 范围：单节点/本地 bridge + TUI 的运行时可观测信号判读。集群控制面、WebUI 面板与
> Prometheus 告警规则不在本文件内。
> 事实来源：`crates/sisyphus-bridge/src/http/`（健康与指标端点）、
> `crates/sisyphus-metrics/src/lib.rs`（阶段快照与指标名）、
> `crates/sisyphus-cli/src/tui/`（`:health` / `:cogsum` 渲染）、
> `crates/sisyphus-bridge/src/main.rs`（OTEL 初始化）。
> 阈值、字段与路径以代码为准；变更时同步更新本文件。

## 1. 先看哪里（观测面总览）

| 信号 | 入口 | 回答的问题 | 备注 |
|---|---|---|---|
| 存活 | `GET /health/live` | 进程是否还在响应 | 恒 200，不检查依赖；适合 K8s livenessProbe |
| 兼容健康 | `GET /health` | 旧探针兼容 | 200 `{"status":"SERVING","version":...}`，不做深度检查 |
| 就绪 | `GET /health/ready` | 关键依赖是否就绪 | 全部 OK → 200；任一 degraded → 503；**不含** `token_budget` 维度 |
| 深度健康 | `GET /health/deep` | 各组件状态（含 token 预算） | 200 全 OK / 207 降级；TUI `:health` 主数据源 |
| 阶段成本快照 | `GET /api/cognitive/stage-metrics` | predict / execute / reflect / evolve 的 count、累计耗时、估算 token | 进程内原子计数，重启归零；TUI `:health` / `:cogsum` 都拉 |
| 运维文本指标 | `GET /api/metrics`（HTTP REST 端口） | 手写 Prometheus 文本：HTTP / SSE / chaos / token budget / executor / 阶段快照 | 不依赖 `metrics` crate 记录器；指标列表见 `book/src/rest-api.md` |
| 共享 HTTP 客户端 | `GET /api/http-client/stats` | 共享 HTTP client 的请求 / 错误 / 在途 / 关闭 / uptime | TUI `:health` 顶栏展示 |
| 认知健康摘要 | `GET /api/cognitive/summary` | 跨会话聚合的偏差 / 置信度 / 决策分布 / token 成本 | TUI `:cogsum` 主数据源 |
| 异常明细 | `GET /api/anomaly?sop_id=<id>` | 认知循环写入 `anomaly_log` 的异常 | 来源 `AnomalyDetector::observe`；`sop_id` 参数必填 |
| SSE 健康 | `GET /api/events/health` | 重放缓冲 `buffered / capacity / latest_id / boot_epoch` | `boot_epoch` 变化 = bridge 重启过 |
| Prometheus 导出 | `http://<host>:<metrics.prometheus_port>/metrics`（默认 9100） | `metrics` crate 宏记录的指标（含 `cognitive_loop_*{sop_id,stage}` 等） | 与 `/api/metrics` 是两套端点，见 §3.3 |
| TUI | `:health` / `:cogsum` | 面板化展示上述端点 | `:health` 内 `r` 刷新、Esc 关闭 |

> 鉴权：`/health*`、`/api/metrics`、`/api/http-client/stats`、`/api/events/health` 在公开路由；
> `/api/cognitive/*` 等位于受保护路由（启用 JWT 时需带 token；TUI 通过 `with_bearer_auth` 自动附加）。
> `/api/cognitive/*` 多数端点支持可选请求头 `X-Sisyphus-Workspace-Id`（缺省按 `default` 项目）。

## 2. 健康端点与 `:health` 判读

### 2.1 判定规则（`health_deep_assess`）

| 组件 | ok | degraded / absent | 是否影响 `all_ok` |
|---|---|---|---|
| `session_db` | 文件存在，或父目录存在 | `degraded`：两者都不存在 | 计入 |
| `shared_http` | 存在（桥接模式下持有共享 HTTP client） | `absent`：未持有（CLI 模式预期） | **不计入**（absent 不是降级） |
| `kernel` | 恒为 `ok`（构造期注入，占位检查） | — | 计入 |
| `token_budget`（仅 `/health/deep` 有） | 无 cap（unbounded）或使用率 < 90% | `degraded`：已耗尽（`exhausted=true`）或 `usage / cap >= 0.9` | 计入 |

- `/health/ready` 调用 `health_deep_assess(..., None)`：**不包含 `token_budget`**。
- 因此「`/health/deep` 返回 207 degraded，但 `/health/ready` 仍 200」在仅 token 预算降级时是预期行为，不是探针不一致。
- `/health/deep` 响应体：`{"status":"ok"|"degraded","version":"...","components":{...}}`；
  降级返回 207 Multi-Status（不是 503）。`components` 内 `token_budget` 附带 `usage` / `cap` / `exhausted`。

### 2.2 `:health` 面板

- 数据来源：`GET /health/deep`（接受 200 与 207）+ best-effort `GET /api/cognitive/stage-metrics`
  + best-effort `GET /api/http-client/stats`。
- 顶栏：`Overall: OK|DEGRADED (<status>)`；`Shared HTTP: req=... err=... in_flight=... shutdowns=... (uptime Ns)`；
  `Token budget: <status> usage=.../cap... remaining=...`；`Last refresh: Ns ago (r: refresh, Esc: close)`。
- 组件表按 `ok → absent → degraded` 排序，`degraded` 标红；`session_db` 显示 `path`，
  `token_budget` 显示 `usage/cap`，其余显示 JSON。
- 判定口径：优先取顶层 `status`（`ok` → OK，`degraded` → DEGRADED），缺失时按组件推导
  （`absent` 不算降级）。

## 3. 阶段成本指标判读

### 3.1 `/api/cognitive/stage-metrics`

响应固定四行（顺序 predict / execute / reflect / evolve；未发生则全 0）：

```json
{"stages":[{"stage":"predict","count":0,"duration_seconds_total":0.0,"tokens_total":0}]}
```

实际响应含四个阶段各一行。字段口径：

- `count`：阶段进入次数（每次认知迭代每阶段 +1，由 `CognitiveStageGuard` 离开阶段作用域时记录）。
- `duration_seconds_total`：阶段耗时累计（秒；微秒精度存入进程内原子计数）。
- `tokens_total`：LLM 阶段 token **估算值**（`payload 字节数 / 4`，payload 不可见时用
  `DEFAULT_ESTIMATED_TOKENS_PER_CALL = 2000`）。
  - 只有 `predict` / `reflect` 会写入四阶段快照；`critique` 的 token 计入 token 预算用量
    （`/api/metrics` 的 `sisyphus_token_budget_usage`），但**不在**四阶段快照中；
    `execute` 阶段目前不产生 LLM token 记录（恒 0 属正常）。
- 进程内聚合、全局共享（不带 `sop_id` 标签，避免高基数）、**重启归零**、无持久化。
- 同源数据在 `/api/metrics` 中为 `sisyphus_cognitive_stage_executions_total{stage="..."}`、
  `sisyphus_cognitive_stage_duration_seconds_total{stage="..."}`、
  `sisyphus_cognitive_stage_tokens_total{stage="..."}`。

### 3.2 `:cogsum` 判读

- 数据来源：`GET /api/cognitive/summary?limit=1000`（+ 可选 `sop_id`）与 `/api/cognitive/stage-metrics`。
- 摘要字段：`total_decisions`、`step_count`、`reflection_count`、`avg_deviation`、`avg_confidence`、
  `avg_stability`、`avg_info_gain`、`total_token_cost`、`decision_counts`、时间窗
  `first_timestamp_ms` / `last_timestamp_ms`。
- TUI 健康判定（`renders.rs`）：
  - `NO DATA`：`total_decisions == 0`；
  - `STABLE`：`avg_deviation < 0.3 && avg_confidence >= 0.6`；
  - `CAUTION`：`avg_deviation < 0.6 && avg_confidence >= 0.4`；
  - `DRIFTING`：其余。
- 摘要来自持久化的认知决策历史；`NO DATA` 常见于未跑过认知决策，或 `sop_id` 过滤不匹配。

### 3.3 `/api/metrics` 与 Prometheus 导出端口（9100）

两套独立端点，排障时不要混淆：

| 端点 | 实现 | 主要指标 |
|---|---|---|
| `GET /api/metrics`（REST HTTP 端口，默认 8080） | 手写文本（`sse_handlers/ops.rs`） | `sisyphus_http_*`、`sisyphus_uptime_seconds`、`sisyphus_sse_connections_active`、`sisyphus_chaos_faults_total`、`sisyphus_anomaly_log_entries`、`sisyphus_token_budget_*`、`sisyphus_executor_*`、`sisyphus_cognitive_stage_*{stage}` |
| `GET http://<host>:<prometheus_port>/metrics`（默认 9100） | `metrics-exporter-prometheus`（`init_metrics` 安装） | `metrics` crate 宏记录的指标：`cognitive_loop_iterations_total`、`cognitive_loop_stages_total{sop_id,stage}`、`cognitive_loop_stage_duration_seconds`、`cognitive_loop_stage_tokens_total`、`sop_executions_total` 等 |

- `init_metrics` 的返回值在 bridge 中被 `let _ =` 忽略：若 9100 端口被占用，Prometheus 导出端口起不来，
  但 `/api/metrics` 仍可用（手写端点不依赖记录器）。9100 连不上时先查端口冲突，不要直接判 bridge 故障。
- bridge 的 tracing 订阅者先于 `init_metrics` 初始化，因此 `init_metrics` 内的 tracing 初始化会因全局
  subscriber 已存在而失败（同样是 `let _` 忽略）；bridge 实际日志过滤由 `RUST_LOG` 决定，默认 `info`。

## 4. OTEL 判断口径

### 4.1 配置

```toml
[metrics.opentelemetry]
enabled = false            # 默认 false；必须为 true 才会初始化导出
endpoint = "http://localhost:4317"
service_name = "sisyphus-bridge"
sample_rate = 1.0          # 0.0 - 1.0
```

环境变量：`SISYPHUS_METRICS_OTEL_ENABLED`、`SISYPHUS_METRICS_OTEL_ENDPOINT`、
`SISYPHUS_METRICS_OTEL_SERVICE_NAME`、`SISYPHUS_METRICS_OTEL_SAMPLE_RATE`。

### 4.2 采样映射（bridge `main.rs`）

| `sample_rate` | Sampler | 含义 |
|---|---|---|
| `>= 1.0` | `AlwaysOn` | 全部导出 |
| `<= 0.0` | `AlwaysOff` | 已初始化但**不导出任何 span** |
| `(0, 1)` | `TraceIdRatioBased(rate)` | 按 trace id 比例采样（整条 trace 一致，子 span 继承父决策） |

启动日志判断：

- 启用：`OpenTelemetry initialized: endpoint=<ep> sample_rate=<rate>`
- 未启用：`OpenTelemetry disabled (enable via config metrics.opentelemetry.enabled=true)`

### 4.3 导出内容与排障

- 通过 `tracing-opentelemetry` layer 把 `tracing` span 转 OTEL span，OTLP gRPC 导出到 `endpoint`，
  resource 含 `service.name` 与 `service.version`。
- 已布的 span 名：`cognitive_loop`（字段 `sop_id`、`iteration`）、`reflection`、`evolution`，
  以及 `simulate`、`execute_with_context`、`reflect_on_trace` 等 info 级 span。
- 日志过滤：`RUST_LOG`（未设时默认 `info`）；`info_span!` 在 `info` 级别可见。
- 看不到 trace 时按序检查：
  1. `enabled` 是否为 true（看启动日志是否打印 `OpenTelemetry initialized`）；
  2. `sample_rate` 是否为 `0`（`AlwaysOff` 仍会打印 initialized 日志）；
  3. endpoint 是否从 bridge 所在网络可达（gRPC/tonic，默认 4317）；
  4. `RUST_LOG` 是否把 `info` 级 span 过滤掉；
  5. 只有实际跑过认知循环才会出现 `cognitive_loop` / `reflection` / `evolution` span。
- OTEL 与 `/api/metrics`、阶段快照互不影响：OTEL 关了不影响本地指标，OTEL 开了也不会改变
  `/api/metrics` 内容。

## 5. 常见症状 → 检查路径

| 症状 | 先查 | 判读 |
|---|---|---|
| `:health` 显示 DEGRADED（207） | 组件表 | `session_db degraded` → 检查 `path` 及父目录是否存在；`token_budget degraded` → 看 usage/cap 是否 ≥90% 或 exhausted；`shared_http absent` 不会导致 degraded |
| `/health/ready` 503，但 `/health/live` 200 | `/health/ready` 的 `components` | 关键依赖（session_db 等）degraded；进程活着但不该接流量 |
| `/health/deep` 207 而 `/health/ready` 200 | `components.token_budget` | 预期差异：readiness 不含 token_budget；预算降级不会摘流量 |
| token budget exhausted / 高使用率 | `/api/metrics` 的 `sisyphus_token_budget_usage/capped/exhausted/remaining`；`:health` 顶栏 | 配置 `cognitive_loop.token_budget.cap` 与 `reserve_ratio`；耗尽后 critique 等 LLM 阶段会被跳过 |
| 阶段指标全 0 | 是否重启过 bridge、是否跑过认知循环 | 计数为进程内快照，重启归零；未执行认知循环则为 0（非 bug） |
| `execute` 的 `tokens_total` 恒 0 | §3.1 口径 | 目前仅 `predict` / `reflect` 写入四阶段 token；属已知口径 |
| `:cogsum` 显示 NO DATA | `GET /api/cognitive/summary?limit=1000` | 无持久化认知决策记录，或 `sop_id` 过滤不匹配 |
| `:cogsum` 显示 DRIFTING / CAUTION | `avg_deviation` / `avg_confidence` | 对照 §3.2 阈值；跨会话聚合，先确认时间窗与样本量 |
| `/api/anomaly` 为空 | 是否触发过异常检测 | 读 `anomaly_log`（有界），仅包含运行时检测到的异常；缺 `sop_id` 参数会 400 |
| SSE 断线后状态异常 | `/api/events/health` 的 `replay` | `boot_epoch` 变化 = bridge 重启；`buffered == capacity` 说明重放窗口已满（更早事件不可重放）；`latest_id` 为最新序号 |
| 9100 `/metrics` 无响应但 `/api/metrics` 正常 | `metrics.prometheus_port` 是否被占用 | `init_metrics` 失败被忽略；改端口或释放占用 |
| 无 OTEL trace | §4.3 五步检查 | 先看启动日志与 `sample_rate` |
| TUI `:health` 一直 connecting / missing fields | bridge REST 可达性、JWT、bridge 版本 | 仅 200/207 才解析；旧 bridge 缺 `/api/cognitive/stage-metrics` 或 `/api/http-client/stats` 时对应区块为空但不阻塞 |

## 6. 边界与限制

- 阶段快照是**进程内全局聚合**（无 `sop_id` 维度），重启归零；要按 SOP 维度看，用 Prometheus 导出端点的
  `cognitive_loop_stages_total{sop_id,stage}`（需 9100 可达）。
- `/api/metrics` 的 `sisyphus_cognitive_stage_*` 与 `/api/cognitive/stage-metrics` 同源
  （`cognitive_stage_snapshot()`），数值应一致；不一致说明进程不同或 bridge 版本不同。
- token 口径不同：`sisyphus_token_budget_usage` 包含所有 LLM 阶段（含 `critique`、预测固定估算等），
  阶段快照的 `tokens_total` 只汇总四阶段且仅 `predict` / `reflect` 有记录。
- 本手册只做判读说明，不改变任何默认策略或阈值。
