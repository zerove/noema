use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
/// Cog Node.
pub struct CogNode {
    pub id: String,
    pub label: String,
    pub status: String, // "pending", "running", "ok", "error"
    pub deviation: f64,
    pub position: (f32, f32), // For frontend rendering
}

#[derive(Serialize, Deserialize, Clone, Debug)]
/// Cog Edge.
pub struct CogEdge {
    pub source: String,
    pub target: String,
    pub label: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
/// Cog Map.
pub struct CogMap {
    pub sop_id: String,
    pub goal_text: String,
    pub nodes: Vec<CogNode>,
    pub edges: Vec<CogEdge>,
    pub active_node: Option<String>,
    pub iteration: usize,
}
