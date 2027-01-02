//! `health` 后台任务生成器。

use super::*;

/// Spawn fetch bridge `/health/deep`.
/// 解析 `all_ok` 与 `components` 两层结构，便于 TUI `:health` 面板渲染。
pub fn spawn_fetch_health_deep(bridge_address: String) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/health/deep", bridge_address);
        let stage_url = format!("{}/api/cognitive/stage-metrics", bridge_address);
        let result = async {
            let client = reqwest::Client::new();
            let resp = crate::bridge::with_bearer_auth(client.get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            // `/health/deep` 在组件降级时返回 207 Multi-Status；视作可解析的成功。
            let status = resp.status();
            if !(status.is_success() || status.as_u16() == 207) {
                return Err(format!("bridge returned {}", status));
            }
            let raw: serde_json::Value =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            let (all_ok, components, raw) =
                parse_health_deep_response(&raw).ok_or_else(|| "missing fields".to_string())?;

            // Best-effort: stage metrics may be unavailable on older bridge.
            let stage_metrics = async {
                let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&stage_url))
                    .send()
                    .await
                    .ok()?;
                if !resp.status().is_success() {
                    return None;
                }
                let data: serde_json::Value = resp.json().await.ok()?;
                parse_cognitive_stage_metrics_response(&data)
            }
            .await
            .unwrap_or_default();

            // Best-effort: shared HTTP client stats (new endpoint; old bridge may not have it).
            let http_client_stats = async {
                let stats_url = format!("{}/api/http-client/stats", bridge_address);
                let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&stats_url))
                    .send()
                    .await
                    .ok()?;
                if !resp.status().is_success() {
                    return None;
                }
                resp.json::<HttpClientStatsRow>().await.ok()
            }
            .await;

            Ok((all_ok, components, raw, stage_metrics, http_client_stats))
        }
        .await;
        let _ = tx.send(match result {
            Ok((all_ok, components, raw, stage_metrics, http_client_stats)) => {
                BgOp::HealthDeepFetched {
                    all_ok,
                    components,
                    raw,
                    stage_metrics,
                    http_client_stats,
                }
            },
            Err(e) => BgOp::HealthDeepFailed(e),
        });
    });
    rx
}
