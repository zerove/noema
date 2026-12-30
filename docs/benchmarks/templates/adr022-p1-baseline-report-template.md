# ADR-022 P1 基线报告（模板）

> 使用方式：复制为 `docs/benchmarks/cognitive-stage-baseline-<YYYY-MM-DD>-<commit>.md`
> 或按实验命名，填写后在 `docs/benchmarks/README.md` 的历史基线索引追加一行。
> 本模板用于**对比判据与准入证据**，不改变默认策略；不实现自适应配额。

## 元数据

- captured_at_utc:
- commit:
- branch:
- 对比基线（commit / 文件）:
- 环境：`rustc --version`、`CARGO_BUILD_JOBS`、机器/内核
- 采集命令：`make cognitive-stage-baseline`（或 `OUT=... scripts/cognitive-stage-baseline.sh`）

## 固定条件（对比时必须一致）

- 样本矩阵：5 样本 `accept / reject / converge / pivot-recovery / non-converged`
- 预算设置：默认 uncapped；如开启 cap，记录 `cap` / `reserve_ratio`
- Predictor/reflection：mock（不得与真实 LLM 混用）
- 策略开关：默认 off / 实验配置（写明名称与取值）
- 数据与 seed：固定夹具；注明 commit（当前基线无随机 seed，如引入需记录）

## 结果摘要

| 指标 | 基线 | 候选 | 变化 | 判定 |
|---|---:|---:|---:|---|
| success_rate（converged_count / sample_count） | | | | |
| 总 token_usage | | | | |
| 最大迭代次数 | | | | |
| token_exhausted_count | | | | |
| 逐样本收敛状态一致（是/否） | | | | |

原始 JSON 摘要（粘贴 `COGNITIVE_STAGE_BASELINE_MULTI` 等输出行）：

```json
```

## 对比判据（Draft，未冻结）

**准入通过（需全部满足）**

- 成功率不得下降：`converged_count(candidate) >= converged_count(baseline)`；
  任一逐样本不得从 `converged=true` 变为 `false`。
- 收敛迭代数不得增加：`iterations(candidate) <= iterations(baseline)`（逐样本）。
- 阶段成本：总 `token_usage` 增幅 `<= +5%`；阶段耗时
  （`cognitive_loop_stage_duration_seconds` 的 sum/count 或等价快照）增幅 `<= +10%`。
- 预算耗尽：`token_exhausted_count(candidate) <= token_exhausted_count(baseline)`。
- 稳定性：同一候选至少重复采集 2 次，成功率与迭代数一致，token 用量波动 `±5%` 内。
- 观测完整性：阶段指标 toast/记录无缺失；任何失败、超时、观测缺失视为不通过。

**警告（不阻塞但需在评审说明）**

- `token_usage` 增幅 `+5%..+10%`，或单样本迭代 `+1` 且成功率不降；
- 阶段耗时增幅 `+10%..+20%`。

**失败（阻塞）**

- 成功率下降或出现收敛样本退化；
- `token_usage` 增幅 `> +10%`；
- 新增 `token_exhausted=true`、运行失败/超时、或阶段观测链路缺失。

> 判据需在 P1 自适应配额实施前由评审冻结；后续调整需写入 ADR-022 或评审记录，
> 不得在看到候选结果后临时放宽。

## 结论与备注

- 是否可作为 P1 实现评审的入口证据：
- 限制 / 已知噪音：
- 后续动作：
