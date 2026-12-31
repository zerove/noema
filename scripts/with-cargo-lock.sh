#!/usr/bin/env bash
# 串行化本地 cargo/justrust 调用，避免多个构建同时争用 cargo 锁 / target。
#
# 背景：`CARGO_BUILD_JOBS=1` 只限制单次构建内部的并行任务，不能阻止多个
# cargo 进程互相等待。并发调用时 `cargo startup` 会被拉长到分钟级（见
# `justrust profile` / `justrust show` 的 cargo startup 段）。
#
# 用法：
#   scripts/with-cargo-lock.sh cargo check -p sisyphus-core
#   scripts/with-cargo-lock.sh justrust test -p sisyphus-core --lib
#
# 可用环境变量：
#   SISYPHUS_CARGO_LOCK_FILE  覆盖锁文件路径（默认放在 git 目录下）
#   SISYPHUS_CARGO_LOCK_TIMEOUT  传给 flock -w 的等待秒数
set -euo pipefail

if [[ $# -eq 0 ]]; then
  echo "用法: scripts/with-cargo-lock.sh <command> [args...]" >&2
  exit 2
fi

# 未显式设置时沿用本仓库的构建约定（见 .cargo/config.toml / Makefile）。
if [[ -z "${CARGO_BUILD_JOBS:-}" ]]; then
  export CARGO_BUILD_JOBS=1
fi

lock_file="${SISYPHUS_CARGO_LOCK_FILE:-}"
if [[ -z "$lock_file" ]]; then
  if git_dir="$(git rev-parse --absolute-git-dir 2>/dev/null)"; then
    lock_file="$git_dir/sisyphus-cargo.lock"
  else
    lock_file="${TMPDIR:-/tmp}/sisyphus-cargo-$(id -u).lock"
  fi
fi

if ! command -v flock >/dev/null 2>&1; then
  echo "with-cargo-lock: flock 不可用，未加锁直接执行" >&2
  exec "$@"
fi

if [[ -n "${SISYPHUS_CARGO_LOCK_TIMEOUT:-}" ]]; then
  exec flock -w "$SISYPHUS_CARGO_LOCK_TIMEOUT" "$lock_file" "$@"
fi
exec flock "$lock_file" "$@"
