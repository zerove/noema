# sisyphus-benchmark — 基准趋势跟踪

从 `sisyphus-types` 拆出的基准跟踪 crate：提供进程内基准计时、趋势持久化与基线回归对比。仅依赖 `sisyphus-types`。

## 关键类型

| 类型 | 说明 |
|------|-------------|
| `ContinuousBenchmark` | 基准运行器：记录结果、持久化趋势（`benchmarks.json`，原子写 + 存储锁）、按窗口查询、与基线对比 |
| `BaselineComparison` | 当前运行与历史基线（中位数）的对比结果（回归百分比与显著性） |
| `Timer` | 轻量进程内计时工具（`start` / `elapsed` / `elapsed_secs`） |

## 示例

```rust
use sisyphus_benchmark::ContinuousBenchmark;

let mut bench = ContinuousBenchmark::new(".omo/benchmarks");
bench.record_result(run)?;
let trend = bench.get_trend("dag_execution", 10);
```

## 测试

```bash
justrust test -p sisyphus-benchmark
```
