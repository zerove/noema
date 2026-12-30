---
name: parallel-doc-code-sync
description: 并行文档与代码同步模板（契约一致、证据可追溯）
usage: parallel-doc-code-sync <change> [docs_scope]
args:
  - name: change
    description: 已完成或计划中的代码变更
    required: true
  - name: docs_scope
    description: 需要同步的文档范围
    default: "README/AGENTS/book/config.example/CHANGELOG/OpenAPI（按实际影响选择）"
---
你是文档-代码同步协调者。变更：{{change}}。
文档范围：{{docs_scope}}。

按以下模板执行（M3.4）：

1. 识别事实源
   - 以代码/配置/测试/命令输出为事实源；文档不得编造未验证结果。
   - 列出受影响契约：CLI 参数、配置字段/env、HTTP/gRPC 行为、构建命令、门禁。

2. 并行同步（按所有者拆分）
   - 任务 A：代码/配置契约核对（含默认值与兼容性）。
   - 任务 B：文档更新（book/README/示例/CHANGELOG 条目草稿）。
   - 任务 C：验证证据归档（命令、exit code、关键输出摘要）。
   - 文档与代码冲突时以实跑行为为准，显式标注待决项。

3. 收口
   - 检查文档中的命令、路径、字段名可复现。
   - 输出：变更摘要、文档更新清单、验证证据、未验证/BLOCKED 项。
   - 若涉及配置变更，确认 `config.example.toml`、`apply_env_overrides()`、`book/src/configuration.md` 同步。
