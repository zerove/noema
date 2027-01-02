# 贡献指南

感谢你考虑为 Noema 做贡献！本文档说明本地开发流程、代码规范与提交规范。

## 行为准则

- 尊重所有贡献者；接受建设性反馈
- 关注"为什么"而非"是什么"
- 保持技术讨论与方案论证导向，避免无实质内容的争论

## 快速开始

### 1. 克隆与构建

```bash
git clone https://github.com/zerove/noema.git
cd noema

# 推荐：用 VS Code devcontainer（自动配 nightly Rust + 全部依赖）
# 命令面板 → "Dev Containers: Reopen in Container"
# 详见 .devcontainer/devcontainer.json

# 或本地手动配置：工具链版本由 rust-toolchain.toml 决定，不要手动装浮动 nightly
#（rustup 会按该文件自动安装 pin 住的版本；显式安装只是让首次构建更快）
rustup toolchain install "$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)" \
    --component rustfmt --component clippy

# 预热依赖
cargo fetch

# 验证基础 crate（内存 < 16GB 时排除重型 bridge/sandbox）
cargo check -p noema-types
cargo check -p noema-core
```

### 2. 配置 Pre-commit（可选但强烈推荐）

```bash
# 安装 cargo-deny (供应链审计)
cargo install --locked cargo-deny

# 本项目使用 Makefile + git hooks 替代 pre-commit
# .githooks/pre-commit 自动跑：cargo fmt --all --check、workspace clippy
# （排除 bridge/sandbox）与 cargo check-all
git config core.hooksPath .githooks
```

CI 与本地验证脚本：

```bash
make ci-quick         # fmt + clippy + 单元测试（约 2 分钟）
make ci-bridge        # bridge 单独 clippy（重型 crate 隔离）
make dev              # ci-quick + ci-bridge
```

### 3. 跑测试

```bash
# 快速反馈（窄门禁，不等于完成证据；CI 红灯面用 make ci-parity）
make ci-quick

# 重型 crate 默认不在 workspace 测试里，需逐个显式跑
cargo test -p noema-tests -p noema-sandbox -p noema-sandboxd -p noema-bridge

# 单 crate 深度测试
cargo test -p noema-core --lib
cargo test -p noema-bridge --test chaos_extended

# Bench
cargo bench -p noema-core
```

### 4. 按改动类型选最小门禁（开发反馈环）

下表用于缩短本地反馈环：按改动类型选最小验证集。**窄门禁不算完成证据**；
宣称完成前仍按 `CONSTRAINTS.md §1/§6` 跑 `make check-all` + CI 段（或 `make ci-parity`
复现 CI 红灯面），并附原始输出。

| 改动类型 | 最小反馈环（开发中） | 完成证据（宣称完成前） | 说明 / 重型触发 |
|---|---|---|---|
| 纯文档（`*.md`、`docs/`、`book/`） | `make audit`（动 TODO/审计契约/workflow 文档时） | `make check-all`（文档不改代码时可不跑重型测试，但仍需 CI 段绿） | 不触发 cargo；CI 仍跑全量 |
| 单个轻量 crate | `justrust check -p <crate>` + `justrust test -p <crate> --lib <filter>` | `make ci-quick` + `make check-all` | 提交前至少覆盖 fmt/clippy/all-targets/lib tests |
| 共享类型/配置/trait（`noema-types` 等） | `justrust check -p noema-types` + 受影响下游 `justrust check -p <crate>` | `make ci-quick` + `make check-all`；配置/trait 变更按契约同步 | 配置改动须同步 `config.example.toml`、`apply_env_overrides()`、`book/src/configuration.md`；trait 签名须审计全部实现者 |
| TUI/CLI（`noema-cli`） | `justrust check -p noema-cli` + 定向 `justrust test -p noema-cli --lib <filter>` | `make ci-quick` + `make check-all` | CI 有独立 `Test CLI Handlers` job（`cargo test -p noema-cli`） |
| 桥接（`noema-bridge`、`bridge-api`、HTTP/gRPC/契约） | `justrust check -p noema-bridge --no-default-features` + `justrust test -p noema-bridge --no-default-features --lib`（或定向 `--test <name>`） | `make ci-parity`（含 fmt/check-all/clippy/deny/machete/no-panic/bridge 契约/smoke） | **重型触发**：改动 bridge / tools-executor / 权限默认值必须跑 `make ci-parity`；新增集成测试须同步 CI 19 文件清单与 `scripts/scan_flaky.py` |
| 沙箱/守护进程（`noema-sandbox`、`noema-sandboxd`、`wasm-sdk`） | `make check-sandbox` / `make test-sandbox` / `make test-sandboxd`（或对应 clippy） | 对应 crate 全量测试 + `make check-all` + CI 重型段 | **重型触发**：跨进程/IPC 改动不得只跑轻量门禁 |
| 跨 crate 集成（`noema-tests`） | `make test-tests`（`--lib`，PR CI 口径） | `make test-tests` + `make check-all`；跨进程链路按需补 nightly/重型段 | 完整 `tests/` 集成仅在 nightly `integration-tests` 全量运行 |
| 评测/脚本（`evals/`、`scripts/`） | 定向目标（如 `make sop-embed-eval`、`make p3-schema-smoke`）；shell 脚本先 `bash -n` | 相关定向命令 + `make check-all`（若影响 Rust 代码则补 `ci-quick`/`ci-parity`） | CI 有 `Evals CI Subset` / `Parallel Coding Evals` |
| workflows / Docker / 发布契约 | `make audit-workflows`（+ `make audit-docker-release`）→ 提交前 `make audit` | `make audit` + `make check-all` | 改 toolchain/Dockerfile 相关时同步跑对应审计 |
| 依赖/供应链 | `cargo deny check`、`cargo machete crates webui evals` | `cargo deny check` + `cargo machete ...` + `make check-all` | CI `Supply-chain audit` / `Audit sources` |

## 子系统定向验证入口（串行）

本地执行 cargo 命令时，统一使用串行锁包装，避免多 cargo 进程争用 `target/`：

```bash
# 推荐前缀（固定工具链 + 单 job + 关闭增量）
export RUSTUP_TOOLCHAIN=nightly-2026-08-08 CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
# 所有 cargo/justrust 命令用 scripts/with-cargo-lock.sh 包装
```

常用子系统命令：

| 子系统 | 命令（在仓库根目录） |
|--------|----------------------|
| core（快速） | `scripts/with-cargo-lock.sh cargo test -p noema-core --lib` |
| core（完整） | `make test-core` |
| bridge（编译门禁） | `scripts/with-cargo-lock.sh cargo check -p noema-bridge --no-default-features --all-targets` |
| cli | `scripts/with-cargo-lock.sh cargo test -p noema-cli --lib` |
| mem | `scripts/with-cargo-lock.sh cargo test -p noema-mem --lib` |
| tools-agent | `scripts/with-cargo-lock.sh cargo test -p noema-tools-agent --lib` |
| workspace 全量门禁 | `scripts/with-cargo-lock.sh cargo check-all` / `scripts/with-cargo-lock.sh cargo test-all`（重型 crate 仍按 AGENTS 说明单独跑） |
| 审计/卫生 | `scripts/with-cargo-lock.sh cargo machete crates webui evals`；`scripts/with-cargo-lock.sh make audit AUDIT_BIN="$PWD/target/debug/noema-audit"` |

> `cargo test-all` 不包含 bridge/sandbox/sandboxd/tests（见 AGENTS.md）；需要时单独运行对应 `-p`。

## 项目结构

```
crates/
├── noema-core/         # ★ 认知引擎核心（DAG、认知循环）
├── noema-bridge/      # gRPC + REST 桥接服务
├── noema-cli/         # TUI 客户端
├── noema-types/       # 共享类型、Config、traits（无依赖的叶子 crate）
├── noema-intel/       # 情报分析（仿真、反思、演进）
├── noema-mem/         # 持久化（SQLite/Postgres）
├── noema-tools-*/     # 工具子 crate（10 个）
├── noema-roadmap/     # 战略规划
└── ...

book/                     # mdbook 文档源
docs/                     # 技术文档与 ADR
evals/                    # Agent 能力评测
ide/                      # IDE 扩展 + 多语言 SDK
webui/                    # Web 仪表盘
```

详见 `AGENTS.md` 的"项目知识库"段。

## 代码规范

### 强制规则（clippy `-D warnings`）

| 规则 | 示例 | 备注 |
|------|------|------|
| 错误处理用 `thiserror` | `#[derive(thiserror::Error)]` | 禁止 `Result<T, String>` |
| 不在生产代码用 `unwrap()` / `expect()` | 桥接失败需返回 `CoreError` / `TypesError` | 测试 build.rs 允许 |
| 异步用 `tokio` + `async-trait` | 全部 async fn 一致 | |
| 集成测试放 `tests/`，单元测试放 `src/` | `#[cfg(test)] mod tests` | |
| Bench 用 `criterion` | `benches/` 目录 | |
| 桥接测试加 `#[ignore = "requires dedicated runner"]` | CI 跳过 OOM-prone 测试 | |
| 文档测试用 `///` 注释 | 公共 API 加 doctest 示例 | |

### 命名约定

| 类型 | 风格 | 示例 |
|------|------|------|
| Crate 名 | `noema-<role>` | `noema-core`, `noema-bridge` |
| 类型 | PascalCase | `CognitiveReport`, `MyNoemaBridge` |
| 函数/方法 | snake_case | `execute_goal`, `health_deep_assess` |
| 常量 | SCREAMING_SNAKE_CASE | `DEFAULT_FUEL`, `SSE_MAX_CONNECTIONS` |
| 错误变体 | PascalCase（业务术语） | `CoreError::SOPExecutionFailed` |

### 注释与文档

- **中文优先**：本仓库以中文为权威语言（README、book、TODO.md、CHANGELOG.md）
- **代码注释中文**：业务术语、算法解释、TODO 引用都用中文
- **commit message**：英文（保持与 GitHub 默认生态兼容）

## Commit 规范

本项目使用 [Conventional Commits](https://www.conventionalcommits.org/) 风格：

```
<type>(<scope>): <subject>

[optional body]

[optional footer(s)]
```

### Type

| 类型 | 含义 |
|------|------|
| `feat` | 新功能 |
| `fix` | bug 修复 |
| `docs` | 仅文档变更 |
| `test` | 仅测试（生产代码不变） |
| `refactor` | 重构（既非 feat 也非 fix） |
| `chore` | 杂项（CI、依赖、格式化） |
| `style` | 格式调整（不改逻辑） |
| `perf` | 性能优化 |

### Scope（可选）

通常对应 crate 名或子模块：`feat(bridge): ...`、`fix(core): ...`、`docs(TODO): ...`

### Subject

- 中文或英文均可（推荐中文，与本仓库语言一致）
- 不超过 72 字符
- 用祈使句："添加 X" 而非 "添加了 X"
- 首字母不大写
- 末尾不加句号

### 引用 TODO / Issue

在 commit body 末尾引用：

```
feat(bridge): 健康度端点扩展 (TODO 8.2)

- 新增 /health/live (始终 200，livenessProbe)
- 新增 /health/ready (200/503，readinessProbe)
- OpenAPI 文档 + 2 个 chaos_extended 集成测试

Refs: TODO 8.2 第一项
Closes: #123
```

### 常见 commit 模式

- 一个 PR 一个 commit（小型变更）；大型 feature 可多 commit
- 不允许 commit 大段"调试代码"或 `println!`（提交前跑 `cargo fmt` + clippy）
- 不允许 commit 含敏感信息（API key、私钥）

## Pull Request 流程

### 提交前自查清单

- [ ] `cargo fmt --all` 无 diff
- [ ] `cargo clippy --workspace -- -D warnings` 通过
- [ ] `cargo test -p <changed-crate>` 通过
- [ ] 新功能有单元测试 + 集成测试
- [ ] 公开 API 加 doctest
- [ ] 文档同步（book/、README、TODO.md、CHANGELOG.md）
- [ ] commit message 符合 Conventional Commits

### PR 模板

提交 PR 时 `.github/PULL_REQUEST_TEMPLATE.md` 自动填充，填写：

- **变更摘要**：1-3 行描述做什么
- **测试**：列出新增 / 修改的测试
- **关联 issue / TODO**：引用 `TODO 8.x 第 N 项` 或 `#issue`
- **截图 / 日志**：UI 变更附截图，性能变更附 bench 数据

### Review 流程

1. 自动化 CI（`ci.yml`）必须全绿
2. 至少 1 名 maintainer review 批准
3. squash merge（保留 commit 历史）

## Bug 报告

提交 `.github/ISSUE_TEMPLATE/bug_report.md`，包含：

- 复现步骤
- 期望 vs 实际
- 环境（OS、Rust 版本、bridge / cli 版本）
- 日志（`RUST_LOG=debug` 输出）

## Feature Request

提交 `.github/ISSUE_TEMPLATE/feature_request.md`，描述：

- 问题背景
- 提议方案
- 替代方案
- 影响范围（哪些 crate / API 变化）

## 文档贡献

- `book/` 用 mdbook：`cd book && mdbook serve` 本地预览
- `docs/` 直接编辑 `.md` 文件
- 提交后 CI 触发 mdbook 构建 + kubeconform 校验。**文档站部署**只在仓库变量
  `ENABLE_PAGES=true` 时执行：GitHub Pages 需要在仓库设置里启用，而当前
  计划不支持（`POST /repos/<o>/<r>/pages` 返回 422），因此 deploy 步骤
  目前被跳过并输出 notice，书籍 HTML 仍作为 `github-pages` artifact 上传。

## 发布流程

0. **发布前置检查**：`make release-check` —— 校验全部 crate 版本一致、
   发布 metadata（description / authors / license / repository）齐全、
   `CHANGELOG.md` 存在对应版本段、目标版本尚未打 tag、工作区干净。
   任一失败会以非零退出，**不要带着失败项打 tag**。
   若上次发布失败且 Release workflow 未产出任何 artifact，可`make release-check RELEASE_CHECK_ARGS=--retag` 后重打同名 tag。
1. **bump 版本**：`crates/*/Cargo.toml` 与 `webui/Cargo.toml`、`evals/Cargo.toml`
   的 `[package] version` 以及内部 path 依赖的 `version = "x.y.z"` 约束需同步修改
   ——用 `make bump-version VERSION=x.y.z`（先加 `DRY=1` 看 diff），不要手改：
   版本号在仓库里出现上百处（精确计数以 `noema-audit bump-version` 输出为准），漏一处 `make release-check` 才会红
2. 更新 `CHANGELOG.md`：`[Unreleased]` → `[vx.y.x] - <日期>`，并在其**之前**
   插入新的空 `[Unreleased]` 段
3. 更新 `book/src/configuration.md` 的版本号引用
4. 打 git tag：`git tag -a vx.y.z -m "..."`
5. 推送 tag 触发 `.github/workflows/release.yml`：跨平台构建 + GitHub Release 自动生成
6. Docker 镜像：推送 tag 自动触发 `.github/workflows/docker-release.yml`
   - 多平台构建（linux/amd64 + linux/arm64）
   - 推送至 `ghcr.io/zerove/noema-bridge:vx.y.z`
   - 验证：`docker pull ghcr.io/zerove/noema-bridge:vx.y.z`

> **已知限制**：内部 crate（`noema-bridge-api` / `noema-metrics` 等）未发布到
> crates.io，因此 `cargo package`（非 `--list`）会因无法解析内部依赖而失败。
> 本仓库的发布产物是**平台二进制 + Docker 镜像**，不是 crates.io 包。

## 联系方式

- GitHub Issues: 优先
- Discussions: 设计讨论、长期规划

## 许可证

贡献者协议：提交 PR 即表示同意按 [MIT 协议](./LICENSE) 授权你的贡献。

---

**再次感谢你的贡献！** 🚀