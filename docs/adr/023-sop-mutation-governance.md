# ADR-023: SOP Mutation — 失败模式驱动的候选突变与治理门禁

状态：**Accepted（Phase 1 已实现，2027-01-01；Phase 2/3 未启用，默认不改变认知循环行为）**
日期：2026-12-28（Phase 1 实施记录追加于 2027-01-01）
关联：ADR-022（P4 演进审计与回滚）、TODO「高级 SOP 演进: 失败模式库 → 智能图突变」
实现位置（现状）：`crates/sisyphus-intel/src/failure_pattern_evolver.rs`、`crates/sisyphus-intel/src/reflect.rs`、`crates/sisyphus-intel/src/topological_evolver.rs`、`crates/sisyphus-core/src/strategic_manager/cognitive_loop.rs`、`crates/sisyphus-roadmap/src/proposal_manager.rs`

## 背景与现状

现有认知循环的演进阶段已经有「失败 → 演进操作」的雏形，但链路尚未闭环：

- `FailurePatternLibrary` 只有内存态计数（`patterns` + `node_failure_counts`），
  无 `project_id`/`sop_id` 维度、无持久化，重启即丢；当前生产路径只在
  `pivot_reason` 出现时记一条 `LogicError`（`cognitive_loop.rs` 深度反思段），
  并没有消费完整 trace 中的失败分类。
- `FailurePatternEvolver::generate_evolution_ops` 目前只会产出
  `AdjustFuel` / `AddRetry`，且结果在 `evolve_phase` 里被格式化成文本提示
  拼到 `evolution_insights`，并未真正变成可审批、可回滚的图变更；
  其持有的 `base_evolver: TopologicalSOPEvolver` 目前还是 `dead_code`。
- 图变更本身已经支持 `EvolutionOp::{AdjustFuel, AddRetry, InsertNode,
  RemoveNode, SwapNodes}`（`topological_evolver.rs::apply_ops`），末尾检查
  DAG 成环，但缺少：
  - 变更来源与证据的持久化（哪条失败模式、哪些 trace 推出了这条 op）；
  - 操作前置条件与边界校验（重试嵌套、节点改名、`InsertNode` 的占位
    `tool_id`、`RemoveNode` 前后驱笛卡尔积重连、`SwapNodes` 破坏数据映射）；
  - 人工审批或自动准入策略；
  - 回滚单位与回滚证据；
  - 除 `verify_evolution` 的模拟概率/稳定性之外的回归门禁。
- 已有一套可复用的治理模式：`ProposalManager` 用项目命名空间的 state key
  持久化提案并支持 `Pending / Approved / Rejected` 状态转换；但它是路线图
  战略提案，不适用于 SOP 图突变。

## 决策

将「失败模式 → 图突变」改造为**先产出候选、再经过门禁、最后才落盘**的
受治理链路。默认不改变现有认知循环行为；新链路以独立类型/管理器实现，
在配置开关后启用。

### 1. 候选对象（Mutation Candidate）

一次突变不是裸 `Vec<EvolutionOp>`，而是一个可审计对象：

- 标识与作用域：`candidate_id`、`project_id`、`sop_id`、
  `base_graph_hash`（防止对旧基线重复应用）、`created_at`。
- 证据：失败模式键（节点名 + 类别）、出现次数与统计窗口、代表 trace 引用
  （至少包含失败节点与错误摘要，避免只存自由文本）、触发时的反思偏差。
- 变更：`ops: Vec<EvolutionOp>` 与预期效果（例如「降低超时类失败复发」）。
- 风险分级：`Low`（仅 `AdjustFuel`/`AddRetry` 等局部属性）/ `High`
  （`InsertNode`/`RemoveNode`/`SwapNodes` 等拓扑变化）。
- 生命周期状态：`Candidate → Validated → PendingApproval → Approved → Applied`
  以及 `Rejected` / `RolledBack` / `Superseded` / `Expired`。状态转换必须
  持久化且只允许单向前进（终态不再变更，回滚单独记事件）。

失败模式库按 `project_id + sop_id` 分桶持久化（复用 `StateStore` 命名空间），
候选生成只读取同一作用域内的统计，禁止跨项目聚合污染演进方向（与
ADR-004 的隔离约束一致）。

### 2. 三道门禁

1. **证据门禁**：同一 `(node, category)` 在窗口内达到最小出现次数
   （起始值 3，可配置），且来自真实 trace 记录；重复候选按
   `(sop_id, base_graph_hash, canonical_ops)` 去重并设冷却期，避免同一失败
   反复叠加重试包装。
2. **结构门禁**（纯函数、离线可测）：
   - 图不变量：DAG 无环、节点名唯一、边端点存在、节点数/预算上限；
   - 操作前置条件：目标节点存在、类型匹配、`AdjustFuel` 结果非负且有上限、
     `max_retries` 有上限、禁止对包装节点重复包裹、`RemoveNode` 不得删除
     入口/出口导致图失效；
   - `InsertNode` 不允许生产路径使用占位 `tool_id`（如 `generic_processor`）
     或 `after_node = "start"` 的猜测式插入；无法解析真实工具/数据映射时
     直接拒绝候选；
   - `SwapNodes` 必须先校验入边/出边数据映射兼容，否则拒绝。
3. **回归门禁**：
   - 候选必须能在固定的确定性回放/夹具上复现原失败，并在应用后不再复现；
   - 基线成功集不得回退（至少覆盖该 SOP 的历史成功样本与相关评测集）；
   - 既有 `verify_evolution` 的模拟成功率/稳定性只作为参考信号，不能单独
     作为准入依据；模拟失败或缺少基线时默认拒绝，而不是放行。
   - 回归通过的结果与所用夹具版本写入候选记录。

### 3. 审批、落盘与回滚

- **高风险变更必须人工审批**；审批人、时间、理由与当时图哈希写入候选记录。
- **低风险变更**（局部 `AdjustFuel`/`AddRetry`）可在配置开关开启后自动
  应用，但默认关闭；开启前必须先有固定预算/回归基准证据。
- 应用时保存 `before` 图（或等价的规范化快照）与 `after` 图哈希，图保存与
  状态更新需作为一个逻辑提交；失败则保持原图。
- 回滚以「单个候选」为单位恢复变更前图，写入 `RolledBack` 状态与原因；
  不要求整图历史无限保留，但至少要能在最近一次应用的候选上回滚。
- 审计记录通过 `StateStore` 按项目命名空间持久化（例如
  `sop_mutation:{sop_id}:{candidate_id}`），沿用 `ProposalManager` 的
  list/approve/reject 风格；重启后可列出待审批与已应用记录。

### 4. 可观测性与指标

候选生成/验证/批准/拒绝/回滚各阶段记录结构化日志与计数；至少能回答：

- 某条图变更由哪条失败模式与哪些证据触发；
- 变更后原失败类别的复发率、该 SOP 的成功率与回归集通过率；
- 被门禁拒绝的原因分布（结构非法、缺基线、回归回退、审批拒绝）。

指标进入既有 metrics/认知事件流，不引入隐式网络依赖，Mock/离线环境可运行。

## 分阶段实施

- **Phase 0（本 ADR）**：只记录设计与边界，不改生产行为。
- **Phase 1（最小切片）**：失败模式库作用域化与持久化；`MutationCandidate`
  类型 + 结构门禁纯函数 + 回归测试（拒绝占位插入/环/重复包裹等）。
- **Phase 2（审批与回滚）**：候选持久化、审批/拒绝/应用/回滚状态机；
  将 `FailurePatternEvolver` 的输出改为生成候选而不是文本提示；默认关闭。
- **Phase 3（受控自动应用）**：仅在配置开关 + 回归基准齐备后，对低风险
  操作开放自动应用，并记录可回滚审计。

### Phase 1 实施记录（2027-01-01）

- 模块：`crates/sisyphus-intel/src/sop_mutation.rs`（候选类型、风险分级、生命周期状态转换、结构门禁、`graph_config_hash`、`dedupe_key`）与 `crates/sisyphus-intel/src/failure_pattern_evolver.rs`（作用域化失败模式库 + `StateStore` 持久化 + 作用域候选生成）。
- 失败模式库：`FailureScope { project_id, sop_id }` 分桶；旧无作用域 API 保持默认作用域行为；`save_scope`/`load_scope` 使用 key `sop_mutation:failure_patterns:{sop_id}`（项目隔离由 `StateStore` 的 `project_id` 命名空间提供）。`FailurePatternEvolver::generate_candidates` 只读取同一作用域统计。
- 结构门禁 `validate_structure(&SOPGraphConfig, &[EvolutionOp])`：基线图不变量（空图、重名、边越界、成环、节点数上限）与操作前置条件（目标存在/类型匹配、燃料 `[0, 10_000_000]`、重试 `1..=5`、重复包装与 `{name}_retry` 命名冲突、占位工具 ID、`after_node = "start"` 猜测锚点、别名冲突、`RemoveNode` 入口/出口/唯一节点限制、`SwapNodes` 同一节点/非相邻/非 Wasm 不兼容）。拒绝原因均有稳定 `reason_code()`。
  - 已知限制：`SOPGraphConfig` 没有节点级数据映射字段，`SwapNodes` 的数据映射兼容性目前只能以「相邻 + 均为非占位 Wasm 节点」作为前置校验；Phase 2 若引入映射元数据需收紧。
- 候选状态机：`Candidate → Validated → PendingApproval → Approved → Applied → RolledBack`，以及 `Rejected`/`Superseded`/`Expired` 终态；终态与跳跃转换被 `try_transition` 拒绝。候选持久化/审批管理器与自动应用留待 Phase 2/3。
- 回归测试：`crates/sisyphus-intel/tests/sop_mutation.rs`（覆盖作用域隔离、重启恢复、占位插入/环/重复包裹/越界/入口出口/交换边界、状态机、去重键与图哈希）。默认配置下认知循环路径未改动。

## 非目标

- 不允许 LLM 直接生成未受约束的整图重写并自动落盘；
- 不在本阶段做跨项目失败模式共享或联邦传播；
- 不修改 `StandardEvolver` 现有默认演进路径与 `verify_evolution` 的外部行为；
- 不把模拟器评分当作回归门禁的替代品。

## 验收标准（实施时）

- 结构门禁覆盖非法 op、重名、环、占位工具、重复包装、越界燃料/重试；
- 候选生成与读取严格按项目/SOP 作用域隔离，重启可恢复；
- 审批、拒绝、应用、回滚状态转换有测试锁定，终态不可被静默改写；
- 回归门禁在注入回退（例如应用后原失败仍复现或基线成功样本变差）时
  必须拒绝候选；
- 默认配置下现有认知循环行为不变，且无生产路径 `unwrap()`/`expect()`。
