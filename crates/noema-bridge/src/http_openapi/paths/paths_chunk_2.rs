//! OpenAPI paths 分块 paths_chunk_2。

pub(in crate::http_openapi) fn paths_chunk_2() -> serde_json::Value {
    serde_json::json!({
        "paths": {
            "/api/events": {
                "get": {
                    "summary": "Subscribe to the server-sent event stream",
                    "operationId": "streamEvents",
                    "description": "Long-lived SSE stream. All provided filters are ANDed; blank values are treated as absent. An event is delivered only when it carries every requested dimension (a missing dimension never matches). Every frame carries an `id:` assigned at publish time: a u64 composed of a 32-bit boot epoch (Unix seconds, high bits) and a 32-bit per-process sequence (low bits), so ids stay monotonic across bridge restarts when the clock advances. On reconnect, send the last received id via the `Last-Event-ID` header (preferred) or `?last_event_id=`; the server first replays buffered events with a strictly greater id, then continues live. Replay is bounded by an in-memory window (see /api/events/health `replay` stats). Non-numeric legacy ids (old random UUIDs) are treated as absent. A cursor from a previous process resumes against the new process buffer; only an id greater than the current latest (same-second restart or a future id) skips replay and starts live.",
                    "parameters": [
                        {"name": "events", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Comma-separated event types to include"},
                        {"name": "sop_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Only events carrying this SOP id"},
                        {"name": "session_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Only events carrying this session id"},
                        {"name": "project_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Only events carrying this project id"},
                        {"name": "goal_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Only events carrying this goal id (cognitive iteration / SOP / team execution events)"},
                        {"name": "heartbeat", "in": "query", "required": false, "schema": {"type": "integer", "default": 30}, "description": "Heartbeat interval in seconds; 0 disables"},
                        {"name": "last_event_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Last received event id for reconnect replay. Equivalent to the Last-Event-ID header, which takes precedence when both are present"},
                        {"name": "Last-Event-ID", "in": "header", "required": false, "schema": {"type": "string"}, "description": "Standard SSE reconnect header; identical to ?last_event_id= and wins when both are present"}
                    ],
                    "responses": {
                        "200": {"description": "Server-sent event stream", "content": {"text/event-stream": {"schema": {"type": "string"}}}},
                        "429": {"description": "Too many concurrent SSE connections", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}}
                    }
                }
            },
            "/api/events/broadcast": {
                "post": {
                    "summary": "Broadcast a custom event to SSE subscribers",
                    "operationId": "broadcastEvent",
                    "description": "Top-level sop_id / session_id / project_id declare the event's ownership and take precedence over same-named keys inside payload. Blank values count as absent, leaving any payload-provided dimension intact. The event is always recorded in the replay buffer (bounded window) even when no subscriber is connected; the returned event_id is the publish-time sequence number a client can later use as Last-Event-ID.",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/BroadcastEventRequest"}}}},
                    "responses": {
                        "200": {"description": "Event broadcast; event_id is the publish-time id usable as Last-Event-ID", "content": {"application/json": {"schema": {"type": "object", "properties": {"status": {"type": "string"}, "event_id": {"type": "integer"}}}}}},
                        "500": {"description": "Event recorded but no subscriber was connected at publish time", "content": {"application/json": {"schema": {"type": "object", "properties": {"error": {"type": "string"}, "event_id": {"type": "integer"}}}}}}
                    }
                }
            },
            "/api/events/health": {
                "get": {
                    "summary": "SSE subsystem health",
                    "operationId": "sseHealth",
                    "responses": {
                        "200": {"description": "SSE status plus replay window stats (latest_id high 32 bits = boot_epoch, low 32 bits = per-process sequence)", "content": {"application/json": {"schema": {"type": "object", "properties": {"status": {"type": "string"}, "service": {"type": "string"}, "replay": {"type": "object", "properties": {"buffered": {"type": "integer"}, "capacity": {"type": "integer"}, "latest_id": {"type": "integer"}, "boot_epoch": {"type": "integer"}}}}}}}}
                    }
                }
            },

            // ── Session Management ───────────────────────────────────────
            "/api/sessions": {
                "get": {
                    "summary": "List sessions",
                    "operationId": "listSessions",
                    "responses": {
                        "200": {"description": "Session list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/SessionSummary"}}}}}
                    }
                },
                "post": {
                    "summary": "Create session",
                    "operationId": "createSession",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CreateSessionRequest"}}}},
                    "responses": {
                        "201": {"description": "Session created", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SessionDetail"}}}}
                    }
                }
            },
            "/api/sessions/{id}": {
                "get": {
                    "summary": "Get session details",
                    "operationId": "getSession",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Session details", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SessionDetail"}}}}
                    }
                }
            },
            "/api/sessions/{id}/messages": {
                "post": {
                    "summary": "Add message to session",
                    "operationId": "addMessage",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/AddMessageRequest"}}}},
                    "responses": {
                        "200": {"description": "Message added", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SessionDetail"}}}}
                    }
                }
            },

            // ── Tools & Agents ───────────────────────────────────────────
            "/api/tools": {
                "get": {
                    "summary": "List registered tools",
                    "operationId": "listTools",
                    "responses": {
                        "200": {"description": "Tool list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/ToolEntry"}}}}}
                    }
                }
            },
            "/api/mcp/resources": {
                "get": {
                    "summary": "List MCP resources discovered from connected servers (startup snapshot)",
                    "operationId": "listMcpResources",
                    "responses": {
                        "200": {"description": "MCP resources grouped by server", "content": {"application/json": {"schema": {"type": "array", "items": {"type": "object"}}}}}
                    }
                }
            },
            "/api/mcp/prompts": {
                "get": {
                    "summary": "List MCP prompts discovered from connected servers (startup snapshot)",
                    "operationId": "listMcpPrompts",
                    "responses": {
                        "200": {"description": "MCP prompts grouped by server", "content": {"application/json": {"schema": {"type": "array", "items": {"type": "object"}}}}}
                    }
                }
            },
            "/api/mcp/resources/read": {
                "get": {
                    "summary": "Read an MCP resource on demand via a connected server",
                    "operationId": "mcpReadResource",
                    "parameters": [
                        {"name": "server", "in": "query", "required": true, "schema": {"type": "string"}},
                        {"name": "uri", "in": "query", "required": true, "schema": {"type": "string"}}
                    ],
                    "responses": {
                        "200": {"description": "Resource contents", "content": {"application/json": {"schema": {"type": "object"}}}},
                        "404": {"description": "MCP server not found"},
                        "502": {"description": "MCP server/protocol error"}
                    }
                }
            },
            "/api/mcp/prompts/get": {
                "post": {
                    "summary": "Get an MCP prompt on demand via a connected server",
                    "operationId": "mcpGetPrompt",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object", "required": ["server", "name"], "properties": {"server": {"type": "string"}, "name": {"type": "string"}, "arguments": {"type": "object"}}}}}},
                    "responses": {
                        "200": {"description": "Prompt result", "content": {"application/json": {"schema": {"type": "object"}}}},
                        "404": {"description": "MCP server not found"},
                        "502": {"description": "MCP server/protocol error"}
                    }
                }
            },
            "/api/agents": {
                "get": {
                    "summary": "List registered agents",
                    "operationId": "listAgents",
                    "responses": {
                        "200": {"description": "Agent list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/AgentEntry"}}}}}
                    }
                }
            },

            // ── Skills ───────────────────────────────────────────────────
            "/api/skills": {
                "get": {
                    "summary": "List local skill entries",
                    "operationId": "listSkills",
                    "responses": {
                        "200": {"description": "Skill list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/SkillEntry"}}}}}
                    }
                }
            },
            "/api/skills/{id}": {
                "get": {
                    "summary": "Get a single skill's metadata",
                    "operationId": "showSkill",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Skill found", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SkillDetailResponse"}}}},
                        "404": {"description": "Skill not found; body still carries found=false", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SkillDetailResponse"}}}},
                        "500": {"description": "Registry lookup failed", "content": {"application/json": {"schema": {"type": "string"}}}}
                    }
                }
            },

            "/api/skills/available": {
                "get": {
                    "summary": "List available remote skills",
                    "operationId": "listAvailableSkills",
                    "responses": {
                        "200": {"description": "Remote skill list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/RemoteSkillEntry"}}}}}
                    }
                }
            },
            "/api/skills/install": {
                "post": {
                    "summary": "Install a remote skill",
                    "operationId": "installSkill",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/InstallSkillRequest"}}}},
                    "responses": {
                        "201": {"description": "Skill installed"},
                        "500": {"description": "Installation failed"}
                    }
                }
            },
            "/api/skills/installed": {
                "get": {
                    "summary": "List installed skills",
                    "operationId": "listInstalledSkills",
                    "responses": {
                        "200": {"description": "Installed skill list", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/SkillEntry"}}}}}
                    }
                }
            },
            "/api/skills/remote/{id}": {
                "delete": {
                    "summary": "Uninstall a remote skill",
                    "operationId": "uninstallSkill",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "204": {"description": "Skill uninstalled"},
                        "500": {"description": "Uninstall failed"}
                    }
                }
            },
            "/api/skills/search": {
                "get": {
                    "summary": "Search skill market across configured registries",
                    "operationId": "searchSkills",
                    "parameters": [{"name": "q", "in": "query", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Search results", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SkillSearchResponse"}}}}
                    }
                }
            },
            "/api/skills/publish": {
                "post": {
                    "summary": "Publish a locally installed skill to a remote registry",
                    "operationId": "publishSkill",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/PublishSkillRequest"}}}},
                    "responses": {
                        "200": {"description": "Skill published", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/PublishSkillResponse"}}}},
                        "404": {"description": "Skill not installed locally"},
                        "500": {"description": "Publish failed"}
                    }
                }
            },
            "/peer/v1/skills": {
                "get": {
                    "summary": "Peer protocol: list skills this instance can serve",
                    "operationId": "peerListSkills",
                    "responses": {
                        "200": {"description": "Peer skill list", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/PeerSkillListResponse"}}}}
                    }
                },
                "post": {
                    "summary": "Peer protocol: receive a published skill bundle",
                    "operationId": "peerPublishSkill",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SkillBundle"}}}},
                    "responses": {
                        "201": {"description": "Skill installed"},
                        "500": {"description": "Install failed"}
                    }
                }
            },
            "/peer/v1/skills/{id}": {
                "get": {
                    "summary": "Peer protocol: fetch a skill bundle",
                    "operationId": "peerGetSkill",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Skill bundle", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/SkillBundle"}}}},
                        "404": {"description": "Skill not found"}
                    }
                }
            },

            // ── Cognitive Map ────────────────────────────────────────────
            "/api/cognitive/map/{sop_id}": {
                "get": {
                    "summary": "Get cognitive map for an SOP",
                    "operationId": "getCognitiveMap",
                    "parameters": [{"name": "sop_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Cognitive map", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CogMapResponse"}}}}
                    }
                }
            },

            "/api/cognitive/map/{sop_id}/stream": {
                "get": {
                    "summary": "Stream cognitive map updates for an SOP (SSE)",
                    "description": "Complements /api/cognitive/map/{sop_id}: use the plain GET for a one-shot snapshot and this stream for live observation. On subscribe the server emits a `snapshot` event with the current CogMap, or `absent` when no map exists for this sop_id. Afterwards it polls the in-memory cognitive map every 500ms and emits an `update` event only when iteration or active_node changed. A `heartbeat` event is emitted every 15s to keep the connection alive. The stream ends when the client disconnects; axum also sends its own keep-alive comments.",
                    "operationId": "streamCognitiveMap",
                    "parameters": [{"name": "sop_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Server-sent event stream (event names: snapshot | absent | update | heartbeat)", "content": {"text/event-stream": {"schema": {"type": "string"}}}},
                        "429": {"description": "Too many concurrent SSE connections", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ErrorResponse"}}}}
                    }
                }
            },
            "/api/cognitive/map/{sop_id}/intervene": {
                "post": {
                    "summary": "Intervene on a running SOP's cognitive map",
                    "description": "Applies a live intervention to a running SOP. Supported actions: `abort` (drop the active execution entry so the run loop exits), `pause` / `resume` (flip execution status), `redirect` (set current_node to target_node). Every request also broadcasts an `intervention` SSE event to subscribers of this sop_id. Returns 200 when the action was applied to an active execution, 202 when only the broadcast happened (the SOP may have already finished); an unknown action is treated the same as the 202 case.",
                    "operationId": "interveneCognitiveMap",
                    "parameters": [{"name": "sop_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/InterventionRequest"}}}},
                    "responses": {
                        "200": {"description": "Intervention applied to the active execution", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/InterventionResponse"}}}},
                        "202": {"description": "Intervention broadcast but no active execution matched this sop_id", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/InterventionResponse"}}}}
                    }
                }
            },

            // ── Topology Visualization (TUI) ──────────────────────────────
            "/api/topology": {
                "get": {
                    "summary": "Get topology nodes for visualization",
                    "description": "Flat list of topology nodes synthesized from active executions and cognitive maps, for TUI / dashboard consumers. Returns `nodes` (empty list if no data) plus `updated_at` (unix seconds).",
                    "operationId": "getTopology",
                    "responses": {
                        "200": {"description": "Topology list", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/TopologyListResponse"}}}}
                    }
                }
            },

            // ── Cognitive Trace (Explainability) ──────────────────────────
            "/api/cognitive/trace": {
                "get": {
                    "summary": "Get recent cognitive decisions (explainability)",
                    "description": "Returns the most recent CognitiveStep / MicroReflection decisions from the cognitive loop, newest first.",
                    "operationId": "getCognitiveTrace",
                    "parameters": [{"name": "limit", "in": "query", "required": false, "schema": {"type": "integer", "minimum": 1, "maximum": 200, "default": 100}, "description": "Max entries to return (default 100, cap 200)"}],
                    "responses": {
                        "200": {"description": "Recent cognitive decision chain", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CognitiveTraceResponse"}}}}
                    }
                }
            },
            "/api/cognitive/trace/history": {
                "get": {
                    "summary": "Get persisted cognitive decisions across sessions",
                    "description": "Returns cognitive decisions persisted to SQL, newest first. Survives bridge restarts; use it to inspect historical decision chains.",
                    "operationId": "getCognitiveTraceHistory",
                    "parameters": [
                        {"name": "sop_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Filter by SOP id; omit for all SOPs"},
                        {"name": "limit", "in": "query", "required": false, "schema": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 100}, "description": "Max entries to return (default 100, cap 1000)"}
                    ],
                    "responses": {
                        "200": {"description": "Persisted cognitive decision chain", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CognitiveTraceResponse"}}}}
                    }
                }
            },

            "/api/cognitive/summary": {
                "get": {
                    "summary": "Get cognitive decision health summary",
                    "description": "Aggregates persisted cognitive decisions across sessions into a health summary: decision counts, mean metrics (deviation/confidence/stability/info-gain), cumulative token cost, and time range. Use it to assess cognitive loop stability and convergence quality.",
                    "operationId": "getCognitiveTraceSummary",
                    "parameters": [
                        {"name": "sop_id", "in": "query", "required": false, "schema": {"type": "string"}, "description": "Filter by SOP id; omit to aggregate all SOPs"},
                        {"name": "limit", "in": "query", "required": false, "schema": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 1000}, "description": "Max records to aggregate (default 1000, cap 1000)"}
                    ],
                    "responses": {
                        "200": {"description": "Cognitive decision health summary", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CognitiveTraceSummary"}}}}
                    }
                }
            },
            "/api/cognitive/stage-metrics": {
                "get": {
                    "summary": "Get cognitive stage cost metrics snapshot",
                    "description": "Returns in-process aggregate counters for cognitive loop stages (predict/execute/reflect/evolve): execution count, total duration seconds, and total estimated tokens. Observability-only (P1); does not change loop policy.",
                    "operationId": "getCognitiveStageMetrics",
                    "responses": {
                        "200": {"description": "Cognitive stage metrics snapshot", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CognitiveStageMetricsResponse"}}}}
                    }
                }
            },

            // ── Workspaces ───────────────────────────────────────────────
        }
    })
}
