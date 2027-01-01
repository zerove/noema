# Noema justfile — 跨平台开发命令镜像
# 用法: `just <recipe>` (需先 `cargo install just`)
# 镜像 Makefile，目标是 Windows / macOS / Linux 一致体验。
# 当 make 的 tab 缩进 / shell 差异成为瓶颈时优先用 just。
# 不设置 `set shell` 以保留各平台默认 shell 行为
# (Linux/macOS 用 bash，Windows 用 cmd.exe)。

# ── 默认 ───────────────────────────────────────────

# 显示所有可用命令
default:
    @just --list

# ── 一键开发入口（阶段 7.4）──

# 完整本地验证流水线：fmt + clippy + lib tests + bridge
dev: ci-quick ci-bridge
    @echo ""
    @echo "✅ 完整本地验证通过"

# 快速检查（不含重型 crate）
ci-quick: dev-fmt dev-clippy dev-test
    @echo "✅ ci-quick: fmt + clippy + lib tests"

# ── 单步检查 ────────────────────────────────────────

# cargo fmt --all --check
dev-fmt:
    @echo "━━━ 1/4 fmt check ━━━"
    cargo fmt --all --check

# cargo clippy -D warnings（排除重型 crate）
dev-clippy:
    @echo "━━━ 2/4 clippy ━━━"
    cargo clippy --workspace --exclude noema-bridge --exclude noema-sandbox --exclude noema-sandboxd --exclude noema-tests -- -D warnings

# cargo test --lib（排除重型 crate）
dev-test:
    @echo "━━━ 3/4 lib tests ━━━"
    cargo test --workspace --exclude noema-bridge --exclude noema-sandbox --exclude noema-sandboxd --exclude noema-tests --lib

# bridge 单独 clippy（重型 crate 隔离）
ci-bridge:
    @echo "━━━ 4/4 bridge clippy ━━━"
    cargo clippy -p noema-bridge -- -D warnings

# ── 桥接 crate 专用（Makefile 中的别名）────────────

# 检查 bridge（含 wasmtime 重型依赖）
check-bridge:
    cargo check -p noema-bridge

# 构建 bridge
build-bridge:
    cargo build -p noema-bridge

# 测试 bridge
test-bridge:
    cargo test -p noema-bridge

# 专用 runner 手动测试 bridge（含 #[ignore = "requires dedicated runner"] 用例）
# 单编译任务 + no-default-features + 全部用例串行执行，不进默认 CI
# 用法: just test-bridge-dedicated  /  just test-bridge-dedicated test_name
test-bridge-dedicated FILTER='':
    CARGO_BUILD_JOBS=1 cargo test -p noema-bridge --no-default-features --test bridge_integration_test -- --include-ignored --test-threads=1 {{ if FILTER == "" { "" } else { FILTER + " --exact" } }}

# ── 沙箱 crate 专用 ────────────────────────────────

# 检查 sandbox（wasmtime 重型）
check-sandbox:
    cargo check -p noema-sandbox

# ── 核心 crate 专用 ────────────────────────────────

# 核心 lib 测试（不含重型）
test-core-quick:
    cargo test -p noema-core --lib

# 核心基准测试
bench-core:
    cargo bench -p noema-core --features sandbox -- --warm-up-time 1 --measurement-time 2 --sample-size 10

# ── 工具子 crate ───────────────────────────────────

# 检查全部 10 个 tools-* 子 crate
check-tools:
    for pkg in noema-tools-agent noema-tools-build noema-tools-core noema-tools-executor noema-tools-llm noema-tools-llm-tools noema-tools-mcp noema-tools-scm noema-tools-session noema-tools-system; do echo "━━━ checking $pkg"; cargo check -p $pkg; done

# 测试全部 10 个 tools-* 子 crate
test-tools:
    for pkg in noema-tools-agent noema-tools-build noema-tools-core noema-tools-executor noema-tools-llm noema-tools-llm-tools noema-tools-mcp noema-tools-scm noema-tools-session noema-tools-system; do echo "━━━ testing $pkg"; cargo test -p $pkg --lib; done

# ── TUI 工作流 ─────────────────────────────────────

# 监听源码变更自动构建 TUI（需 inotifywait）
dev-tui:
    @echo " Watching noema-cli/src/ for changes — Ctrl+C to stop"
    @while inotifywait -q -r -e modify,create,delete,move crates/noema-cli/src/; do echo "━━━ changed → cargo build -p noema-cli"; cargo build -p noema-cli 2>&1 | tail -5; echo ""; done

# 启动 TUI
run-tui:
    cargo run -p noema-cli

# ── 端到端测试 ───────────────────────────────────────

# E2E smoke test（bridge + stress_test）
e2e-smoke:
    cargo build -p noema-bridge
    cargo build -p noema-bridge --bin stress_test
    ./scripts/e2e-smoke.sh

# E2E /health/deep 测试（启动 bridge → curl → 验证 JSON 结构）
e2e-health:
    cargo build -p noema-bridge
    cargo build -p noema-bridge --bin stress_test
    ./scripts/e2e-health.sh

# ── 清理 ───────────────────────────────────────────

# 清理构建产物（警告：耗时重建）
clean:
    cargo clean
