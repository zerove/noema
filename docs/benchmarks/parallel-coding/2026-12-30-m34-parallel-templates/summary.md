# M3.4 并行编码命令/模板 证据

- 日期（UTC）：2026-12-30
- 范围：提供并行编码命令/模板（拆模块、并行修测、文档代码同步）+ 文档

## 交付

- 新增项目级命令模板（`.sisyphus/commands/`）：
  - `parallel-split-module.md`
  - `parallel-fix-test.md`
  - `parallel-doc-code-sync.md`
- `book/src/crates/cli.md` 新增“并行编码模板（M3.4）”说明与示例。

## 验证

见 `run.log`（`exit_code=0`）：
- `sisyphus command list` 可发现 3 个模板；
- `sisyphus command show parallel-split-module` 可渲染模板元信息。
