//! OpenAPI paths 分块 paths_chunk_5。

pub(in crate::http_openapi) fn paths_chunk_5() -> serde_json::Value {
    serde_json::json!({
        "paths": {
            "/api/metrics": {
                "get": {
                    "summary": "Prometheus text-format metrics",
                    "description": "Exposes Noema bridge metrics in Prometheus 0.0.4 exposition format. Counters: noema_http_requests_total / noema_http_errors_total / noema_http_shutdowns_total / noema_chaos_faults_total. Gauges: noema_http_in_flight / noema_sse_connections_active / noema_uptime_seconds. Scrape this endpoint with Prometheus or any OTLP-compatible backend.",
                    "operationId": "prometheusMetrics",
                    "responses": {
                        "200": {
                            "description": "Prometheus exposition format (text/plain; version=0.0.4)",
                            "content": {"text/plain": {"schema": {"type": "string", "description": "Prometheus 0.0.4 text exposition"}}}
                        }
                    }
                }
            },
            "/api/http-client/stats": {
                "get": {
                    "summary": "Shared HTTP client runtime stats",
                    "description": "Returns JSON runtime counters from the shared LLM HTTP client (requests_total, errors_total, in_flight, shutdowns_total). When the bridge has no shared HTTP client (e.g. no LLM configured), available is false and counters are zero.",
                    "operationId": "httpClientStats",
                    "responses": {
                        "200": {
                            "description": "Shared HTTP client stats snapshot",
                            "content": {"application/json": {"schema": {
                                "type": "object",
                                "required": ["available", "requests_total", "errors_total", "in_flight", "shutdowns_total", "uptime_seconds"],
                                "properties": {
                                    "available": {"type": "boolean", "description": "Whether a shared HTTP client is attached"},
                                    "requests_total": {"type": "integer", "minimum": 0},
                                    "errors_total": {"type": "integer", "minimum": 0},
                                    "in_flight": {"type": "integer", "minimum": 0},
                                    "shutdowns_total": {"type": "integer", "minimum": 0},
                                    "uptime_seconds": {"type": "integer", "minimum": 0}
                                }
                            }}}
                        }
                    }
                }
            },

            // ── Observability (Benchmark / Breaker / Insight) ────────────
            "/api/benchmarks": {
                "get": {
                    "summary": "List recorded benchmark runs",
                    "description": "Returns the last 100 runs for every registered benchmark name, flattened into a single list. The name_filter query parameter is accepted for API compatibility but currently not applied by the handler.",
                    "operationId": "listBenchmarks",
                    "parameters": [{"name": "name_filter", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Filter by benchmark name; accepted but not currently applied"}],
                    "responses": {
                        "200": {"description": "Benchmark runs", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ListBenchmarksResponse"}}}}
                    }
                }
            },
            "/api/breakers": {
                "get": {
                    "summary": "Circuit breaker metrics per model",
                    "description": "Circuit breaker state is tracked inside the LLM client trait object, which the bridge cannot downcast, so this endpoint currently returns an empty breaker list. The model_name filter is accepted but unused.",
                    "operationId": "getBreakerMetrics",
                    "parameters": [{"name": "model_name", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Filter by model; accepted but not currently applied"}],
                    "responses": {
                        "200": {"description": "Breaker metrics (currently always an empty list)", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/BreakerMetricsResponse"}}}}
                    }
                }
            },
            "/api/insights": {
                "get": {
                    "summary": "Meta-learning insights per strategy",
                    "description": "Aggregates the meta-learner's running statistics into per-strategy success rates and durations plus an overall success rate. strategy_filter narrows the result to a single strategy when supplied.",
                    "operationId": "getLearningInsights",
                    "parameters": [{"name": "strategy_filter", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Return only this strategy; omit for all"}],
                    "responses": {
                        "200": {"description": "Learning insights", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/LearningInsightsResponse"}}}}
                    }
                }
            },
            "/api/anomaly": {
                "get": {
                    "summary": "Anomaly reports for an SOP",
                    "description": "Returns the anomalies detected by the cognitive loop's AnomalyDetector (fuel, duration and error-rate deviations), newest last. The detector keeps a bounded buffer of the most recent detections; results are scoped to the supplied sop_id. An empty array means the loop observed no anomalies for that run.",
                    "operationId": "getAnomalyReports",
                    "parameters": [{"name": "sop_id", "in": "query", "required": true, "schema": {"type": "string"}, "description": "Cognitive-loop run to report on (the sop_id passed to run_cognitive_loop)"}],
                    "responses": {
                        "200": {"description": "Anomaly reports for the run (possibly empty)", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/AnomalyReport"}}}}}
                    }
                }
            },

            // ── Plugins ──────────────────────────────────────────────────
            "/api/plugins": {
                "get": {
                    "summary": "List registered WASM plugins",
                    "operationId": "listPlugins",
                    "responses": {
                        "200": {"description": "Plugin list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/PluginDescriptor"}}}}}
                    }
                }
            },
            "/api/plugins/load": {
                "post": {
                    "summary": "Load (register) a WASM plugin",
                    "description": "Registers a plugin descriptor with the plugin manager, which compiles and instantiates the WASM module at wasm_path and exposes it as tool_id. fuel_limit defaults to 0 when omitted, and the checksum is always left unset by this endpoint.",
                    "operationId": "loadPlugin",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/LoadPluginRequest"}}}},
                    "responses": {
                        "200": {"description": "Plugin loaded", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/LoadPluginResponse"}}}},
                        "500": {"description": "Plugin registration failed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/LoadPluginResponse"}}}}
                    }
                }
            },
            "/api/plugins/unload": {
                "post": {
                    "summary": "Unload a WASM plugin by name",
                    "operationId": "unloadPlugin",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/UnloadPluginRequest"}}}},
                    "responses": {
                        "200": {"description": "Plugin unloaded", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/UnloadPluginResponse"}}}},
                        "500": {"description": "Unload failed (e.g. no such plugin)", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/UnloadPluginResponse"}}}}
                    }
                }
            },

            // ── JCode Delegation ─────────────────────────────────────────
            "/api/jcode/call": {
                "post": {
                    "summary": "Delegate a task to JCode over the sandbox bridge",
                    "description": "Forwards {task_id, goal, context} to the jcode/call tool on the sandbox RPC client and returns the raw tool output as a string in `result`.",
                    "operationId": "callJcode",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CallJcodeRequest"}}}},
                    "responses": {
                        "200": {"description": "JCode call completed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CallJcodeResponse"}}}},
                        "400": {"description": "Context could not be encoded", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CallJcodeResponse"}}}},
                        "500": {"description": "JCode call failed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CallJcodeResponse"}}}}
                    }
                }
            },

            // ── Chaos Engineering ────────────────────────────────────────
            "/api/chaos/start": {
                "post": {
                    "summary": "Start a chaos experiment",
                    "description": "Injects faults into matching operations for the configured duration. fault_types accepts LlmTimeout | LlmGarbage | ToolCrash | ToolHang | StorageWriteFailure | StorageReadFailure | NetworkPartition | RandomDelay(<ms>); unrecognised entries are silently dropped. An empty target_operations list means all operations. The returned experiment_id is generated by the handler and is not tracked by the chaos runner itself, so /api/chaos/status ignores it.",
                    "operationId": "chaosStart",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ChaosStartRequest"}}}},
                    "responses": {
                        "200": {"description": "Experiment started", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ChaosStartResponse"}}}}
                    }
                }
            },
            "/api/chaos/stop": {
                "post": {
                    "summary": "Stop the running chaos experiment",
                    "description": "Stops whichever experiment is currently running and returns its final counters. experiment_id is accepted in the body but unused — the runner tracks a single active experiment.",
                    "operationId": "chaosStop",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ChaosStopRequest"}}}},
                    "responses": {
                        "200": {"description": "Experiment stopped with final results", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ChaosStopResponse"}}}},
                        "404": {"description": "No experiment was running", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ChaosStopResponse"}}}}
                    }
                }
            },
            "/api/chaos/status": {
                "get": {
                    "summary": "Get chaos experiment status",
                    "description": "Reports whether an experiment is currently running. experiment_id is accepted as a query parameter but unused — the runner tracks a single active experiment. Counter fields in `result` are placeholders while an experiment is active.",
                    "operationId": "chaosStatus",
                    "parameters": [{"name": "experiment_id", "in": "query", "required": true, "schema": {"type": "string"}, "description": "Accepted but unused; the runner tracks a single active experiment"}],
                    "responses": {
                        "200": {"description": "Chaos status", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ChaosStatusResponse"}}}}
                    }
                }
            }
        }
    })
}
