//! OpenAPI schemas 分块 schemas_chunk_5（skills install / workspace entry）。

pub(in crate::http_openapi) fn schemas_chunk_5() -> serde_json::Value {
    serde_json::json!({
        "schemas": {
            "InstallSkillRequest": {
                    "type": "object",
                    "required": ["skill_id"],
                    "properties": {"skill_id": {"type": "string"}}
                },

                "WorkspaceEntry": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string"},
                        "name": {"type": "string"},
                        "project_id": {"type": "string"},
                        "root_dir": {"type": "string"}
                    }
                },
                // ── Workspaces ───────────────────────────────────────────────
        }
    })
}
