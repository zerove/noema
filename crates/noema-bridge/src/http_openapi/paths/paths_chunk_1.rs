//! OpenAPI paths 分块 paths_chunk_1。

pub(in crate::http_openapi) fn paths_chunk_1() -> serde_json::Value {
    serde_json::json!({
        "paths": {
            // ── Health ───────────────────────────────────────────────────
            "/health": {
                "get": {
                    "summary": "Health check",
                    "operationId": "health",
                    "responses": {
                        "200": {
                            "description": "Service is healthy",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/HealthResponse"}}}
                        }
                    }
                }
            },
            "/health/deep": {
                "get": {
                    "summary": "Deep health check (per-component status)",
                    "description": "Probe every startup dependency (session DB, shared HTTP client, kernel) and report per-component status. Returns 200 when all OK; 207 Multi-Status on partial degradation. Use for K8s readiness probes or the TUI `:health` panel.",
                    "operationId": "healthDeep",
                    "responses": {
                        "200": {
                            "description": "All components healthy",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/HealthDeepResponse"}}}
                        },
                        "207": {
                            "description": "Partial degradation; see components for detail",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/HealthDeepResponse"}}}
                        }
                    }
                }
            },
            "/health/live": {
                "get": {
                    "summary": "K8s liveness probe (always 200 if process responds)",
                    "description": "Returns 200 unconditionally as long as the HTTP server is responsive. Does NOT check any dependencies (avoids pod restarts from transient downstream issues). Suitable for K8s livenessProbe.",
                    "operationId": "healthLive",
                    "responses": {
                        "200": {
                            "description": "Process is alive",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/HealthResponse"}}}
                        }
                    }
                }
            },
            "/health/ready": {
                "get": {
                    "summary": "K8s readiness probe (200 when all dependencies OK, 503 otherwise)",
                    "description": "Returns 200 when all critical dependencies (session DB, shared HTTP, kernel) are OK; 503 Service Unavailable on any degradation. Suitable for K8s readinessProbe — traffic only routed to ready pods.",
                    "operationId": "healthReady",
                    "responses": {
                        "200": {
                            "description": "All dependencies healthy",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/HealthDeepResponse"}}}
                        },
                        "503": {
                            "description": "Service unavailable; not ready to receive traffic",
                            "content": {"application/json": {"schema": {"$ref": "#/components/schemas/HealthDeepResponse"}}}
                        }
                    }
                }
            },

            // ── Tool Execution ───────────────────────────────────────────
            "/api/execute": {
                "post": {
                    "summary": "Execute a tool by id",
                    "operationId": "executeTool",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExecuteRequest"}}}},
                    "responses": {
                        "200": {"description": "Execution result", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExecuteResponse"}}}}
                    }
                }
            },

            "/api/tools/execute": {
                "post": {
                    "summary": "Execute a registered tool by id",
                    "description": "Routes args_json to the tool router by tool_id and returns the raw tool output as a string. fuel_limit falls back to the bridge default when omitted. Unlike /api/execute, tool failures are returned as HTTP 500 with status=\"ERROR: <message>\" rather than an error envelope.",
                    "operationId": "executeToolById",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExecuteToolRequest"}}}},
                    "responses": {
                        "200": {"description": "Execution result", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExecuteToolResponse"}}}},
                        "500": {"description": "Tool execution failed; status carries the error message", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExecuteToolResponse"}}}}
                    }
                }
            },

            // ── Goal Execution ──────────────────────────────────────────
            "/api/execute/goal": {
                "post": {
                    "summary": "Execute a goal via SOP",
                    "operationId": "executeGoal",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/GoalExecuteRequest"}}}},
                    "responses": {
                        "200": {"description": "Goal execution result", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/GoalExecuteResponse"}}}},
                        "500": {"description": "Execution failed (may include actionable hint)", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}}
                    }
                }
            },
            "/api/execute/goal/{goal_id}/status": {
                "get": {
                    "summary": "Get goal execution status",
                    "operationId": "getGoalStatus",
                    "parameters": [{"name": "goal_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Goal status", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/GoalStatusResponse"}}}}
                    }
                }
            },
            "/api/execute/goal/{goal_id}/trace": {
                "get": {
                    "summary": "Get goal execution trace",
                    "operationId": "getGoalTrace",
                    "parameters": [{"name": "goal_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Execution trace", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/GoalTraceResponse"}}}}
                    }
                }
            },
            "/api/execute/goal/{goal_id}/stream": {
                "get": {
                    "summary": "Stream goal execution events (SSE)",
                    "operationId": "streamGoal",
                    "parameters": [{"name": "goal_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Server-sent event stream"}
                    }
                }
            },
            "/api/execute/composite": {
                "post": {
                    "summary": "Execute multiple goals as a composite DAG",
                    "operationId": "executeComposite",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CompositeExecuteRequest"}}}},
                    "responses": {
                        "200": {"description": "Composite execution results", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CompositeExecuteResponse"}}}},
                        "500": {"description": "Composite execution failed. sse_sop_id is still returned: node events for this run have already been broadcast by the time the failure is reported, and this id is the only way for a client to subscribe to them.", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CompositeExecuteErrorResponse"}}}}
                    }
                }
            },

            "/api/team/execute": {
                "post": {
                    "summary": "Execute an explicit team plan and broadcast team events to SSE",
                    "operationId": "executeTeamPlan",
                    "description": "Runs a caller-supplied task DAG with the bridge team orchestrator and forwards TeamEvent as Custom SSE events (team_planning / team_plan_ready / team_task_started / team_task_completed / team_conflict_detected / team_workspace_impact / team_impact_retry / team_recovery_retry / team_llm_remediation / team_synthesizing / team_complete / team_error). Every event carries goal_id / project_id / trace_id, so clients can subscribe with GET /api/events?goal_id=<plan.goal_id>&project_id=<id>. Use impact_policy (observe / record_affected / fail_affected_pending; defaults to fail_affected_pending when impact_retry_rounds > 0, else record_affected) to select workspace-impact handling. Set impact_retry_rounds > 0 to automatically retry tasks failed by workspace-impact gating, recovery_retry_rounds > 0 to retry failures by root cause (workspace impact, timeout, transient, unknown; deterministic failures are not retried; takes precedence over impact_retry_rounds), and/or llm_remediation_rounds > 0 for the LLM-driven diagnosis -> remediation tasks -> targeted retry loop (takes precedence over recovery_retry_rounds and impact_retry_rounds). The plan must be supplied explicitly; goal decomposition is exposed separately via gRPC DecomposeGoal.",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/TeamExecuteRequest"}}}},
                    "responses": {
                        "200": {"description": "Team execution report", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/TeamExecuteResponse"}}}},
                        "400": {"description": "Empty goal_id/task list or invalid impact_policy", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}},
                        "500": {"description": "Team execution failed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}}
                    }
                }
            },

            // ── SSE ──────────────────────────────────────────────────────
        }
    })
}
