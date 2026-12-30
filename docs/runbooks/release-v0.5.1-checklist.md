# v0.5.1 发布准备清单（不打 tag）

> 状态：准备已执行（2026-12-30：bump 0.5.1 + CHANGELOG 切段 + release-check 通过；未打 tag / 未触发发布）。
> 口径来源：`CONTRIBUTING.md § 发布流程`、`CHANGELOG.md § 发布流程（通用模板）`、`scripts/release-check.sh`。

## 1. 当前状态快照（准备前）

- `master` 已发布版本：`v0.5.0`（tag `4253213d`）；当前 crate 版本统一为 `0.5.0`。
- `CHANGELOG.md [Unreleased]` 已有记录：
  - 2026-12-29 共 3 条：Added（TUI `:health` 面板聚合 token budget / 认知 DAG 进度）、
    Changed（OTEL 配置扫尾，补齐 `sample_rate` 采样器接线）、
    Fixed（Docker Release arm64 原生 runner + `workflow_dispatch` tag 兜底）
  - 2026-12-30 追加文档/CI 条目（可观测性排障手册、VLM e2e 验收包、v0.5.1 清单、
    P1/P3 模板、CONTRIBUTING 反馈环表、性能门禁分层、基线脚本命名、`ci.yml` 默认分支条件），
    发布时一并合并进版本段
- `CHANGELOG.md` 其他相关口径：P1 基线/P3 harness 入口文档已固化（`docs/benchmarks/README.md`），不改变运行时行为。
- `make release-check` 当前结果：除 `tag v0.5.0 已存在 → 需先 bump 版本` 外全部通过。
- `scripts/release-check.sh --version 0.5.1` 编写时结果（dry check；提交本轮改动后请重跑确认）：
  - ❌ crate 版本为 `0.5.0`（需先 bump 到 `0.5.1`）
  - ❌ `CHANGELOG.md` 缺少 `[0.5.1]` 版本段（需把 `[Unreleased]` 改名为 `[v0.5.1] - <日期>`）
  - ✅ `tag v0.5.1` 尚未创建
  - ⚠️ 编写时工作区有未提交改动（发布前需干净）

## 2. 发布步骤（经用户确认后执行）

1. **确认入口条件**
   - 目标 commit 的 CI 为 green；`make audit` 通过。
   - 工作区干净（先提交准备改动）。
2. **bump 版本（勿手改）**
   ```bash
   DRY=1 make bump-version VERSION=0.5.1   # 先看 diff
   make bump-version VERSION=0.5.1         # 同步 28 个 manifest 与内部 path 依赖 version
   ```
   （本机 shell 若覆盖 `RUSTUP_TOOLCHAIN`，按仓库 `AGENTS.md` 约定显式使用 `nightly-2026-08-08`。）
3. **切 CHANGELOG 段**
   - `## [Unreleased]` → `## [v0.5.1] - <YYYY-MM-DD>`，按 keep-a-changelog 6 类分组。
   - 版本段底部补 `### Verified`（列出关键 CI/测试证据）。
   - 在版本段之前插入新的空 `## [Unreleased]` 段。
4. **同步版本引用文档**
   - 检查 `book/src/introduction.md` 等文件中的当前版本引用（按 `CONTRIBUTING.md` 要求）。
   - 确认无需修改 `config.example.toml`（本版本无配置字段/默认值变更）。
5. **提交并复核 release-check**
   ```bash
   git add -A && git commit -m "chore(release): prepare v0.5.1"
   make release-check
   ```
   期望：全部 ✅（`tag v0.5.1` 尚未创建）。
6. **打 tag 前停下确认**
   - 向用户确认；确认后：
   ```bash
   git tag -a v0.5.1 -m "Release v0.5.1"
   TOKEN=$(gh auth token) && git push "https://x-access-token:${TOKEN}@github.com/zerove/opencodepro.git" master
   TOKEN=$(gh auth token) && git push "https://x-access-token:${TOKEN}@github.com/zerove/opencodepro.git" v0.5.1
   ```
   （HTTPS 偶发 TLS 失败时使用上述 `gh auth token` 形式；`git push origin` 成功时也可直接用。）
7. **观察发布与验证**
   - `release.yml`：跨平台二进制与 GitHub Release 资产。
   - `docker-release.yml`（tag 触发）：`linux/amd64 + linux/arm64` manifest；
     期望 tags `v0.5.1 / 0.5.1 / 0.5 / 1 / latest` 指向同一 digest。
   - 失败时可 `gh workflow run docker-release.yml --ref master -f version=v0.5.1` 重发镜像（不移动 tag）。
8. **回滚口径**
   - `--retag` 仅用于「上次发布失败且无任何 artifact」的同名重打，不移动已消费 tag。

## 3. 本次发布不包含（保持门槛）

- ADR-022 P1 自适应 token 配额、P3 真实 embedding 接入、P5 长期记忆压缩/分层检索：均未满足准入，保持暂缓。
- ADR-023 SOP Mutation：仍为 Phase 0 设计，不启用。
- VLM 真实端到端验证：缺真实凭据/样本，保持 BLOCKED。
