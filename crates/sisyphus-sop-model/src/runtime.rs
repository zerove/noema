use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use imbl::HashMap as ImMap;

use crate::execution::{CognitiveMetrics, NodeOutput};
use crate::graph::SOPGraphConfig;

/// Descriptor for a runtime-loadable WASM plugin tool.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PluginDescriptor {
    pub name: String,
    pub version: String,
    pub wasm_path: PathBuf,
    pub tool_id: String,
    pub fuel_limit: u64,
    /// SHA-256 hash of the .wasm binary, used for cache invalidation.
    #[serde(default)]
    pub checksum: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
/// Cognitive Event.
pub enum CognitiveEvent {
    Predict {
        prediction: serde_json::Value,
    },
    Execute {
        node: String,
        result: NodeOutput,
    },
    Reflect {
        report: serde_json::Value,
    },
    Evolve {
        revised_plan: SOPGraphConfig,
    },
    Verify {
        score: f64,
        decision: bool,
        reason: String,
    },
    StrategicShift {
        analysis: serde_json::Value,
    },
    ToolGapDetected {
        gap: serde_json::Value,
    },
    HotStart {
        asset_id: String,
        confidence: f64,
    },
    Complete {
        final_result: NodeOutput,
        converged: bool,
    },
    // Self-Programming Lifecycle
    SimulationStarted {
        sop_id: String,
        iteration: usize,
    },
    SimulationFlawDetected {
        node_id: String,
        flaw: String,
        severity: String,
    },
    SimulationPassed {
        confidence: f64,
    },
    ToolGenerationStarted {
        tool_id: String,
        capability: String,
    },
    ToolVerified {
        tool_id: String,
        score: f64,
    },
    ToolDeployed {
        tool_id: String,
        asset_id: String,
    },
    ToolRegistered {
        tool_id: String,
        skill_id: String,
        score: f64,
    },
    QualityEvaluation {
        tool_id: String,
        unit_tests_passed: bool,
        integration_tests_passed: bool,
        regression_score: f64,
        quality_score: f64,
    },
    /// Intermediate cognitive step (planning, deep reflection, etc.)
    CognitiveStep {
        step: String,
        message: String,
        metrics: Option<CognitiveMetrics>,
    },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
/// Sisyphus Notepad.
pub struct SisyphusNotepad {
    /// Structural sections of the working memory.
    /// Key: Section ID (e.g., "plan.architecture"), Value: Content.
    /// Using imbl::HashMap for O(1) structural sharing snapshots.
    pub sections: ImMap<String, String>,
    /// Track changes for regression and auditing.
    pub history: Vec<NotepadSnapshot>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct NotepadSnapshot {
    pub timestamp: u64,
    pub snapshot: ImMap<String, String>,
    pub trigger_node: String,
}

impl SisyphusNotepad {
    /// Write a new section to the notepad, overwriting any existing section
    /// with the same id.
    pub fn write_section(&mut self, id: String, content: String) {
        self.sections.insert(id, content);
    }

    /// Appends an insight to a specific section with a timestamp.
    pub fn append_insight(&mut self, section_id: String, insight: String) {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let entry = format!("[{}] {}\n", timestamp, insight);

        let current_content = self.sections.get(&section_id).cloned().unwrap_or_default();
        let new_content = format!("{}{}", current_content, entry);
        self.sections.insert(section_id, new_content);
    }

    /// Read a section by id. Returns `None` if the section does not exist.
    pub fn read_section(&self, id: &str) -> Option<&String> {
        self.sections.get(id)
    }

    /// Capture a snapshot of the current notepad state under `node_name`
    /// for later replay or analysis.
    pub fn take_snapshot(&mut self, node_name: String) {
        self.history.push(NotepadSnapshot {
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            snapshot: self.sections.clone(), // O(1) structural clone
            trigger_node: node_name,
        });
    }

    /// Drop the oldest sections until at most `max_insights` remain.
    ///
    /// Used to bound memory in long-running executions.
    pub fn prune(&mut self, max_insights: usize) {
        let mut to_update = Vec::new();
        for (id, content) in self.sections.iter() {
            let lines: Vec<&str> = content.lines().collect();
            if lines.len() > max_insights {
                let pruned_content = lines[lines.len() - max_insights..].join("\n");
                to_update.push((id.clone(), pruned_content));
            }
        }
        for (id, content) in to_update {
            self.sections.insert(id, content);
        }
    }
}
