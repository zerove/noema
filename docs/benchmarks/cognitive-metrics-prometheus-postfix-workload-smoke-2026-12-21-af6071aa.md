# Cognitive Stage Prometheus Exposure Post-fix Workload Smoke (real bridge)

- captured_at_utc: 2026-12-21T15:20:00Z (approx)
- commit: af6071aa (fix commit; this smoke run used freshly built debug binary containing the fix)
- branch: master
- binary: ./target/debug/noema-bridge (freshly built)
- runtime_config (env only, no repo config change, no key recorded):
  - `NOEMA_LLM_ENDPOINT=https://openrouter.ai/api/v1`
  - `NOEMA_LLM_MODEL=google/gemma-4-31b-it:free`
  - `NOEMA_LLM_API_KEY=<redacted>`
  - `NOEMA_LLM_EMBEDDING_ALLOW_DUMMY=true`

## Workload (real)
- `POST /api/execute/goal` with `{"goal":"Say hello in one short sentence.","sop_id":"default","event_tx":false}`
- HTTP 200; response truncated:
```json
{"output":"{\"content\":\"Example Domain\\nThis domain is for use in documentation examples without needing permission. This is not a service; avoid relying on it for testing and monitoring purposes.\",\"content_type\":\"text/html; charset=utf-8\"}","report":"Plan: Strategic selection (Score: 1000.00): Single-node task: fetch | Report: 1 iterations, converged=false\n\n### Execution Trace\n```mermaid\ngraph TD\n```"}
```

## /api/metrics (Prometheus, filtered)
```text
# HELP noema_cognitive_stage_executions_total Cognitive loop stage executions (global snapshot)
# TYPE noema_cognitive_stage_executions_total counter
# HELP noema_cognitive_stage_duration_seconds_total Cognitive loop stage duration seconds (global snapshot)
# TYPE noema_cognitive_stage_duration_seconds_total counter
# HELP noema_cognitive_stage_tokens_total Cognitive loop stage token usage (global snapshot)
# TYPE noema_cognitive_stage_tokens_total counter
noema_cognitive_stage_executions_total{stage="predict"} 1
noema_cognitive_stage_duration_seconds_total{stage="predict"} 0.00883
noema_cognitive_stage_tokens_total{stage="predict"} 0
noema_cognitive_stage_executions_total{stage="execute"} 1
noema_cognitive_stage_duration_seconds_total{stage="execute"} 26.60288
noema_cognitive_stage_tokens_total{stage="execute"} 0
noema_cognitive_stage_executions_total{stage="reflect"} 1
noema_cognitive_stage_duration_seconds_total{stage="reflect"} 1.638559
noema_cognitive_stage_tokens_total{stage="reflect"} 61
noema_cognitive_stage_executions_total{stage="evolve"} 1
noema_cognitive_stage_duration_seconds_total{stage="evolve"} 0.010475
noema_cognitive_stage_tokens_total{stage="evolve"} 0
```

## /api/cognitive/stage-metrics (JSON)
```json
{"stages":[{"count":1,"duration_seconds_total":0.00883,"stage":"predict","tokens_total":0},{"count":1,"duration_seconds_total":26.60288,"stage":"execute","tokens_total":0},{"count":1,"duration_seconds_total":1.638559,"stage":"reflect","tokens_total":61},{"count":1,"duration_seconds_total":0.010475,"stage":"evolve","tokens_total":0}]}
```

## /api/http-client/stats (after)
```json
{"available":true,"errors_total":1,"in_flight":0,"requests_total":1,"shutdowns_total":0,"uptime_seconds":50}
```

## Result
- Post-fix, `/api/metrics` exposes non-zero cognitive stage snapshot metrics after a real workload.
- Prometheus snapshot and JSON stage-metrics match for the same run.
- Single sample; not a stable baseline (free model, dummy embedding, goal output/convergence not quality-validated).
