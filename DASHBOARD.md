# Noema Project Dashboard

> **归档快照（2026-07-31）**：本文件是历史状态快照，其中 crate 数量、测试数、
> RPC/端点计数与 `noema-api`/`noema-sdk` 的 Production 标记均已过时
> （两个 crate 已归档至 `ide/`）。当前状态以 CI 实跑输出与 `book/` 为准；
> 不要更新本快照，也不要把它当作活文档引用。

> **Auto-generated at:** 2026-07-31
> **Commits:** 130+
> **Workspace:** 21 crates + webui
> **Tests:** 1261 passing, 0 failing, 0 ignored

## Crate Health

| Crate | Status | Tests | Key Metrics |
|-------|--------|-------|-------------|
| **noema-core** | ✅ Production | 87 | Cognitive loop v1+v2, DAG executor |
| **noema-bridge** | ✅ Production | 37 integration | gRPC (17 RPCs) + REST (34 endpoints) |
| **noema-cli** | ✅ Production | 52 | clap CLI + ratatui TUI (lib + bin) |
| **noema-types** | ✅ Production | 29 | Config, traits, shared types |
| **noema-webui** | ✅ Production | - | axum + HTMX + SSE dashboard |
| **noema-sandbox** | ✅ Production | - | wasmtime + fuel + memory limits |
| **noema-sandboxd** | ✅ Production | 6 | stdio + gRPC dual-mode daemon |
| **noema-mem** | ✅ Production | - | L1 (DashMap) + L2 (SQLite) + Vector |
| **noema-intel** | ✅ Production | 121 | Simulation, synthesis, planners |
| **noema-api** | ✅ Production | 6 | REST API models (roundtrip) |
| **noema-sdk** | ✅ Production | 10 | Rust SDK client + models |
| **noema-tools-*** (10) | ✅ Production | - | 40+ tool modules |
| **noema-tests** | ✅ Production | - | E2E cross-project integration |

## CI Pipeline (Full Coverage)

```mermaid
graph LR
    FMT[fmt] --> LINT[clippy]
    LINT --> TEST[full cargo test: lib+bin+doctests]
    TEST --> BRIDGE[bridge 37 integration]
    BRIDGE --> E2E[e2e smoke]
    E2E --> BENCH[benchmarks]
    BENCH --> BUILD[release build]
    BUILD --> SDK[sdk TS/Py/Go tests]
    SDK --> DOCKER[docker]
    DOCKER --> RELEASE[GitHub Release]
```

## Quality Gates

| Gate | Status | Detail |
|------|--------|--------|
| `cargo fmt --check` | ✅ | Passes cleanly |
| `cargo clippy -D warnings` | ✅ | All crates clean |
| `cargo test --workspace` | ✅ | **1261 tests pass** (lib + bin + doctests) |
| SDK TypeScript | ✅ | 14 tests pass |
| SDK Python | ✅ | 21 tests pass |
| SDK Go | ✅ | 13 tests pass |
| Rust API+SDK | ✅ | 16 tests pass (api 6 + sdk 10) |

## Infrastructure

| Component | Status | Detail |
|-----------|--------|--------|
| **Docker** | ✅ | Multi-stage build, docker-compose |
| **Nightly CI** | ✅ | GHCR + multi-platform |
| **Release CI** | ✅ | upload-artifact + gh-release files |
| **IDE Plugins** | ✅ | VSCode 640 lines + Zed 395 lines |
| **REST API** | ✅ | 34 endpoints, OpenAPI 3.1 spec, `{id}` syntax |

## Cognitive Loop Maturity

```
v1: Predict → Execute → Reflect → Evolve  [PRODUCTION]
v2: + AdaptiveDepthController              [INTEGRATED]
    + AnomalyDetector                      [INTEGRATED]
    + ParallelBranchPredictor              [INTEGRATED]
    + Simulation-based verification        [INTEGRATED]
```

## Key ADRs

| ADR | Decision | Status |
|-----|----------|--------|
| ADR-002 | Multi-agent team architecture | ✅ Accepted |
| ADR-003 | Monolithic-to-modular restructure | ✅ Accepted |
| ADR-004 | Workspace isolation strategy | ✅ Accepted |
| ADR-005 | Sandboxd daemon architecture | ✅ Accepted |
| ADR-006 | Configuration system (TOML + env) | ✅ Accepted |

## Getting Started

```bash
# Build and run
make check-all
cargo run -p noema-bridge    # gRPC + REST
cargo run -p noema-cli -i    # TUI

# Test (full workspace, ~3 min)
cargo test --workspace
```

## Next Development Areas

- **REST API endpoint coverage**: Add missing gRPC → HTTP mappings
- **Sandboxd cluster mode**: Multi-daemon pool for concurrent WASM
- **Multi-architecture builds**: ARM64 Linux, macOS x86_64
- **Otel/distributed tracing**: Replace Prometheus-only with OpenTelemetry
