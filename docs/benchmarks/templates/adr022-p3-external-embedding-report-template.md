# ADR-022 P3 外部 Embedding 实验记录（模板）

> 仅记录离线 / 影子 / 真实 held-out 评测。合成、golden 或人工夹具结果**不能**
> 当作真实任务级证据；`predict_phase` 接入仍需满足
> `docs/plans/adr022-p3-evaluation-protocol.md` 的 Phase 2 与 D1-D4 门槛。

## 元数据

- experiment_id:
- captured_at_utc:
- commit:
- branch:
- operator:
- 目的（一句话）：

## 数据与切分

- truth 文件：`evals/...json`
- split：`heldout`（训练/调参不可见）
- 条目数：catalog=…，queries=…（计数以实跑输出为准）
- provenance：`synthetic` / `golden` / `real_production_heldout`（如实填写）
- 泄漏检查：是否共享目标文本/候选名/答案字段；如何排除

## Scorer / 模型

- codec：`external`
- provider / model（含版本或 rev）：
- 向量维度 / 归一化方式：
- query instruction prefix：有/无（如有，原文）
- 凭据与预算：仅记录环境变量名与预算上限，不记录值

## 命令（原样记录）

```bash
# 1) 向量生成（示例；按实际脚本/模型替换）
python3 scripts/sop_embed_vectors_from_openai.py \
  --truth evals/<dataset>.json \
  --endpoint "$OPENAI_BASE_URL/v1/embeddings" \
  --model "$EMBEDDING_MODEL" \
  --api-key-env OPENAI_API_KEY \
  --out /tmp/opencode/<dataset>.vectors.json

# 2) 外部向量评测
python3 evals/sop_embed_eval.py --truth evals/<dataset>.json \
  --codec external --vectors /tmp/opencode/<dataset>.vectors.json \
  --k 5 --split heldout

# 3) 词法基线（同数据集/切分）
python3 evals/sop_embed_eval.py --truth evals/<dataset>.json \
  --codec token_overlap --k 5 --split heldout
```

- 向量文件 sha256：
- 运行环境（Python/包版本或本地模型缓存 URL+rev）：

## 结果

| codec | hit@5 | mAP@5 | n |
|---|---:|---:|---:|
| none | | | |
| name_hash | | | |
| token_overlap（词法基线） | | | |
| external:<model> | | | |

相对词法基线：`Δhit@5=`，`ΔmAP@5=`。

## 准入门禁对照（ADR-022 P3）

- [ ] 真实 embedding scorer 对照词法基线（同一数据集/切分）
- [ ] 真实任务/改写查询 held-out A/B（非合成、非 golden 代答）
- [ ] 真实生产 held-out DAG（`provenance=real_production_heldout`，冻结元数据齐备）
- [ ] 任务级成功 A/B（按预注册协议 Phase 2；任务级成功为主指标）
- [ ] 护栏指标（延迟 / token 成本 / 错误率 / 回滚率）记录并对照阈值

未满足项（必须列全）：

-

## 结论

- 是否满足 P3 接入准入：否/是
- 是否建议接入 `predict_phase`：否（门禁未全部满足前必须为否）
- 限制与备注：
