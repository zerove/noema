//! OpenAPI schemas 分块 schemas_chunk_3（composite / team / errors）。

pub(in crate::http_openapi) fn schemas_chunk_3() -> serde_json::Value {
    serde_json::json!({
        "schemas": {
                "CompositeExecuteRequest": {
                    "type": "object",
                    "required": ["goals"],
                    "properties": {
                        "goals": {"type": "array", "items": {"type": "string"}},
                        "project_id": {"type": "string"},
                        "event_tx": {"type": "boolean"}
                    }
                },
                "TeamExecuteRequest": {
                    "type": "object",
                    "required": ["plan"],
                    "properties": {
                        "plan": {"$ref": "#/components/schemas/TeamPlan"},
                        "project_id": {"type": "string", "description": "Project ownership; falls back to X-Noema-Workspace-Id header or 'default'"},
                        "event_tx": {"type": "boolean", "description": "Forward team events to SSE; None/true forwards, false disables"},
                        "impact_retry_rounds": {"type": "integer", "minimum": 0, "description": "Automatic targeted retry rounds for workspace-impact failures (0 disables)"},
                        "impact_policy": {"type": "string", "enum": ["observe", "record_affected", "fail_affected_pending"], "description": "Workspace-impact policy. Defaults to fail_affected_pending when impact_retry_rounds > 0, otherwise record_affected. Invalid values return 400."},
                        "recovery_retry_rounds": {"type": "integer", "minimum": 0, "description": "Automatic root-cause-directed retry rounds (retryable: workspace impact, timeout, transient, unknown; deterministic failures are not retried). Takes precedence over impact_retry_rounds when both > 0. (0 disables)"},
                        "llm_remediation_rounds": {"type": "integer", "minimum": 0, "description": "LLM-driven diagnosis -> remediation tasks -> targeted retry rounds (M2.1). Requires a configured planner LLM; safely degrades when no LLM is available or the LLM proposes no tasks. Takes precedence over recovery_retry_rounds and impact_retry_rounds when > 0. (0 disables)"}
                    }
                },
                "TeamPlan": {
                    "type": "object",
                    "required": ["goal_id", "tasks"],
                    "properties": {
                        "goal_id": {"type": "string"},
                        "tasks": {"type": "array", "items": {"$ref": "#/components/schemas/TeamTaskNode"}}
                    }
                },
                "TeamTaskNode": {
                    "type": "object",
                    "required": ["id", "agent_id", "tool_id", "args", "depends_on", "read_keys", "write_keys"],
                    "properties": {
                        "id": {"type": "string"},
                        "agent_id": {"type": "string"},
                        "tool_id": {"type": "string"},
                        "args": {"description": "Tool-specific JSON arguments"},
                        "depends_on": {"type": "array", "items": {"type": "string"}},
                        "read_keys": {"type": "array", "items": {"type": "string"}},
                        "write_keys": {"type": "array", "items": {"type": "string"}}
                    }
                },
                "TeamExecuteResponse": {
                    "type": "object",
                    "properties": {
                        "goal_id": {"type": "string"},
                        "success": {"type": "boolean"},
                        "report": {"$ref": "#/components/schemas/TeamReport"},
                        "sse_filter": {"$ref": "#/components/schemas/TeamSseFilter"}
                    }
                },
                "TeamSseFilter": {
                    "type": "object",
                    "properties": {
                        "goal_id": {"type": "string", "description": "Use as ?goal_id= on /api/events"},
                        "project_id": {"type": "string", "description": "Use as ?project_id= on /api/events"}
                    }
                },
                "TeamReport": {
                    "type": "object",
                    "properties": {
                        "goal_id": {"type": "string"},
                        "success": {"type": "boolean"},
                        "task_results": {"type": "array", "items": {"type": "object"}, "description": "Per-task results (task_id/agent_id/success/output/error/duration_ms)"},
                        "synthesis": {"type": "string"},
                        "total_duration_ms": {"type": "integer"},
                        "iterations": {"type": "integer"},
                        "conflict_stats": {"type": "object", "description": "detected/write_write/read_write/serialized_waves/conflict_batches"},
                        "workspace_impact_records": {"type": "array", "items": {"type": "object"}, "description": "batch_index/changed_paths/affected_task_ids"},
                        "processed_change_count": {"type": "integer"}
                    }
                },
                "ErrorResponse": {
                    "type": "object",
                    "description": "Uniform error envelope returned by REST endpoints",
                    "properties": {
                        "error": {"type": "string"},
                        "hint": {"type": "string", "description": "Optional actionable hint for operators/clients"}
                    }
                },

                "BroadcastEventRequest": {
                    "type": "object",
                    "description": "Broadcast a custom event. Top-level sop_id / session_id / project_id declare the event's ownership and are written into the event payload, taking precedence over same-named keys inside payload. Blank values count as absent.",
                    "required": ["event_type", "payload"],
                    "properties": {
                        "event_type": {"type": "string", "description": "Event type delivered as the SSE event name"},
                        "payload": {"description": "Arbitrary JSON payload; non-object payloads are broadcast unchanged"},
                        "sop_id": {"type": "string", "description": "SOP this event belongs to"},
                        "session_id": {"type": "string", "description": "Session this event belongs to"},
                        "project_id": {"type": "string", "description": "Project this event belongs to"}
                    }
                },

                "CompositeExecuteResponse": {
                    "type": "object",
                    "properties": {
                        "results": {
                            "type": "object",
                            "additionalProperties": {"$ref": "#/components/schemas/NodeOutput"},
                            "description": "Map from goal to its output"
                        },
                        "execution_order": {
                            "type": "array",
                            "items": {"type": "string"},
                            "description": "Order goals were executed in"
                        },
                        "sse_sop_id": {
                            "type": "string",
                            "description": "SSE subscription id for this composite run (composite-<uuid>). Individual graph sop_ids are generated inside the kernel and not visible here, so clients must pass this value as ?sop_id= to /api/events to receive node events."
                        }
                    }
                },

                "CompositeExecuteErrorResponse": {
                    "type": "object",
                    "description": "Failure envelope for composite execution. Carries sse_sop_id in addition to the usual error message because the run's node events were already broadcast before the failure was reported; without this id a client that saw those events could not subscribe to them (composite's sop_id is server-generated and not derivable by the client, unlike execute_goal whose sop_id the client supplies).",
                    "required": ["error"],
                    "properties": {
                        "error": {"type": "string"},
                        "hint": {"type": "string", "description": "Optional actionable hint for operators/clients"},
                        "sse_sop_id": {"type": "string", "description": "Same composite-<uuid> value the 200 response would carry; use it as ?sop_id= on /api/events"}
                    }
                },
        }
    })
}
