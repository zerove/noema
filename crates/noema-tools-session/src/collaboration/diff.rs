use super::*;

// ─── Diff / Merge ─────────────────────────────────────────────────────

/// A single diff operation between two message lists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum DiffOp {
    /// Insert at index.
    Insert { index: usize, message: Message },
    /// Delete at index.
    Delete { index: usize, message: Message },
    /// Modify message at index.
    Modify {
        index: usize,
        old_message: Message,
        new_message: Message,
    },
}

/// A structured diff between two session versions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDiff {
    /// Session ID.
    pub session_id: String,
    /// List of operations to transform the first version into the second.
    pub operations: Vec<DiffOp>,
    /// Metadata changes (key-value pairs added, modified, or removed).
    pub metadata_changes: HashMap<String, Option<String>>,
}

impl SessionDiff {
    /// Compute a diff between two message slices.
    /// A simple heuristic: match messages by content beyond a similarity threshold.
    pub fn compute(
        session_id: &str,
        old_messages: &[Message],
        new_messages: &[Message],
        old_metadata: &HashMap<String, String>,
        new_metadata: &HashMap<String, String>,
    ) -> Self {
        let mut operations = Vec::new();

        // Simple diff: compare message by message up to the common prefix length
        let common_len = old_messages.len().min(new_messages.len());

        // Check for modifications in common prefix
        for i in 0..common_len {
            if old_messages[i].content != new_messages[i].content
                || old_messages[i].role != new_messages[i].role
            {
                operations.push(DiffOp::Modify {
                    index: i,
                    old_message: old_messages[i].clone(),
                    new_message: new_messages[i].clone(),
                });
            }
        }

        // Extra messages in old = deletions
        for (i, msg) in old_messages.iter().enumerate().skip(common_len) {
            operations.push(DiffOp::Delete {
                index: i,
                message: msg.clone(),
            });
        }

        // Extra messages in new = insertions
        for (i, msg) in new_messages.iter().enumerate().skip(common_len) {
            operations.push(DiffOp::Insert {
                index: i,
                message: msg.clone(),
            });
        }

        // Compute metadata changes
        let mut metadata_changes: HashMap<String, Option<String>> = HashMap::new();

        // Keys removed or changed
        for (key, old_val) in old_metadata {
            match new_metadata.get(key) {
                Some(new_val) if new_val != old_val => {
                    metadata_changes.insert(key.clone(), Some(new_val.clone()));
                },
                Some(_) => { /* unchanged */ },
                None => {
                    metadata_changes.insert(key.clone(), None);
                },
            }
        }

        // Keys added
        for (key, new_val) in new_metadata {
            if !old_metadata.contains_key(key) {
                metadata_changes.insert(key.clone(), Some(new_val.clone()));
            }
        }

        Self {
            session_id: session_id.to_string(),
            operations,
            metadata_changes,
        }
    }

    /// Apply this diff to a session, producing a new session.
    pub fn apply(&self, session: &Session) -> ToolResult<Session> {
        let mut messages = session.messages.clone();

        // Process operations in order: deletions first (reverse to maintain indices),
        // then modifications, then insertions.
        let mut deletes: Vec<&DiffOp> = Vec::new();
        let mut modifies: Vec<&DiffOp> = Vec::new();
        let mut inserts: Vec<&DiffOp> = Vec::new();

        for op in &self.operations {
            match op {
                DiffOp::Delete { .. } => deletes.push(op),
                DiffOp::Modify { .. } => modifies.push(op),
                DiffOp::Insert { .. } => inserts.push(op),
            }
        }

        // Apply deletions in reverse order
        for op in deletes.iter().rev() {
            if let DiffOp::Delete { index, .. } = op {
                if *index < messages.len() {
                    messages.remove(*index);
                } else {
                    return Err(ToolError::TodoError(format!(
                        "diff apply: delete index {index} out of bounds (len {})",
                        messages.len()
                    )));
                }
            }
        }

        // Apply modifications
        for op in &modifies {
            if let DiffOp::Modify {
                index, new_message, ..
            } = op
            {
                if *index < messages.len() {
                    messages[*index] = new_message.clone();
                } else {
                    return Err(ToolError::TodoError(format!(
                        "diff apply: modify index {index} out of bounds (len {})",
                        messages.len()
                    )));
                }
            }
        }

        // Apply insertions (forward order)
        for op in &inserts {
            if let DiffOp::Insert { index, message } = op {
                let insert_at = (*index).min(messages.len());
                messages.insert(insert_at, message.clone());
            }
        }

        // Apply metadata changes
        let mut metadata = session.metadata.clone();
        for (key, value) in &self.metadata_changes {
            match value {
                Some(v) => {
                    metadata.insert(key.clone(), v.clone());
                },
                None => {
                    metadata.remove(key);
                },
            }
        }

        let message_count = messages.len() as u64;

        Ok(Session {
            messages,
            metadata,
            message_count,
            ..session.clone()
        })
    }

    /// Check if the diff is empty (no changes).
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty() && self.metadata_changes.is_empty()
    }
}
