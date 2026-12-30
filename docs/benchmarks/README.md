# Benchmarks / 评测记录

本目录存放可复现的基线与检索评测记录。数值以对应日期的实跑报告为准；本 README 只给入口命令与产物约定。

## ADR-022 P1：固定预算/阶段成本基线（不启用自适应配额）

入口：

```bash
make cognitive-stage-baseline
# 或指定输出
OUT=docs/benchmarks/cognitive-stage-baseline.local.md ./scripts/cognitive-stage-baseline.sh
```

产物：
- 默认输出：`/tmp/opencode/cognitive-stage-baseline-<YYYY-MM-DD>-<commit>.md`（脚本会打印路径）
- 纳入仓库的记录：`docs/benchmarks/cognitive-stage-baseline-<YYYY-MM-DD>-<commit>.md`（与默认输出同名，可直接 `cp` 归档并在下方索引追加一行）

覆盖内容（由脚本固定口径执行）：
- `sisyphus-metrics` 阶段指标 smoke
- `sisyphus-core` 固定样本基线 / 多样本矩阵 / 静态 cap 对照 / 候选 cap 对照 / 图规模 / 失败模式
- `sisyphus-tools-llm` mock retry/timeout 基线（`--ignored`）

说明：该基线用于 P1 准入证据（成功率、收敛迭代数、阶段成本/偏差/token 快照）。在未满足 ADR-022 门槛前，不实现 predict/reflect/evolve 自适应配额。

### 历史基线索引

| 日期 (UTC) | commit | 文件 | 说明 |
|---|---|---|---|
| 2026-12-19 | `f3926635` | `cognitive-stage-baseline-2026-12-19-f3926635.md` | 首个 P1 可观测基线：5 样本矩阵 + static cap 对照 |
| 2026-12-19 | `0db2a967` | `cognitive-stage-candidate-cap-2026-12-19-0db2a967.md` | 候选 cap（4096/8192/16384, reserve=0.1）对照 |
| 2026-12-19 | — | `cognitive-stage-cap-decision-2026-12-19.md` | static cap 决策记录（证据链汇总） |
| 2026-12-21 | `78edaed0` | `cognitive-stage-baseline-2026-12-21-78edaed0.md` | 固定样本基线实跑归档 |
| 2026-12-21 | `3ef74bb3` | `cognitive-stage-baseline-2026-12-21-3ef74bb3.md` | 固定样本基线（含图规模样本） |
| 2026-12-21 | `32836cde` | `cognitive-stage-baseline-2026-12-21-32836cde.md` | 固定样本基线实跑归档 |
| 2026-12-21 | `90af622b` | `cognitive-stage-baseline-2026-12-21-90af622b.md` | 固定样本基线实跑归档 |

数值以各文件原始 JSON 行为准；新基线按同一命名约定归档后在此表追加行。

对比判据（Draft，未冻结）与报告字段见
[`templates/adr022-p1-baseline-report-template.md`](./templates/adr022-p1-baseline-report-template.md)：
成功率不降、收敛迭代数不增、总 token 增幅 `<=+5%`、阶段耗时 `<=+10%`、
`token_exhausted_count` 不增、重复采样稳定；任何不满足或观测缺失即不通过。

## ADR-022 P3：SOP/任务检索 A/B harness（不改变生产路径）

本地词法/原型 scorer（无需外部凭据）：

```bash
make sop-embed-eval                         # ground_truth_42.json, 默认 codec=name_hash
make sop-embed-eval-heldout                  # 同义改写 held-out
make sop-embed-eval-task-heldout             # 人工任务描述 -> 技能 held-out
SOP_CODEC=token_overlap make sop-embed-eval-task-heldout
```

外部 embedding scorer 对照（需要你提供向量；不内置凭据）：

```bash
# 1) 生成 query/corpus 向量（示例：OpenAI-compatible embeddings；脚本会为 truth 中的 catalog+queries 全量生成向量）
python3 scripts/sop_embed_vectors_from_openai.py \
  --truth evals/task_skill_retrieval_manual.json \
  --endpoint "$OPENAI_BASE_URL/v1/embeddings" \
  --model "$EMBEDDING_MODEL" \
  --api-key-env OPENAI_API_KEY \
  --out /tmp/opencode/task-skill-heldout.vectors.json

# 2) 用 external codec 跑 A/B（eval 侧按 --split 过滤）
python3 evals/sop_embed_eval.py \
  --truth evals/task_skill_retrieval_manual.json \
  --codec external \
  --vectors /tmp/opencode/task-skill-heldout.vectors.json \
  --k 5 --split heldout
```

实验记录模板：落盘前复制
[`templates/adr022-p3-external-embedding-report-template.md`](./templates/adr022-p3-external-embedding-report-template.md)，
记录数据/切分（含 provenance 与泄漏检查）、scorer/model、原样命令、向量 sha256、
hit@k / mAP@k、相对词法基线差值，以及 ADR-022 P3 准入门禁逐项对照
（真实 embedding 对照 + 真实任务/改写查询 held-out + 真实 held-out DAG +
任务级成功 A/B + 护栏；未满足项必须列全；门禁未全部满足前不得建议接入 `predict_phase`）。

相关 schema/smoke（只读契约）：

```bash
make sop-embed-pipeline-smoke
make p3-schema-smoke
```
