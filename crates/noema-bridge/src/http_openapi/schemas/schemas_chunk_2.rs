//! OpenAPI schemas 分块 schemas_chunk_2（cognitive trace / stage metrics）。

pub(in crate::http_openapi) fn schemas_chunk_2() -> serde_json::Value {
    serde_json::json!({
        "schemas": {
                "CognitiveTraceEntry": {
                    "type": "object",
                    "description": "A single recorded cognitive decision (explainability primitive)",
                    "properties": {
                        "timestamp_ms": {"type": "integer", "description": "Epoch milliseconds when the decision was recorded"},
                        "sop_id": {"type": "string", "description": "SOP the decision belongs to"},
                        "event": {"$ref": "#/components/schemas/ExecutionEvent"}
                    }
                },
                "ExecutionEvent": {
                    "type": "object",
                    "description": "One cognitive execution event (serde externally tagged). Variants: NodeStarted | NodeCompleted | NodeFailed | ToolCall | TokenUsage | ExecutionComplete | CognitivePlan | CognitiveStep | MicroReflection | CognitiveComplete.",
                    "properties": {
                        "ToolCall": {
                            "type": "object",
                            "description": "Tool invocation progress: tool_id, phase (started|completed|failed), duration_ms (optional), success (optional), error (optional)"
                        },
                        "TokenUsage": {
                            "type": "object",
                            "description": "LLM token usage: model (optional), prompt_tokens, completion_tokens, total_tokens"
                        },
                        "CognitiveStep": {
                            "type": "object",
                            "description": "Loop phase update with metrics: step, message, metrics (iteration, deviation, confidence, progress, token_cost, stability, info_gain)"
                        },
                        "MicroReflection": {
                            "type": "object",
                            "description": "Prediction vs actual per node: node_name, prediction, actual, decision, updates, reason"
                        }
                    }
                },
                "CognitiveTraceResponse": {
                    "type": "object",
                    "properties": {
                        "entries": {
                            "type": "array",
                            "items": {"$ref": "#/components/schemas/CognitiveTraceEntry"},
                            "description": "Recent cognitive decisions, newest first"
                        }
                    }
                },
                "CognitiveTraceSummary": {
                    "type": "object",
                    "description": "Cross-session health summary aggregated from persisted cognitive decisions",
                    "properties": {
                        "total_decisions": {"type": "integer", "description": "Records aggregated"},
                        "step_count": {"type": "integer", "description": "CognitiveStep count"},
                        "reflection_count": {"type": "integer", "description": "MicroReflection count"},
                        "avg_deviation": {"type": "number", "format": "double", "description": "Mean deviation across metric-bearing steps"},
                        "avg_confidence": {"type": "number", "format": "double", "description": "Mean confidence"},
                        "avg_stability": {"type": "number", "format": "double", "description": "Mean stability"},
                        "avg_info_gain": {"type": "number", "format": "double", "description": "Mean information gain"},
                        "total_token_cost": {"type": "integer", "description": "Cumulative token cost"},
                        "decision_counts": {"type": "object", "additionalProperties": {"type": "integer"}, "description": "Micro-reflection decision distribution (CONTINUE/ADJUST/PIVOT -> count)"},
                        "first_timestamp_ms": {"type": "integer", "description": "Earliest record in window (epoch ms)"},
                        "last_timestamp_ms": {"type": "integer", "description": "Newest record in window (epoch ms)"}
                    }
                },
                "CognitiveStageMetricSnapshot": {
                    "type": "object",
                    "description": "Per-stage cognitive loop aggregate counters (in-process, observability-only)",
                    "properties": {
                        "stage": {"type": "string", "description": "Stage name (predict/execute/reflect/evolve)"},
                        "count": {"type": "integer", "description": "Stage execution count"},
                        "duration_seconds_total": {"type": "number", "format": "double", "description": "Total stage duration in seconds"},
                        "tokens_total": {"type": "integer", "description": "Total estimated token usage"}
                    }
                },
                "CognitiveStageMetricsResponse": {
                    "type": "object",
                    "properties": {
                        "stages": {
                            "type": "array",
                            "items": {"$ref": "#/components/schemas/CognitiveStageMetricSnapshot"},
                            "description": "Per-stage aggregate counters"
                        }
                    }
                },
        }
    })
}
