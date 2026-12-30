# 性能

Sisyphus 包含多项性能优化。

## 流水线批处理

节点根据历史执行时间进行自适应批次执行：

- 快速节点（<50ms）：较大批次（1.5x）
- 慢速节点（>500ms）：较小批次（0.7x）
- 中等节点：保持当前批次大小

## 输出去重缓存

`OutputCache` 存储内容哈希索引的结果，避免重复执行相同计算：

- 1000 条目容量
- 基于内容哈希（确定性）
- 达到容量自动逐出

## 上下文压缩

大上下文值自动压缩：

- 字符串超过阈值：截断并加标记
- 对象超过 10 个键：仅保留前 10 个键

## 执行性能分析器

跟踪每个节点的执行指标：

- 按节点类型的平均时长
- 缓存命中率
- 最慢节点列表

## 基准测试

```bash
cargo bench -p sisyphus-core
```

基准结果存储在 `target/criterion/`，包含以下 benchmark 组：

| 组 | 覆盖内容 |
|--------|--------------|
| `dag_execution` | v1 Executor 链式 DAG 执行（5/10/20 节点） |
| `wasm_execution` | WASM 沙箱单节点执行 |
| `mfs_storage` | 存储层 set/get（小/10KB/100KB） |
| `v2_adaptive_depth` | 自适应深度控制（收敛/平台期检测） |
| `v2_anomaly_detector` | 异常检测器（观测/报告） |
| `v2_branch_predictor` | 并行分支预测器构造 |

最新基线数据见 `docs/benchmarks/v2-baseline-2026-08-09.md`（均值与 95% 置信区间），历史基线见 `docs/benchmarks/v2-baseline.md`。修改性能关键路径后运行 `make perf-analyze` 对比基线并预警超过 5% 的回归。

## 性能调优

### 缓存调优

`OutputCache` 的逐出策略与容量可针对不同工作负载调优。

| 参数        | 默认值 | 说明                          | 建议                     |
|------------------|---------|--------------------------------------|------------------------------------|
| 缓存容量   | 1000    | 逐出前的最大条目数          | 重复工作负载时增大 |
| 上下文阈值 | 4096 | 触发压缩前的字节数 | 内存受限时减小 |
| 批次基数 | 4       | 初始流水线批次大小          | 高吞吐时增大       |

**权衡**：更大的缓存以减少重复执行为代价占用更多内存。通过性能分析器监控缓存命中率。命中率低于 60% 时考虑增大容量。超过 95% 时减小容量可释放内存且不影响性能。

### Sandboxd 模式选择

沙箱守护进程（`sandboxd`）可运行在两种模式：

| 模式       | 延迟 | 隔离 | 使用场景                     |
|------------|---------|-----------|------------------------------|
| **嵌入式** | ~50µs  | 进程   | 开发、可信工作负载 |
| **守护进程** | ~500µs | 容器 | 生产、不可信代码     |

- **嵌入式**在进程内实例化 Wasm 运行时。延迟最低，但无容器级隔离。适合开发与 CI。
- **守护进程**通过 gRPC 与单独的 `sandboxd` 进程通信。每次调用延迟更高，但提供容器级沙箱。

在 `Config.tool_executor` 中通过配置工具执行器切换模式。守护进程模式是生产部署的默认。

### 并发任务调优

```toml
# config.toml
[cognitive_loop]
max_iterations = 30           # 认知迭代次数上限
convergence_threshold = 0.15  # 偏差低于此值时停止（仅能比自适应档位更严）
```

注：`ParallelBranchPredictor` 已移除（从未接入生产循环，见 ADR 005 修订）。
DAG 节点级并发由 `[executor] max_concurrent_tasks` 控制。

调优指南：

- **max_concurrent_tasks**：CPU 密集型工作负载设置为 CPU 核心数。I/O 密集（LLM 调用）时，更高值（8-16）可提升吞吐量。
- **max_iterations**：更低的值降低最坏情况延迟。更高的值提升收敛质量。
- **convergence_threshold**：更严格（更低）的阈值提升输出质量，但需要更多迭代。
  实际生效值 = `min(自适应档位, 本值)`，自适应档位由 `ComplexityAnalyzer`
  按复杂度给出（Low 0.2 / Medium 0.05 / High 0.01 / Ultra 0.005）。
  因此**本值只能收紧、不能放宽**：设为 `0.0` 表示完全采用自适应档位。

使用 `RUST_LOG=sisyphus_core=info` 通过 tracing spans（`predict`、`execute`、`reflect`、`evolve`）监控认知循环性能。
## 单机测量与回归门禁

| 脚本 | 用途 | 产物 | CI 接线 |
|---|---|---|---|
| `scripts/single-node-bench-sample.sh` | CLI / bridge 采样（n/min/p50/p95/avg/max） | JSON | — |
| `scripts/perf-regression-check.sh <cli\|bridge>` | 与基线阈值对比，超阈值退出非零 | 文本 / JSON | nightly `perf-regression` |
| `scripts/measure-tui-first-frame.sh [bin] [samples]` | 伪终端测 TUI 首帧（进程启动 → 首帧可见） | `docs/benchmarks/tui-first-frame/*.json` | nightly `tui-first-frame` |
| `scripts/measure-bridge-startup.sh` | bridge 启动分段（`startup_phase_*_ms`）与端到端就绪耗时 | JSON | — |
| `scripts/long-run-stability.sh [minutes]` | 长窗口 RSS / 句柄 / 线程采样 + 周期性只读负载 | `docs/benchmarks/long-run/<date>-<commit>/` | nightly `long-run-stability` |
| `scripts/quality-metrics-collect.sh` | 质量指标快照（bridge `llm_*` + 任务级聚合） | `docs/benchmarks/quality-metrics/*.json` | — |
| `scripts/evals-ci-run.sh [cases]` | evals 稳定子集（mock LLM，无外部依赖） | `docs/benchmarks/evals-ci/*.json` | ci `evals-ci` |

本地快速跑：

```bash
make perf-regression      # CLI 性能回归门禁
make perf-tui             # TUI 首帧测量
make long-run-stability   # 10 分钟长窗口稳定性
make eval-ci              # evals 稳定子集
./scripts/quality-metrics-collect.sh
```

口径约定：样本缺失时指标记 `null`（不伪造 0）；长窗口结论只覆盖**实际监测时长**，不外推到未测区间。

## 性能门禁分层与处置

性能门禁分两层：**阻塞门禁**（失败即 CI 红）与**观察项**（只告警，不阻塞合并）。
阈值与脚本行为以 `CONSTRAINTS.md §2` 与基线 JSON 为唯一来源，本表只说明分层与处置约定。

### 阻塞门禁（nightly）

| Job | 命令 / 脚本 | 失败条件 |
|---|---|---|
| `perf-regression` | `scripts/perf-regression-check.sh cli` / `bridge` | 任一指标超过 `docs/benchmarks/perf-regression-baseline-2026-11-10.json` 的 `thresholds` → 非零退出 |
| `http-client-bench` | `cargo run --release -p eval-runner --bin http-client-bench` | 共享 client 加速比 < 1.5x，或相对上次基线 < 0.8x；历史 `.sisyphus/eval-history/*.jsonl` 经 actions/cache 在 nightly 间传递（不入库） |

同属 nightly 的 `tui-first-frame`（`docs/benchmarks/tui-first-frame/*.json`）与
`long-run-stability`（`docs/benchmarks/long-run/<date>-<commit>/`）是**测量归档**：
产物上传 artifact 供发布前对比，不做阈值判定（脚本自身报错仍会使 job 红）。

### 观察项（ci.yml，非阻塞）

- `bench-core` 在每次 push/PR 运行 `cargo bench -p sisyphus-core --features sandbox`，
  与缓存的默认分支基线 `main-baseline` 做 `critcmp` 对比。
- 超过 5% 只输出 `::warning::`，**不使 job 失败**；无缓存基线（cache miss）时跳过对比步骤。
- 本地复现：`make bench-core`（输出 `target/criterion/`）或 `make perf-analyze`。

### 处置约定（人工跟踪，无自动升级脚本）

1. **单次 warning**：视为噪音/待观察，在 PR 或 issue 记录 benchmark 名称与变化幅度，不阻塞合并。
2. **同一 benchmark 连续 2 次运行仍 >5%**：开 issue，用 `make perf-analyze` 或本地 `critcmp`
   复现，附 `current` vs 基线数字与 commit；仍不改阈值。
3. **连续 3 次，或确认是功能性回归**（锁/分配/序列化/调度路径变更）：升级为阻塞项，
   先修复或回退；确需调整基线时只改 `docs/benchmarks/perf-regression-baseline-2026-11-10.json`
   唯一来源，并在 PR 说明理由。
4. **发布前对比**：使用已有脚本产出的 JSON 归档（TUI 首帧 `docs/benchmarks/tui-first-frame/`、
   CLI 启动 `docs/benchmarks/cli-startup-*`、bridge 运行时 `docs/benchmarks/bridge-runtime-snapshot-*`）核对趋势。
