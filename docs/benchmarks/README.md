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
- 默认输出：`/tmp/opencode/cognitive-stage-baseline-<commit>.md`（脚本会打印路径）
- 纳入仓库的记录：`docs/benchmarks/cognitive-stage-baseline-YYYY-MM-DD-<commit>.md`

覆盖内容（由脚本固定口径执行）：
- `sisyphus-metrics` 阶段指标 smoke
- `sisyphus-core` 固定样本基线 / 多样本矩阵 / 静态 cap 对照 / 候选 cap 对照 / 图规模 / 失败模式
- `sisyphus-tools-llm` mock retry/timeout 基线（`--ignored`）

说明：该基线用于 P1 准入证据（成功率、收敛迭代数、阶段成本/偏差/token 快照）。在未满足 ADR-022 门槛前，不实现 predict/reflect/evolve 自适应配额。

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

报告模板建议（落盘到 `docs/benchmarks/`）：
- 数据集/切分（文件名、条目数、split）
- codec/model（name_hash / token_overlap / external:<model>）
- 命令（原样）
- 指标：hit@k、mAP@k（脚本输出）
- 结论：是否优于词法基线；是否满足 ADR-022 P3 准入（真实 embedding 对照 + 真实任务/改写查询 held-out + held-out DAG）
- 限制：是否使用真实 embedding、是否覆盖 held-out DAG、是否存在数据泄漏风险

相关 schema/smoke（只读契约）：

```bash
make sop-embed-pipeline-smoke
make p3-schema-smoke
```
