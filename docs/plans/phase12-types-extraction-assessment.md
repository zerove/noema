# Phase 12：sisyphus-types 剩余模块抽离评估（2026-12-31）

## 范围
- `strategy_weights.rs` (791 LOC)
- `meta_learner.rs` + `meta_learner/types.rs` (624+ LOC)
- `experience.rs` (925 LOC)
- `agent_channel.rs` (228 LOC)

## 依赖矩阵（源码级）

### strategy_weights.rs
- 依赖：`crate::meta_learner::LearningInsight`、`serde`、`std::collections::BTreeMap`
- 被依赖：`sisyphus-types` re-export；bridge/core/mem/tools 等通过 types 使用
- 结论：**不可单独先抽**（依赖 `LearningInsight`）。需先抽共享学习类型。

### meta_learner.rs (+ types)
- 依赖：`crate::{MetaLearningSample, ToolError, ToolResult}`、`tracing`、`serde`、`std::fs/path`
- 被依赖：`strategy_weights.rs`（LearningInsight）、types lib re-export、core/mem/tools
- 结论：可与 `strategy_weights` 作为同一“learning”域拆分；前置是把 `MetaLearningSample`/相关样本类型归属明确。

### experience.rs
- 依赖：`async_trait`、`crate::errors::TypesError`（即 types-error）、`serde`、`serde_json`、`std::collections`
- 被依赖：`sisyphus-mem`（存储/查询）、core/intel（trait/类型）、types re-export
- 结论：**候选可抽**（外部依赖少，主要是 types-error + serde/async_trait）。建议新 crate `sisyphus-experience`，types re-export 保兼容。

### agent_channel.rs
- 依赖：`crate::AgentMessage`、`crate::ToolResult`（types/types-error）
- 被依赖：core/tools-system（少量）
- 结论：**暂不抽（循环风险）**。若抽 `sisyphus-agent-channel`，该 crate 依赖 AgentMessage/ToolResult；而 AgentMessage 当前定义在 `types.rs`，`types` 若 re-export channel 又反向依赖。需先把 `AgentMessage`（及必要消息类型）迁到独立 crate 或并入 channel crate，再迁移 core/tools-system。

## 建议实施顺序

1. **P12-A（低风险）**：`experience.rs` -> `sisyphus-experience`（依赖仅 types-error/serde/serde_json/async-trait），types re-export。
2. **P12-B（中风险）**：抽 `sisyphus-learning-types`（`MetaLearningSample`/`LearningInsight`/`StrategyInsight`/`StrategyStats` 等纯类型），再抽 `sisyphus-meta-learner` 与/或 `sisyphus-strategy-weights`。
3. **P12-C（设计后实施）**：先定 `AgentMessage` 归属（新 `sisyphus-agent-message` 或并入 channel crate），再抽 `agent_channel`。

## 证据命令（本次评估）
- `sed -n '1,40p' crates/sisyphus-types/src/{strategy_weights,meta_learner,experience,agent_channel}.rs`
- `rg -n "crate::" crates/sisyphus-types/src/agent_channel.rs`
- `rg -n "sisyphus_types::(strategy_weights|meta_learner|experience|agent_channel|AgentMessage|ExperienceTuple|MetaLearner|FederatedStrategyWeights)" crates --glob '*.rs'`

## 未实施原因
- 本轮以低风险基线/文档为主；crate 拆分需按批次改 Cargo/调用方并过全量门禁，避免与并行工作冲突。
