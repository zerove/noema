//! OpenAPI schemas 分块 schemas_chunk_8（predictions / cost / benchmarks / breakers / learning / anomalies / plugins）。

pub(in crate::http_openapi) fn schemas_chunk_8() -> serde_json::Value {
    serde_json::json!({
        "schemas": {
            "PredictCompletionRequest": {
                    "type": "object",
                    "required": ["project_id"],
                    "properties": {"project_id": {"type": "string"}}
                },
                "MilestoneTimePrediction": {
                    "type": "object",
                    "description": "Per-milestone completion forecast with a 95% confidence interval",
                    "properties": {
                        "milestone_id": {"type": "string"},
                        "name": {"type": "string"},
                        "estimated_remaining_secs": {"type": "number", "format": "double"},
                        "ci_lower_secs": {"type": "number", "format": "double", "description": "95% confidence interval lower bound (secs)"},
                        "ci_upper_secs": {"type": "number", "format": "double", "description": "95% confidence interval upper bound (secs)"},
                        "progress_pct": {"type": "number", "format": "double"},
                        "remaining_goals": {"type": "integer"},
                        "risk_level": {"type": "string", "description": "low | medium | high | done"},
                        "velocity_goals_per_sec": {"type": "number", "format": "double", "description": "Historical throughput in goals/sec"}
                    }
                },
                "CompletionTimePrediction": {
                    "type": "object",
                    "description": "Project-level completion forecast derived from historical execution velocity",
                    "properties": {
                        "project_id": {"type": "string"},
                        "project_name": {"type": "string"},
                        "overall_progress_pct": {"type": "number", "format": "double"},
                        "remaining_goals": {"type": "integer"},
                        "estimated_total_remaining_secs": {"type": "number", "format": "double"},
                        "ci_lower_total_secs": {"type": "number", "format": "double", "description": "95% confidence interval lower bound (secs)"},
                        "ci_upper_total_secs": {"type": "number", "format": "double", "description": "95% confidence interval upper bound (secs)"},
                        "milestone_predictions": {"type": "array", "items": {"$ref": "#/components/schemas/MilestoneTimePrediction"}},
                        "estimated_completion_order": {"type": "array", "items": {"type": "string"}, "description": "Milestone ids in predicted completion order"},
                        "risk_level": {"type": "string", "description": "low | medium | high | done"},
                        "overall_velocity_goals_per_sec": {"type": "number", "format": "double"},
                        "has_sufficient_data": {"type": "boolean", "description": "False when history was too sparse for the projection to be meaningful"}
                    }
                },
                "ProjectCostsRequest": {
                    "type": "object",
                    "required": ["project_id", "total_goals", "completed_goals"],
                    "properties": {
                        "project_id": {"type": "string"},
                        "total_goals": {"type": "integer", "description": "Total goals planned for the project"},
                        "completed_goals": {"type": "integer", "description": "Goals already completed"}
                    }
                },
                "CostProjection": {
                    "type": "object",
                    "description": "Extrapolated remaining cost and duration for a project",
                    "properties": {
                        "total_goals": {"type": "integer"},
                        "completed_goals": {"type": "integer"},
                        "remaining_goals": {"type": "integer"},
                        "avg_cost_per_goal": {"type": "number", "format": "double"},
                        "avg_duration_per_goal_secs": {"type": "number", "format": "double"},
                        "projected_remaining_cost": {"type": "number", "format": "double"},
                        "projected_remaining_duration_secs": {"type": "number", "format": "double"},
                        "confidence": {"type": "number", "format": "double", "description": "Confidence in the projection, 0.0-1.0"}
                    }
                },
                "FindBottlenecksRequest": {
                    "type": "object",
                    "required": ["project_id"],
                    "properties": {"project_id": {"type": "string"}}
                },
                "Bottleneck": {
                    "type": "object",
                    "description": "A goal identified as a bottleneck in the execution pipeline",
                    "properties": {
                        "goal_id": {"type": "string"},
                        "description": {"type": "string"},
                        "failure_count": {"type": "integer"},
                        "avg_duration_secs": {"type": "number", "format": "double"},
                        "blocking_count": {"type": "integer", "description": "How many other goals this one blocked"},
                        "severity": {"type": "string", "description": "low | medium | high"}
                    }
                },
                "FindBottlenecksResponse": {
                    "type": "object",
                    "properties": {
                        "bottlenecks": {"type": "array", "items": {"$ref": "#/components/schemas/Bottleneck"}}
                    }
                },

                // ── Benchmarks / Breakers / Learning Insights / Anomaly ────

                "BenchmarkEntry": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"},
                        "duration_secs": {"type": "number", "format": "double"},
                        "timestamp": {"type": "integer", "format": "int64", "description": "Epoch seconds"},
                        "success": {"type": "boolean"},
                        "metrics_json": {"type": "string", "description": "JSON-encoded metric map"}
                    }
                },
                "ListBenchmarksResponse": {
                    "type": "object",
                    "properties": {
                        "benchmarks": {"type": "array", "items": {"$ref": "#/components/schemas/BenchmarkEntry"}, "description": "Recent runs across all benchmark names, flattened"}
                    }
                },
                "BreakerStatus": {
                    "type": "object",
                    "properties": {
                        "model_name": {"type": "string"},
                        "state": {"type": "string"},
                        "failure_count": {"type": "integer", "format": "int32"},
                        "success_count": {"type": "integer", "format": "int32"}
                    }
                },
                "BreakerMetricsResponse": {
                    "type": "object",
                    "properties": {
                        "breakers": {"type": "array", "items": {"$ref": "#/components/schemas/BreakerStatus"}, "description": "Currently always empty; breaker state lives behind the LlmClient trait object"}
                    }
                },
                "StrategyInsight": {
                    "type": "object",
                    "properties": {
                        "strategy": {"type": "string"},
                        "total_uses": {"type": "integer", "format": "int64"},
                        "successes": {"type": "integer", "format": "int64"},
                        "failures": {"type": "integer", "format": "int64"},
                        "avg_duration_secs": {"type": "number", "format": "double"},
                        "success_rate": {"type": "number", "format": "double"}
                    }
                },
                "LearningInsightsResponse": {
                    "type": "object",
                    "properties": {
                        "total_samples": {"type": "integer", "format": "int64"},
                        "overall_success_rate": {"type": "number", "format": "double"},
                        "strategies": {"type": "array", "items": {"$ref": "#/components/schemas/StrategyInsight"}}
                    }
                },
                "AnomalyReport": {
                    "type": "object",
                    "properties": {
                        "node_name": {"type": "string"},
                        "severity": {"type": "string"},
                        "metric": {"type": "string"},
                        "observed": {"type": "number", "format": "double"},
                        "expected": {"type": "number", "format": "double"},
                        "description": {"type": "string"},
                        "timestamp": {"type": "integer", "format": "int64", "description": "Epoch seconds"}
                    }
                },

                // ── Plugins ────────────────────────────────────────────────

                "PluginDescriptor": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"},
                        "version": {"type": "string"},
                        "wasm_path": {"type": "string"},
                        "tool_id": {"type": "string"},
                        "fuel_limit": {"type": "integer", "format": "int64"},
                        "checksum": {"type": "string", "description": "Empty when the plugin was loaded without a checksum"}
                    }
                },
                "LoadPluginRequest": {
                    "type": "object",
                    "required": ["name", "version", "wasm_path", "tool_id"],
                    "properties": {
                        "name": {"type": "string"},
                        "version": {"type": "string"},
                        "wasm_path": {"type": "string", "description": "Filesystem path to the plugin's .wasm module"},
                        "tool_id": {"type": "string", "description": "Tool id the plugin is exposed under"},
                        "fuel_limit": {"type": "integer", "format": "int64", "description": "Fuel ceiling for plugin execution; defaults to 0 when omitted"}
                    }
                },
                "LoadPluginResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "error": {"type": "string"}
                    }
                },
                "UnloadPluginRequest": {
                    "type": "object",
                    "required": ["name"],
                    "properties": {"name": {"type": "string"}}
                },
                "UnloadPluginResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "error": {"type": "string"}
                    }
                },

                // ── JCode Delegation ───────────────────────────────────────

                "CallJcodeRequest": {
                    "type": "object",
                    "required": ["task_id", "goal", "context_json"],
                    "properties": {
                        "task_id": {"type": "string"},
                        "goal": {"type": "string"},
                        "context_json": {"type": "string", "description": "Context forwarded verbatim as the `context` field of the jcode/call payload"}
                    }
                },
                "CallJcodeResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "result": {"type": "string", "description": "Raw JCode tool output as a UTF-8 string; empty on failure"},
                        "error": {"type": "string"}
                    }
                },

                // ── Chaos Engineering ──────────────────────────────────────

                "ChaosStartRequest": {
                    "type": "object",
                    "required": ["name", "fault_types", "fault_probability", "duration_seconds", "target_operations"],
                    "properties": {
                        "name": {"type": "string"},
                        "fault_types": {
                            "type": "array",
                            "items": {"type": "string"},
                            "description": "LlmTimeout | LlmGarbage | ToolCrash | ToolHang | StorageWriteFailure | StorageReadFailure | NetworkPartition | RandomDelay(<ms>); unrecognised entries are dropped"
                        },
                        "fault_probability": {"type": "number", "format": "double", "description": "Per-operation probability of injecting a fault, 0.0-1.0"},
                        "duration_seconds": {"type": "integer", "format": "int64"},
                        "target_operations": {"type": "array", "items": {"type": "string"}, "description": "Operations to fault; an empty list targets all operations"}
                    }
                },
                "ChaosStartResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "experiment_id": {"type": "string", "description": "Handler-generated UUID; not tracked by the chaos runner, so /api/chaos/status ignores it"},
                        "error": {"type": "string"}
                    }
                },
                "ChaosStopRequest": {
                    "type": "object",
                    "required": ["experiment_id"],
                    "properties": {
                        "experiment_id": {"type": "string", "description": "Accepted but unused; the runner stops whichever experiment is currently active"}
                    }
                },
                "ChaosExperimentResult": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"},
                        "operations_attempted": {"type": "integer", "format": "int64"},
                        "operations_succeeded": {"type": "integer", "format": "int64"},
                        "operations_failed": {"type": "integer", "format": "int64"},
                        "faults_injected": {"type": "integer", "format": "int64"},
                        "success_rate": {"type": "number", "format": "double"}
                    }
                },
                "ChaosStopResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "result": {"$ref": "#/components/schemas/ChaosExperimentResult"},
                        "error": {"type": "string"}
                    }
                },
                "ChaosStatusResponse": {
                    "type": "object",
                    "properties": {
                        "running": {"type": "boolean"},
                        "result": {"$ref": "#/components/schemas/ChaosExperimentResult", "description": "Placeholder counters while an experiment is active"}
                    }
                }
        }
    })
}
