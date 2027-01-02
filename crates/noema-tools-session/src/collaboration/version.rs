use super::*;

// ─── Version History ───────────────────────────────────────────────────

/// A versioned snapshot of a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionVersion {
    /// Version identifier (incrementing integer or UUID).
    pub version: String,
    /// Session ID this version belongs to.
    pub session_id: String,
    /// Snapshot of messages at this version.
    pub messages: Vec<Message>,
    /// Snapshot of session metadata at this version.
    pub metadata: HashMap<String, String>,
    /// Timestamp when this version was created.
    pub created_at: String,
    /// Optional commit message describing the change.
    pub commit_message: Option<String>,
}

/// Version history for a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionHistory {
    /// Session ID.
    pub session_id: String,
    /// All versions in chronological order.
    pub versions: Vec<SessionVersion>,
}

impl VersionHistory {
    pub fn new(session_id: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            versions: Vec::new(),
        }
    }

    /// Create a new version from the current session state.
    pub fn snapshot(session: &Session, commit_message: Option<String>) -> SessionVersion {
        let seq = now_iso(); // Use timestamp as version identifier
        SessionVersion {
            version: seq.clone(),
            session_id: session.id.clone(),
            messages: session.messages.clone(),
            metadata: session.metadata.clone(),
            created_at: seq,
            commit_message,
        }
    }

    /// Load version history from disk.
    pub fn load(path: &Path, session_id: &str) -> ToolResult<Self> {
        let history_path = path
            .parent()
            .ok_or_else(|| ToolError::TodoError("invalid path".into()))?
            .join("versions")
            .join(format!("{session_id}.json"));

        if !history_path.exists() {
            return Ok(Self::new(session_id));
        }

        let content = fs::read_to_string(&history_path).map_err(ToolError::Io)?;
        serde_json::from_str(&content)
            .map_err(|e| ToolError::TodoError(format!("deserialize version history: {e}")))
    }

    /// Save version history to disk.
    pub fn save(&self, path: &Path) -> ToolResult<()> {
        save_json_file(
            path,
            Some("versions"),
            &format!("{}.json", self.session_id),
            self,
            "version history",
        )
    }

    /// Push a new version (removes any versions after current index).
    pub fn push(&mut self, version: SessionVersion) {
        self.versions.push(version);
    }

    /// Get a specific version by version string.
    pub fn get_version(&self, version: &str) -> Option<&SessionVersion> {
        self.versions.iter().find(|v| v.version == version)
    }

    /// Get the latest version.
    pub fn latest(&self) -> Option<&SessionVersion> {
        self.versions.last()
    }

    /// Count versions.
    pub fn len(&self) -> usize {
        self.versions.len()
    }

    /// Check if version history is empty.
    pub fn is_empty(&self) -> bool {
        self.versions.is_empty()
    }
}
