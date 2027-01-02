use super::*;

// ─── Session Collaboration Events ─────────────────────────────────────

/// An event in the session collaboration log.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollaborationEvent {
    /// Event ID.
    pub id: String,
    /// Session ID.
    pub session_id: String,
    /// User or agent who performed the action.
    pub actor: String,
    /// Type of event.
    pub event_type: CollaborationEventType,
    /// Timestamp.
    pub timestamp: String,
}

/// Types of collaboration events.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CollaborationEventType {
    /// Session was forked.
    Forked { new_session_id: String },
    /// Session was branched.
    Branched { branch_name: String },
    /// Branch was merged.
    Merged {
        from_branch: String,
        into_branch: String,
    },
    /// Session was shared.
    Shared {
        share_id: String,
        access_level: AccessLevel,
    },
    /// Share was revoked.
    Revoked { share_id: String },
    /// New version was created.
    VersionCreated {
        version: String,
        commit_message: Option<String>,
    },
    /// Version was restored.
    VersionRestored { version: String },
    /// Message was added.
    MessageAdded { index: usize },
    /// Session was imported.
    Imported { source: String },
}

impl CollaborationEvent {
    pub fn new(session_id: &str, actor: &str, event_type: CollaborationEventType) -> Self {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        session_id.hash(&mut hasher);
        now_iso().hash(&mut hasher);
        let id = format!("evt_{:x}", hasher.finish());

        Self {
            id,
            session_id: session_id.to_string(),
            actor: actor.to_string(),
            event_type,
            timestamp: now_iso(),
        }
    }
}

/// Collaboration event log for a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollaborationLog {
    /// Session ID.
    pub session_id: String,
    /// Events in chronological order.
    pub events: Vec<CollaborationEvent>,
}

impl CollaborationLog {
    pub fn new(session_id: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            events: Vec::new(),
        }
    }

    /// Load from disk.
    pub fn load(path: &Path, session_id: &str) -> ToolResult<Self> {
        let log_path = path
            .parent()
            .ok_or_else(|| ToolError::TodoError("invalid path".into()))?
            .join("collab")
            .join(format!("{session_id}.json"));

        if !log_path.exists() {
            return Ok(Self::new(session_id));
        }

        let content = fs::read_to_string(&log_path).map_err(ToolError::Io)?;
        serde_json::from_str(&content)
            .map_err(|e| ToolError::TodoError(format!("deserialize collab log: {e}")))
    }

    /// Save to disk.
    pub fn save(&self, path: &Path) -> ToolResult<()> {
        save_json_file(
            path,
            Some("collab"),
            &format!("{}.json", self.session_id),
            self,
            "collab log",
        )
    }

    /// Push an event.
    pub fn push(&mut self, event: CollaborationEvent) {
        self.events.push(event);
    }

    /// Get recent events.
    pub fn recent(&self, n: usize) -> &[CollaborationEvent] {
        let start = self.events.len().saturating_sub(n);
        &self.events[start..]
    }
}
