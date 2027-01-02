use super::*;

// ─── Session Branching ────────────────────────────────────────────────

/// Represents a branch in session history (like git branches).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionBranch {
    /// Branch name.
    pub name: String,
    /// Parent session ID.
    pub session_id: String,
    /// Version pointer to the branch tip.
    pub tip_version: String,
    /// When the branch was created.
    pub created_at: String,
    /// Optional description.
    pub description: Option<String>,
}

/// Branch registry for a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionBranches {
    /// Session ID.
    pub session_id: String,
    /// Active branch name.
    pub active_branch: String,
    /// All branches.
    pub branches: HashMap<String, SessionBranch>,
}

impl SessionBranches {
    pub fn new(session_id: &str) -> Self {
        let main = SessionBranch {
            name: "main".to_string(),
            session_id: session_id.to_string(),
            tip_version: "0".to_string(),
            created_at: now_iso(),
            description: Some("Main branch".to_string()),
        };
        let mut branches = HashMap::new();
        branches.insert("main".to_string(), main);

        Self {
            session_id: session_id.to_string(),
            active_branch: "main".to_string(),
            branches,
        }
    }

    /// Load branches from disk.
    pub fn load(path: &Path, session_id: &str) -> ToolResult<Self> {
        let branches_path = path
            .parent()
            .ok_or_else(|| ToolError::TodoError("invalid path".into()))?
            .join("branches")
            .join(format!("{session_id}.json"));

        if !branches_path.exists() {
            return Ok(Self::new(session_id));
        }

        let content = fs::read_to_string(&branches_path).map_err(ToolError::Io)?;
        serde_json::from_str(&content)
            .map_err(|e| ToolError::TodoError(format!("deserialize branches: {e}")))
    }

    /// Save branches to disk.
    pub fn save(&self, path: &Path) -> ToolResult<()> {
        save_json_file(
            path,
            Some("branches"),
            &format!("{}.json", self.session_id),
            self,
            "branches",
        )
    }

    /// Create a new branch from the current branch's tip.
    pub fn create_branch(
        &mut self,
        name: &str,
        description: Option<String>,
        tip_version: &str,
    ) -> ToolResult<()> {
        if self.branches.contains_key(name) {
            return Err(ToolError::TodoError(format!(
                "branch '{name}' already exists"
            )));
        }

        let branch = SessionBranch {
            name: name.to_string(),
            session_id: self.session_id.clone(),
            tip_version: tip_version.to_string(),
            created_at: now_iso(),
            description,
        };

        self.branches.insert(name.to_string(), branch);
        Ok(())
    }

    /// Switch to a different branch.
    pub fn switch(&mut self, name: &str) -> ToolResult<()> {
        if !self.branches.contains_key(name) {
            return Err(ToolError::TodoError(format!("branch '{name}' not found")));
        }
        self.active_branch = name.to_string();
        Ok(())
    }

    /// Get the active branch.
    pub fn active(&self) -> &SessionBranch {
        &self.branches[&self.active_branch]
    }
}

/// Merge two branches of a session.
/// Strategy: simple append — merge combines messages from both branches.
/// In a real implementation, this would do three-way merge with conflict resolution.
pub fn merge_branches(
    base: &[Message],
    branch_a: &[Message],
    branch_b: &[Message],
) -> Vec<Message> {
    let base_len = base.len();

    // If both branches only appended, combine both sets of new messages
    if branch_a.len() >= base_len && branch_b.len() >= base_len {
        let mut merged = base.to_vec();

        // Messages unique to branch A (after base)
        let a_only = &branch_a[base_len..];
        // Messages unique to branch B (after base)
        let b_only = &branch_b[base_len..];

        // Interleave messages from both branches
        let max_extra = a_only.len().max(b_only.len());
        for i in 0..max_extra {
            if i < a_only.len() {
                merged.push(a_only[i].clone());
            }
            if i < b_only.len() {
                merged.push(b_only[i].clone());
            }
        }

        return merged;
    }

    // If one branch deleted/modified messages, prefer branch A (ours) by default
    // and append any extra messages from branch B
    let mut merged = branch_a.to_vec();
    if branch_b.len() > branch_a.len() {
        for msg in &branch_b[branch_a.len()..] {
            merged.push(msg.clone());
        }
    }

    merged
}
