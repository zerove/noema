use super::BgOp;

/// `GET /api/topology` 的最小反序列化视图。
///
/// `sisyphus-cli` 不依赖 `sisyphus-bridge`（仅依赖 `sisyphus-bridge-api`），
/// 因此这里用本地 DTO 与 bridge 的 `TopologyListResponse` JSON 结构对齐，
/// 而不是引用 `sisyphus_bridge::http::types::TopologyListResponse`。
#[derive(serde::Deserialize)]
struct TopologyListDto {
    #[serde(default)]
    nodes: Vec<TopologyNodeDto>,
}

#[derive(serde::Deserialize)]
struct TopologyNodeDto {
    id: String,
    name: String,
    status: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    children: Vec<String>,
}

/// Fetch system topology from the bridge REST `GET /api/topology`.
///
/// `rest_base` 为 bridge 的 REST 基址（`App::rest_base`, 来自 `http_address`,
/// **不是** gRPC `bridge_address`）。非 2xx / 网络 / JSON 错误一律以
/// `BgOp::TopologyFailed` 回传，不静默失败。
pub fn spawn_fetch_topology(rest_base: String) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/topology", rest_base.trim_end_matches('/'));
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let data: TopologyListDto =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;

            // Map bridge nodes to TUI nodes; default collapsed.
            let nodes = data
                .nodes
                .into_iter()
                .map(|n| crate::tui::topology::TopologyNode {
                    id: n.id,
                    name: n.name,
                    status: match n.status.as_str() {
                        "running" | "evolving" => crate::tui::topology::NodeStatus::Running,
                        "completed" => crate::tui::topology::NodeStatus::Completed,
                        "failed" => crate::tui::topology::NodeStatus::Failed,
                        _ => crate::tui::topology::NodeStatus::Pending,
                    },
                    role: n.role,
                    children: n.children,
                    is_expanded: false,
                    confidence: 0.95,
                    token_usage: 1250,
                    duration_ms: 320,
                })
                .collect();
            Ok(nodes)
        }
        .await;
        let _ = tx.send(match result {
            Ok(nodes) => BgOp::TopologyFetched { nodes },
            Err(e) => BgOp::TopologyFailed(e),
        });
    });
    rx
}
