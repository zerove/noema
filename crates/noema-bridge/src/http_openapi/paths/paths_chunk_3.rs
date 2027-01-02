//! OpenAPI paths 分块 paths_chunk_3。

pub(in crate::http_openapi) fn paths_chunk_3() -> serde_json::Value {
    serde_json::json!({
        "paths": {
            "/api/workspaces": {
                "get": {
                    "summary": "List workspaces",
                    "operationId": "listWorkspaces",
                    "responses": {
                        "200": {"description": "Workspace list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/WorkspaceEntry"}}}}}
                    }
                },
                "post": {
                    "summary": "Create workspace",
                    "operationId": "createWorkspace",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CreateWorkspaceRequest"}}}},
                    "responses": {
                        "201": {"description": "Workspace created", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/WorkspaceEntry"}}}}
                    }
                }
            },
            "/api/workspaces/switch": {
                "post": {
                    "summary": "Switch active workspace",
                    "operationId": "switchWorkspace",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SwitchWorkspaceRequest"}}}},
                    "responses": {
                        "200": {"description": "Workspace switched"}
                    }
                }
            },
            "/api/workspaces/current": {
                "get": {
                    "summary": "Get current workspace",
                    "operationId": "getCurrentWorkspace",
                    "responses": {
                        "200": {"description": "Current workspace or null", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/WorkspaceEntry"}}}}
                    }
                }
            },

            "/api/workspaces/{id}": {
                "delete": {
                    "summary": "Delete a workspace",
                    "description": "Removes the workspace registration. Sessions stored under this workspace id are not cascaded by this endpoint.",
                    "operationId": "deleteWorkspace",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Workspace deleted", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/DeleteWorkspaceResponse"}}}},
                        "500": {"description": "Deletion failed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/DeleteWorkspaceResponse"}}}}
                    }
                }
            },

            // ── SOP CRUD ─────────────────────────────────────────────────
            "/api/sops": {
                "get": {
                    "summary": "List SOPs",
                    "operationId": "listSops",
                    "parameters": [{
                        "name": "X-Noema-Workspace-Id",
                        "in": "header",
                        "required": false,
                        "schema": {"type": "string"}
                    }],
                    "responses": {
                        "200": {"description": "SOP list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/SopDetailResponse"}}}}}
                    }
                },
                "post": {
                    "summary": "Save an SOP",
                    "operationId": "saveSop",
                    "parameters": [{
                        "name": "X-Noema-Workspace-Id",
                        "in": "header",
                        "required": false,
                        "schema": {"type": "string"}
                    }],
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SopSaveRequest"}}}},
                    "responses": {
                        "201": {"description": "SOP saved"}
                    }
                }
            },
            "/api/sops/{id}": {
                "get": {
                    "summary": "Get SOP details",
                    "operationId": "getSop",
                    "parameters": [
                        {"name": "id", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "X-Noema-Workspace-Id", "in": "header", "required": false, "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "SOP details", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SopDetailResponse"}}}}
                    }
                },
                "delete": {
                    "summary": "Delete an SOP",
                    "operationId": "deleteSop",
                    "parameters": [
                        {"name": "id", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "X-Noema-Workspace-Id", "in": "header", "required": false, "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "204": {"description": "SOP deleted"}
                    }
                }
            },

            // ── Experience Engine ────────────────────────────────────────
            "/api/roadmap/delay-alerts": {
                "post": {
                    "summary": "Check milestones for schedule-slippage risk",
                    "operationId": "checkDelayAlerts",
                    "responses": {"200": {"description": "Delay alerts"}}
                }
            },
            "/api/roadmap/parallel-execution": {
                "post": {
                    "summary": "Suggest goals that could run concurrently",
                    "operationId": "suggestParallelExecution",
                    "responses": {"200": {"description": "Suggestions"}}
                }
            },
            "/api/roadmap/goal-resources": {
                "post": {
                    "summary": "Estimate resource needs for a goal",
                    "operationId": "estimateGoalResources",
                    "responses": {"200": {"description": "Estimate"}}
                }
            },
            "/api/roadmap/proposals/{project_id}": {
                "get": {
                    "summary": "List roadmap change proposals",
                    "operationId": "listProposals",
                    "parameters": [{"name": "project_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Proposals"}}
                }
            },
            "/api/roadmap/proposals/{project_id}/{proposal_id}": {
                "get": {
                    "summary": "Fetch one roadmap change proposal",
                    "operationId": "getProposal",
                    "parameters": [{"name": "project_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {"200": {"description": "Proposal"}}
                }
            },
            "/api/roadmap/proposals/approve": {
                "post": {
                    "summary": "Approve a roadmap change proposal",
                    "operationId": "approveProposal",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object"}}}},
                    "responses": {"200": {"description": "Approved"}}
                }
            },
            "/api/roadmap/proposals/reject": {
                "post": {
                    "summary": "Reject a roadmap change proposal",
                    "operationId": "rejectProposal",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object"}}}},
                    "responses": {"200": {"description": "Rejected"}}
                }
            },
            "/api/cognitive/delegate": {
                "post": {
                    "summary": "Delegate a cognitive task to a specialised agent",
                    "operationId": "delegateCognitiveTask",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object"}}}},
                    "responses": {"200": {"description": "Delegated"}}
                }
            },
            "/api/state": {
                "get": {
                    "summary": "List all state entries for a project",
                    "operationId": "listState",
                    "parameters": [{"name": "project_id", "in": "query", "required": false, "schema": {"type": "string", "default": "default"}}],
                    "responses": {
                        "200": {"description": "State entries", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/StateEntry"}}}}}
                    }
                }
            },
            "/api/state/{key}": {
                "get": {
                    "summary": "Read a single state entry",
                    "operationId": "getState",
                    "parameters": [{"name": "key", "in": "path", "required": true, "schema": {"type": "string"}}, {"name": "project_id", "in": "query", "required": false, "schema": {"type": "string", "default": "default"}}],
                    "responses": {
                        "200": {"description": "State entry", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/StateEntry"}}}},
                        "404": {"description": "No such key"}
                    }
                },
                "put": {
                    "summary": "Create or replace a state entry",
                    "operationId": "setState",
                    "parameters": [{"name": "key", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object", "required": ["value"], "properties": {"project_id": {"type": "string"}, "value": {}}}}}},
                    "responses": {"204": {"description": "Stored"}}
                }
            },
            "/api/vector/search": {
                "post": {
                    "summary": "Semantic search over stored vectors",
                    "operationId": "vectorSearch",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object", "required": ["query"], "properties": {"query": {"type": "string"}, "top_k": {"type": "integer", "default": 5}}}}}},
                    "responses": {
                        "200": {"description": "Scored matches", "content": {"application/json": {"schema": {"type": "array", "items": {"type": "object", "properties": {"key": {"type": "string"}, "score": {"type": "number", "format": "float"}, "metadata": {"type": "object"}}}}}}},
                        "400": {"description": "Empty query"},
                        "503": {"description": "Embedding provider unavailable"}
                    }
                }
            },
            "/api/auth/validate": {
                "post": {
                    "summary": "Validate API credentials before issuing requests",
                    "operationId": "validateAuth",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object", "required": ["api_key"], "properties": {"api_key": {"type": "string"}}}}}},
                    "responses": {
                        "200": {"description": "Credentials accepted", "content": {"application/json": {"schema": {"type": "object", "properties": {"valid": {"type": "boolean"}, "message": {"type": "string"}}}}}},
                        "400": {"description": "Missing api_key"},
                        "401": {"description": "Invalid credentials"}
                    }
                }
            },
            "/api/experience/similar": {
                "post": {
                    "summary": "Query similar experiences",
                    "operationId": "querySimilarExperiences",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExperienceQueryRequest"}}}},
                    "responses": {
                        "200": {"description": "Similar experiences", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ExperienceSimilarResponse"}}}}
                    }
                }
            },
            "/api/experience/share": {
                "post": {
                    "summary": "Share an experience across projects (multi-workspace knowledge transfer)",
                    "operationId": "shareExperience",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ShareExperienceRequest"}}}},
                    "responses": {
                        "200": {"description": "Experience shared", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ShareExperienceResponse"}}}}
                    }
                }
            },
            "/api/experience/unshare": {
                "post": {
                    "summary": "Restore project ownership of a shared experience",
                    "operationId": "unshareExperience",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ShareExperienceRequest"}}}},
                    "responses": {
                        "200": {"description": "Experience ownership restored", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ShareExperienceResponse"}}}},
                        "400": {"description": "Missing project_id"}
                    }
                }
            },
            "/api/experience/shared": {
                "get": {
                    "summary": "List all globally shared experiences",
                    "operationId": "listSharedExperiences",
                    "responses": {
                        "200": {"description": "Shared experiences", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SharedExperiencesResponse"}}}}
                    }
                }
            },

            "/api/experience/capture": {
                "post": {
                    "summary": "Capture a successful plan as a reusable experience",
                    "description": "Parses plan_json into a CognitivePlan and stores it under plan_id in the experience bank so later runs can retrieve it via /api/experience/similar. project_id resolves from the x-project-id header first, then the body field, then \"default\".",
                    "operationId": "captureExperience",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CaptureExperienceRequest"}}}},
                    "responses": {
                        "200": {"description": "Experience captured", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CaptureExperienceResponse"}}}},
                        "400": {"description": "plan_json is not a valid CognitivePlan", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CaptureExperienceResponse"}}}},
                        "500": {"description": "Capture failed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CaptureExperienceResponse"}}}}
                    }
                }
            },
            "/api/feedback": {
                "post": {
                    "summary": "Submit execution feedback and trigger evolution",
                    "description": "Parses feedback_json into an ExecutionFeedback and hands it to the cognitive evolution loop, returning the resulting evolution record serialized as evolution_json. project_id resolves from the x-project-id header first, then the body field, then \"default\".",
                    "operationId": "submitFeedback",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SubmitFeedbackRequest"}}}},
                    "responses": {
                        "200": {"description": "Feedback accepted and evolution produced", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SubmitFeedbackResponse"}}}},
                        "400": {"description": "feedback_json is not a valid ExecutionFeedback", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SubmitFeedbackResponse"}}}},
                        "500": {"description": "Evolution failed", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SubmitFeedbackResponse"}}}}
                    }
                }
            },

            // ── 联邦策略权重（v0.4.0 Phase B，ADR-017）────────────────────
            "/api/strategy/weights": {
                "get": {
                    "summary": "Get the federated strategy weights view",
                    "description": "Returns the cluster-wide strategy weight snapshot: per-node strategy statistics plus the aggregated view. Each node reports strategy statistics through the StateProposal cluster event and the bridge merges them by generation. An empty view means no node has reported yet.",
                    "operationId": "getStrategyWeights",
                    "responses": {
                        "200": {"description": "Federated strategy weights", "content": {"application/json": {"schema": {"type": "object", "description": "node_count (integer), nodes (array), aggregate (object of strategy stats), best (strategy pick or null)"}}}}
                    }
                }
            },
            "/api/cluster/status": {
                "get": {
                    "summary": "Get cluster coordination status",
                    "description": "Read-only snapshot of cluster coordination state: config (enabled/name/peer TTL/strategy sync interval; control plane removed, always unconfigured), peer manager view (self/leader/size, state_proposal_broadcasts, experience_sync counters incl. reject breakdown), control_plane empty status, consensus trait view (leader/is_leader), and peer list with last_seen age. Does not change propagation, merge, or decision paths.",
                    "operationId": "getClusterStatus",
                    "responses": {
                        "200": {"description": "Cluster coordination status", "content": {"application/json": {"schema": {"type": "object", "description": "enabled, cluster_name, config, control_plane, peer_manager (incl. experience_sync), consensus, peers"}}}},
                        "401": {"description": "Unauthorized (only when REST auth is enabled: bearer token or JWT)"}
                    },
                    "security": [{"bearerAuth": []}]
                }
            },
            "/api/cluster/control/leases/{key}": {
                "get": {
                    "summary": "Get control-plane lease (removed; read-only, always DISABLED)",
                    "description": "Control plane removed (single-node). Read-only lease query always returns status_code DISABLED with empty fields; does not change state.",
                    "operationId": "getControlLease",
                    "parameters": [{"name": "key", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Lease query result", "content": {"application/json": {"schema": {"type": "object", "description": "found, key, owner, generation, expires_at_unix_ms, last_request_id, status_code, status_message"}}}},
                        "401": {"description": "Unauthorized (only when REST auth is enabled: bearer token or JWT)"}
                    },
                    "security": [{"bearerAuth": []}]
                }
            },

            // ── Roadmap ──────────────────────────────────────────────────
        }
    })
}
