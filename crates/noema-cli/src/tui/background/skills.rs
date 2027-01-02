//! `skills` 后台任务生成器。

use super::*;
use crate::tui::app::RemoteSkillEntry;

pub fn spawn_fetch_available_skills(
    bridge_address: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    spawn_fetch_skills(bridge_address, "available", |skills| {
        BgOp::SkillsAvailable { skills }
    })
}

/// Spawn fetch installed skills.
pub fn spawn_fetch_installed_skills(
    bridge_address: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    spawn_fetch_skills(bridge_address, "installed", |skills| {
        BgOp::SkillsInstalled { skills }
    })
}

fn spawn_fetch_skills(
    bridge_address: String,
    segment: &'static str,
    on_success: impl FnOnce(Vec<RemoteSkillEntry>) -> BgOp + Send + 'static,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/skills/{segment}", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let skills: Vec<RemoteSkillEntry> =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            Ok(skills)
        }
        .await;
        let _ = tx.send(match result {
            Ok(skills) => on_success(skills),
            Err(e) => BgOp::BridgeCmd {
                entries: vec![crate::tui::LogEntry::Error(e)],
            },
        });
    });
    rx
}

/// Spawn install skill.
pub fn spawn_install_skill(
    bridge_address: String,
    skill_id: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/skills/install", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().post(&url))
                .json(&serde_json::json!({ "skill_id": skill_id }))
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
            Ok(_) => BgOp::SkillOpResult {
                success: true,
                message: "Skill installed successfully".into(),
            },
            Err(e) => BgOp::SkillOpResult {
                success: false,
                message: e,
            },
        });
    });
    rx
}

/// Spawn uninstall skill.
pub fn spawn_uninstall_skill(
    bridge_address: String,
    skill_id: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/skills/remote/{}", bridge_address, skill_id);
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
            Ok(_) => BgOp::SkillOpResult {
                success: true,
                message: "Skill uninstalled successfully".into(),
            },
            Err(e) => BgOp::SkillOpResult {
                success: false,
                message: e,
            },
        });
    });
    rx
}
