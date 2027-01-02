//! OpenAPI schemas 分块 schemas_chunk_6（workspace / SOP / topology / experience / skills）。

pub(in crate::http_openapi) fn schemas_chunk_6() -> serde_json::Value {
    serde_json::json!({
        "schemas": {
            "CreateWorkspaceRequest": {
                    "type": "object",
                    "required": ["name", "project_id", "root_dir"],
                    "properties": {
                        "name": {"type": "string"},
                        "project_id": {"type": "string"},
                        "root_dir": {"type": "string"}
                    }
                },
                "SwitchWorkspaceRequest": {
                    "type": "object",
                    "required": ["id"],
                    "properties": {"id": {"type": "string"}}
                },

                "SopSaveRequest": {
                    "type": "object",
                    "required": ["id", "name", "config"],
                    "properties": {
                        "id": {"type": "string"},
                        "name": {"type": "string"},
                        "version": {"type": "string"},
                        "config": {"$ref": "#/components/schemas/SOPGraphConfig"}
                    }
                },
                "SOPGraphConfig": {
                    "type": "object",
                    "description": "DAG configuration for an SOP",
                    "properties": {
                        "nodes": {"type": "array", "items": {"type": "object"}},
                        "edges": {"type": "array", "items": {"type": "object"}},
                        "metadata": {"type": "object"}
                    }
                },
                "SopDetailResponse": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "name": {"type": "string"},
                        "version": {"type": "string"},
                        "config": {"$ref": "#/components/schemas/SOPGraphConfig"}
                    }
                },

                "CogMapResponse": {
                    "type": "object",
                    "properties": {
                        "map": {"description": "Cognitive map object or null"},
                        "status": {"type": "string"}
                    }
                },

                "TopologyListResponse": {
                    "type": "object",
                    "required": ["nodes", "updated_at"],
                    "properties": {
                        "nodes": {"type": "array", "items": {"$ref": "#/components/schemas/TopologyNodeResponse"}},
                        "updated_at": {"type": "integer", "format": "int64", "description": "Unix seconds"}
                    }
                },
                "TopologyNodeResponse": {
                    "type": "object",
                    "required": ["id", "name", "status", "role", "children"],
                    "properties": {
                        "id": {"type": "string"},
                        "name": {"type": "string"},
                        "status": {"type": "string"},
                        "role": {"type": "string"},
                        "children": {"type": "array", "items": {"type": "string"}}
                    }
                },

                "StateEntry": {"type": "object", "required": ["key", "value"], "properties": {"key": {"type": "string"}, "value": {}}},
            "ExperienceQueryRequest": {
                    "type": "object",
                    "required": ["query_text"],
                    "properties": {
                        "query_text": {"type": "string"},
                        "action_id": {"type": "string"},
                        "limit": {"type": "integer"}
                    }
                },
                "ExperienceSimilarResponse": {
                    "type": "object",
                    "properties": {
                        "experiences": {
                            "type": "array",
                            "items": {"type": "object"}
                        }
                    }
                },
                "ShareExperienceRequest": {
                    "type": "object",
                    "required": ["exp_key"],
                    "properties": {
                        "exp_key": {"type": "string"},
                        "project_id": {"type": "string"}
                    }
                },
                "ShareExperienceResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "error": {"type": "string"}
                    }
                },
                "SharedExperiencesResponse": {
                    "type": "object",
                    "properties": {
                        "experiences": {
                            "type": "array",
                            "items": {"type": "object"}
                        }
                    }
                },
                "SkillSearchResponse": {
                    "type": "object",
                    "properties": {
                        "results": {
                            "type": "array",
                            "items": {"type": "object"}
                        }
                    }
                },
                "PublishSkillRequest": {
                    "type": "object",
                    "required": ["registry_url", "skill_id"],
                    "properties": {
                        "registry_url": {"type": "string"},
                        "skill_id": {"type": "string"}
                    }
                },
                "PublishSkillResponse": {
                    "type": "object",
                    "properties": {
                        "success": {"type": "boolean"},
                        "entry": {"type": "object"},
                        "error": {"type": "string"}
                    }
                },
                "PeerSkillListResponse": {
                    "type": "object",
                    "properties": {
                        "skills": {
                            "type": "array",
                            "items": {"type": "object"}
                        }
                    }
                },
                "SkillBundle": {
                    "type": "object",
                    "properties": {
                        "metadata": {"type": "object"},
                        "required_tools": {
                            "type": "array",
                            "items": {"type": "string"}
                        }
                    }
                },

                // ── Roadmap ──────────────────────────────────────────────────
        }
    })
}
