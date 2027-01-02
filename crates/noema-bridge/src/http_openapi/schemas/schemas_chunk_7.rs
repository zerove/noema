//! OpenAPI schemas 分块 schemas_chunk_7（roadmap / intervention / tools / feedback）。

pub(in crate::http_openapi) fn schemas_chunk_7() -> serde_json::Value {
    serde_json::json!({
        "schemas": {
            "CreateProjectRequest": {
                    "type": "object",
                    "required": ["id", "name", "description"],
                    "properties": {
                        "id": {"type": "string"},
                        "name": {"type": "string"},
                        "description": {"type": "string"}
                    }
                },
                "AddMilestoneRequest": {
                    "type": "object",
                    "required": ["project_id", "milestone"],
                    "properties": {
                        "project_id": {"type": "string"},
                        "milestone": {"$ref": "#/components/schemas/Milestone"}
                    }
                },
                "Milestone": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "title": {"type": "string"},
                        "description": {"type": "string"},
                        "status": {"type": "string"},
                        "phases": {"type": "array", "items": {"$ref": "#/components/schemas/Phase"}}
                    }
                },
                "AddPhaseRequest": {
                    "type": "object",
                    "required": ["project_id", "milestone_id", "phase"],
                    "properties": {
                        "project_id": {"type": "string"},
                        "milestone_id": {"type": "string"},
                        "phase": {"$ref": "#/components/schemas/Phase"}
                    }
                },
                "Phase": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "title": {"type": "string"},
                        "description": {"type": "string"},
                        "goals": {"type": "array", "items": {"$ref": "#/components/schemas/GoalRef"}}
                    }
                },
                "UpdateGoalStatusRequest": {
                    "type": "object",
                    "required": ["project_id", "milestone_id", "phase_id", "status"],
                    "properties": {
                        "project_id": {"type": "string"},
                        "milestone_id": {"type": "string"},
                        "phase_id": {"type": "string"},
                        "status": {"type": "string"}
                    }
                },
                "GoalRef": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "description": {"type": "string"},
                        "status": {"type": "string"}
                    }
                },

                // ── Cognitive Map Live Intervention ──────────────────────────

                "InterventionRequest": {
                    "type": "object",
                    "required": ["action"],
                    "properties": {
                        "action": {"type": "string", "description": "abort | pause | resume | redirect; matched case-insensitively. Unrecognised values are broadcast but never applied."},
                        "target_node": {"type": "string", "description": "Node to jump to; required for the redirect action, ignored otherwise"},
                        "reason": {"type": "string", "description": "Free-form reason recorded in the broadcast intervention event"}
                    }
                },
                "InterventionResponse": {
                    "type": "object",
                    "description": "Outcome of a live intervention request. applied=false means the SOP had no entry in active_executions (it may have already finished) but the intervention event was still broadcast.",
                    "properties": {
                        "sop_id": {"type": "string"},
                        "action": {"type": "string", "description": "Action as lower-cased by the handler"},
                        "applied": {"type": "boolean", "description": "Whether the action mutated the active execution"},
                        "message": {"type": "string"}
                    }
                },

                // ── Tool Execution (by tool id) ─────────────────────────────

                "ExecuteToolRequest": {
                    "type": "object",
                    "required": ["tool_id", "args_json"],
                    "properties": {
                        "tool_id": {"type": "string"},
                        "args_json": {"type": "string", "description": "Raw JSON string passed to the tool as its argument bytes"},
                        "fuel_limit": {"type": "integer", "format": "int64", "description": "Fuel ceiling for the tool call; falls back to the bridge default when omitted"}
                    }
                },
                "ExecuteToolResponse": {
                    "type": "object",
                    "properties": {
                        "status": {"type": "string", "description": "SUCCESS on 200; on failure the status field carries \"ERROR: <message>\""},
                        "result_json": {"type": "string", "description": "Raw tool output as a UTF-8 string (lossy); empty on failure"}
                    }
                },

                // ── Skill Detail ───────────────────────────────────────────

                "SkillDetailResponse": {
                    "type": "object",
                    "properties": {
                        "found": {"type": "boolean"},
                        "skill": {"$ref": "#/components/schemas/SkillMetadata"}
                    }
                },

                // ── Workspace Deletion ─────────────────────────────────────

                "DeleteWorkspaceResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "error": {"type": "string"}
                    }
                },

                // ── Feedback & Experience Capture ───────────────────────────

                "SubmitFeedbackRequest": {
                    "type": "object",
                    "required": ["feedback_json"],
                    "properties": {
                        "feedback_json": {"type": "string", "description": "JSON-encoded ExecutionFeedback"},
                        "project_id": {"type": "string", "description": "Target project; the x-project-id header takes precedence, \"default\" is used when neither is set"}
                    }
                },
                "SubmitFeedbackResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "error": {"type": "string"},
                        "evolution_json": {"type": "string", "description": "JSON-encoded evolution record produced from the feedback; empty on failure"}
                    }
                },
                "CaptureExperienceRequest": {
                    "type": "object",
                    "required": ["plan_id", "plan_json"],
                    "properties": {
                        "plan_id": {"type": "string", "description": "Storage key the plan is captured under"},
                        "plan_json": {"type": "string", "description": "JSON-encoded CognitivePlan"},
                        "project_id": {"type": "string", "description": "Target project; the x-project-id header takes precedence, \"default\" is used when neither is set"}
                    }
                },
                "CaptureExperienceResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "error": {"type": "string"}
                    }
                },

                // ── Roadmap Prediction & Resource Optimization ──────────────

                }
    })
}
