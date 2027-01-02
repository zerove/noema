//! `workspaces` 后台任务生成器。

use super::*;
use crate::tui::app::WorkspaceEntry;

/// Spawn list workspaces.
pub fn spawn_list_workspaces(bridge_address: String) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/workspaces", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let workspaces: Vec<WorkspaceEntry> =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            Ok(workspaces)
        }
        .await;
        let _ = tx.send(match result {
            Ok(workspaces) => BgOp::WorkspacesListed { workspaces },
            Err(e) => BgOp::WorkspaceOpResult {
                success: false,
                message: e,
            },
        });
    });
    rx
}

/// Spawn switch workspace.
pub fn spawn_switch_workspace(
    bridge_address: String,
    workspace_id: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/workspaces/switch", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().post(&url))
                .json(&serde_json::json!({ "id": workspace_id }))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            Ok(())
        }
        .await;
        let _ = tx.send(match result {
            Ok(_) => BgOp::WorkspaceSwitched { id: workspace_id },
            Err(e) => BgOp::WorkspaceOpResult {
                success: false,
                message: e,
            },
        });
    });
    rx
}

/// Spawn delete workspace.
pub fn spawn_delete_workspace(
    bridge_address: String,
    workspace_id: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/workspaces/{}", bridge_address, workspace_id);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().delete(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            Ok(())
        }
        .await;
        let _ = tx.send(match result {
            Ok(_) => BgOp::WorkspaceDeleted { id: workspace_id },
            Err(e) => BgOp::WorkspaceOpResult {
                success: false,
                message: e,
            },
        });
    });
    rx
}
