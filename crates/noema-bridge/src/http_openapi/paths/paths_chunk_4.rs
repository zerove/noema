//! OpenAPI paths 分块 paths_chunk_4。

pub(in crate::http_openapi) fn paths_chunk_4() -> serde_json::Value {
    serde_json::json!({
        "paths": {
            "/api/roadmap/project/{id}": {
                "get": {
                    "summary": "Get project details",
                    "operationId": "getProject",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Project details"},
                        "404": {"description": "Project not found"}
                    }
                },
                "post": {
                    "summary": "Create a new project",
                    "operationId": "createProject",
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CreateProjectRequest"}}}},
                    "responses": {
                        "201": {"description": "Project created"}
                    }
                }
            },
            "/api/roadmap/milestone": {
                "post": {
                    "summary": "Add milestone to project",
                    "operationId": "addMilestone",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/AddMilestoneRequest"}}}},
                    "responses": {
                        "201": {"description": "Milestone added"}
                    }
                }
            },
            "/api/roadmap/phase": {
                "post": {
                    "summary": "Add phase to milestone",
                    "operationId": "addPhase",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/AddPhaseRequest"}}}},
                    "responses": {
                        "201": {"description": "Phase added"}
                    }
                }
            },
            "/api/roadmap/goal/{goal_id}": {
                "patch": {
                    "summary": "Update goal status",
                    "operationId": "updateGoalStatus",
                    "parameters": [{"name": "goal_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/UpdateGoalStatusRequest"}}}},
                    "responses": {
                        "200": {"description": "Goal status updated"}
                    }
                }
            },
            "/api/roadmap/health/{project_id}": {
                "get": {
                    "summary": "Evaluate project health",
                    "operationId": "evaluateHealth",
                    "parameters": [{"name": "project_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Health evaluation"}
                    }
                }
            },
            "/api/roadmap/dashboard/{project_id}": {
                "get": {
                    "summary": "Aggregate project roadmap dashboard",
                    "description": "Single-call dashboard payload: project metadata, milestone/phase/goal structure, computed progress, and health snapshot.",
                    "operationId": "getRoadmapDashboard",
                    "parameters": [{"name": "project_id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "responses": {
                        "200": {"description": "Dashboard aggregate"},
                        "404": {"description": "Project not found"}
                    }
                }
            },

            "/api/roadmap/predict": {
                "post": {
                    "summary": "Predict project completion time with confidence intervals",
                    "description": "Derives per-milestone velocity (goals/sec) from stored execution outcomes, then projects remaining time with a 95% confidence interval at both milestone and project level. has_sufficient_data reports whether the history was rich enough to make the projection meaningful.",
                    "operationId": "predictCompletion",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/PredictCompletionRequest"}}}},
                    "responses": {
                        "200": {"description": "Completion time prediction", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CompletionTimePrediction"}}}},
                        "500": {"description": "Prediction failed; body is the error message as a JSON string", "content": {"application/json": {"schema": {"type": "string"}}}}
                    }
                }
            },
            "/api/roadmap/project-costs": {
                "post": {
                    "summary": "Project remaining cost and duration",
                    "description": "Extrapolates remaining cost and wall-clock duration from the project's recorded execution outcomes. total_goals / completed_goals come from the caller because progress bookkeeping lives on the roadmap side.",
                    "operationId": "projectRoadmapCosts",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/ProjectCostsRequest"}}}},
                    "responses": {
                        "200": {"description": "Cost projection", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/CostProjection"}}}},
                        "500": {"description": "Projection failed; body is the error message as a JSON string", "content": {"application/json": {"schema": {"type": "string"}}}}
                    }
                }
            },
            "/api/roadmap/bottlenecks": {
                "post": {
                    "summary": "Find execution pipeline bottlenecks",
                    "description": "Aggregates stored execution outcomes into per-goal bottleneck records ranked by severity (low / medium / high), failure count, average duration and downstream blocking count.",
                    "operationId": "findRoadmapBottlenecks",
                    "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/FindBottlenecksRequest"}}}},
                    "responses": {
                        "200": {"description": "Detected bottlenecks", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/FindBottlenecksResponse"}}}},
                        "500": {"description": "Analysis failed; body is the error message as a JSON string", "content": {"application/json": {"schema": {"type": "string"}}}}
                    }
                }
            },

            // ── Observability ───────────────────────────────────────────
        }
    })
}
