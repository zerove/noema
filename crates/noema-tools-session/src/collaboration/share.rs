use super::*;

// ─── Shared Sessions ──────────────────────────────────────────────────

/// Access level for a shared session.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AccessLevel {
    /// Read-only access.
    Read,
    /// Read + comment (add messages) access.
    Comment,
    /// Full write access.
    Write,
    /// Owner — full access including sharing.
    Owner,
}

/// A shared session invitation or link.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedSession {
    /// The original session ID.
    pub session_id: String,
    /// Unique share token or link ID.
    pub share_id: String,
    /// Access level granted.
    pub access_level: AccessLevel,
    /// Optional list of allowed user IDs (empty = anyone with link).
    pub allowed_users: Vec<String>,
    /// Timestamp when the share was created.
    pub created_at: String,
    /// Optional expiry timestamp.
    pub expires_at: Option<String>,
}

/// Registry of shared sessions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedSessionRegistry {
    /// Map of share_id -> SharedSession.
    pub shares: HashMap<String, SharedSession>,
    /// Map of session_id -> Vec<share_id> for reverse lookup.
    pub session_shares: HashMap<String, Vec<String>>,
}

impl SharedSessionRegistry {
    pub fn new() -> Self {
        Self {
            shares: HashMap::new(),
            session_shares: HashMap::new(),
        }
    }
}

impl Default for SharedSessionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedSessionRegistry {
    /// Load the registry from disk.
    pub fn load(path: &Path) -> ToolResult<Self> {
        let registry_path = path
            .parent()
            .ok_or_else(|| ToolError::TodoError("invalid path".into()))?
            .join("shared_sessions.json");

        if !registry_path.exists() {
            return Ok(Self::new());
        }

        let content = fs::read_to_string(&registry_path).map_err(ToolError::Io)?;
        serde_json::from_str(&content)
            .map_err(|e| ToolError::TodoError(format!("deserialize shared registry: {e}")))
    }

    /// Save the registry to disk.
    pub fn save(&self, path: &Path) -> ToolResult<()> {
        save_json_file(path, None, "shared_sessions.json", self, "shared registry")
    }

    /// Share a session and return a share token.
    pub fn share(
        &mut self,
        session_id: &str,
        access_level: AccessLevel,
        allowed_users: Vec<String>,
        expires_at: Option<String>,
    ) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        session_id.hash(&mut hasher);
        now_iso().hash(&mut hasher);
        let share_id = format!("share_{:x}", hasher.finish());

        let share = SharedSession {
            session_id: session_id.to_string(),
            share_id: share_id.clone(),
            access_level,
            allowed_users,
            created_at: now_iso(),
            expires_at,
        };

        self.shares.insert(share_id.clone(), share);

        self.session_shares.entry(session_id.to_string()).or_default().push(share_id.clone());

        share_id
    }

    /// Look up a shared session by share token.
    pub fn lookup(&self, share_id: &str) -> Option<&SharedSession> {
        self.shares.get(share_id)
    }

    /// Revoke a share.
    pub fn revoke(&mut self, share_id: &str) -> Option<SharedSession> {
        let share = self.shares.remove(share_id)?;
        if let Some(share_ids) = self.session_shares.get_mut(&share.session_id) {
            share_ids.retain(|id| id != share_id);
            if share_ids.is_empty() {
                self.session_shares.remove(&share.session_id);
            }
        }
        Some(share)
    }

    /// List all shares for a session.
    pub fn list_for_session(&self, session_id: &str) -> Vec<&SharedSession> {
        self.session_shares
            .get(session_id)
            .map(|ids| ids.iter().filter_map(|id| self.shares.get(id)).collect())
            .unwrap_or_default()
    }

    /// Check if a share token is valid for a given user.
    pub fn check_access(&self, share_id: &str, user_id: &str) -> Option<AccessLevel> {
        let share = self.shares.get(share_id)?;

        // Check expiry
        if let Some(expires_at) = &share.expires_at {
            if expires_at.as_str() < now_iso().as_str() {
                return None; // Expired
            }
        }

        // Check allowed users
        if !share.allowed_users.is_empty() && !share.allowed_users.contains(&user_id.to_string()) {
            return None; // Not authorized
        }

        Some(share.access_level.clone())
    }
}
