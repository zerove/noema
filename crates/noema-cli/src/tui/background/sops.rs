//! `sops` 后台任务生成器。

use std::path::PathBuf;

use super::*;
use crate::bridge::BridgeClient;

/// Spawn list sops.
pub fn spawn_list_sops(
    client: Option<crate::bridge::BridgeClient>,
    bridge_address: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let result = async {
            let mut client = match client {
                Some(c) => c,
                None => BridgeClient::connect(&bridge_address)
                    .await
                    .map_err(|e| format!("connect: {e}"))?,
            };
            let sops = client.list_sops().await.map_err(|e| format!("list: {e}"))?;
            let count = sops.len();
            Ok((count, sops))
        }
        .await;
        let _ = tx.send(match result {
            Ok((count, sops)) => BgOp::SopsListed { count, sops },
            Err(e) => BgOp::SopsFailed(e),
        });
    });
    rx
}

/// 启动在桥接上执行 SOP 的后台任务。
pub fn spawn_execute_sop(
    client: Option<crate::bridge::BridgeClient>,
    bridge_address: String,
    sop_id: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let result = async {
            let mut client = match client {
                Some(c) => c,
                None => BridgeClient::connect(&bridge_address)
                    .await
                    .map_err(|e| format!("connect: {e}"))?,
            };
            client.execute_sop(&sop_id).await.map_err(|e| format!("execute: {e}"))
        }
        .await;
        let _ = tx.send(match result {
            Ok(result) => BgOp::SopExecuted { sop_id, result },
            Err(e) => BgOp::SopExecuteFailed { sop_id, error: e },
        });
    });
    rx
}

/// 启动获取路线图数据（预测 + 瓶颈）的后台任务。
pub fn spawn_fetch_roadmap(
    client: Option<crate::bridge::BridgeClient>,
    bridge_address: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let result = async {
            let mut client = match client {
                Some(c) => c,
                None => BridgeClient::connect(&bridge_address)
                    .await
                    .map_err(|e| format!("connect: {e}"))?,
            };
            let projection = client
                .execute_tool("strategic:project_costs", "")
                .await
                .map_err(|e| format!("projection: {e}"))?;
            let bottlenecks = client
                .execute_tool("strategic:bottlenecks", "")
                .await
                .map_err(|e| format!("bottleneck: {e}"))?;
            Ok((projection.result_json, bottlenecks.result_json))
        }
        .await;
        let _ = tx.send(match result {
            Ok((projection, bottlenecks)) => BgOp::RoadmapFetched {
                projection,
                bottlenecks,
            },
            Err(e) => BgOp::RoadmapFailed(e),
        });
    });
    rx
}

/// Spawn session add message.
pub fn spawn_session_add_message(
    data_dir: PathBuf,
    session_id: String,
    role: String,
    content: String,
    bridge_address: Option<String>,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let session_db = data_dir.join("sessions.json");
        if let Err(e) = crate::tools::session_add_message(&session_db, &session_id, &role, &content)
        {
            let _ = tx.send(BgOp::BridgeCmd {
                entries: vec![crate::tui::LogEntry::Error(format!(
                    "Failed to add message: {e}"
                ))],
            });
            return;
        }

        // 若桥接可用，发送消息以触发 AI 响应。
        // 桥接错误仅记录日志，不会阻止 SessionUpdated — 会话
        // 必须始终重新加载，使 UI 不会卡在"思考"状态。
        let mut bridge_errors: Vec<crate::tui::LogEntry> = Vec::new();
        if let Some(ref addr) = bridge_address {
            let bridge_op = async {
                let mut client = BridgeClient::connect(addr).await.map_err(|e| format!("{e}"))?;
                client
                    .add_message(&session_id, &role, &content, &session_db.to_string_lossy())
                    .await
                    .map_err(|e| format!("{e}"))
            };
            match tokio::time::timeout(std::time::Duration::from_secs(120), bridge_op).await {
                Ok(Ok(resp)) => {
                    if !resp.success {
                        let err_msg = if resp.error.is_empty() {
                            "LLM returned empty response".into()
                        } else {
                            resp.error
                        };
                        bridge_errors.push(crate::tui::LogEntry::Error(format!(
                            "Bridge LLM error: {err_msg}",
                        )));
                    }
                },
                Ok(Err(e)) => {
                    bridge_errors.push(crate::tui::LogEntry::Error(format!(
                        "Bridge add_message failed: {e}",
                    )));
                },
                Err(_) => {
                    bridge_errors.push(crate::tui::LogEntry::Warn(
                        "LLM response timed out (120s), check bridge logs".into(),
                    ));
                },
            }
        }

        // 始终从磁盘重新加载会话详情，使"思考"指示停止
        // 且用户消息反映在持久化状态中。
        let _ = tx.send(BgOp::SessionUpdated {
            session_id,
            errors: bridge_errors,
        });
    });
    rx
}
