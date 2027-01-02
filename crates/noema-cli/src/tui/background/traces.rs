//! `traces` 后台任务生成器。

use super::*;

/// Spawn fetch sop trace.
pub fn spawn_fetch_sop_trace(
    bridge_address: String,
    sop_id: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/execute/goal/{}/trace", bridge_address, sop_id);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let data: serde_json::Value =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            let events: Vec<SopTraceEvent> = serde_json::from_value(data["events"].clone())
                .map_err(|e| format!("Trace event parse failed: {e}"))?;
            Ok(events)
        }
        .await;
        let _ = tx.send(match result {
            Ok(trace) => BgOp::SopTraceFetched { sop_id, trace },
            Err(e) => BgOp::SopTraceFailed(e),
        });
    });
    rx
}

/// Spawn fetch cognitive trace.
pub fn spawn_fetch_cognitive_trace(bridge_address: String) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/cognitive/trace?limit=100", bridge_address);
        let stage_url = format!("{}/api/cognitive/stage-metrics", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let data: serde_json::Value =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            let rows: Vec<CognitiveTraceRow> = serde_json::from_value(data["entries"].clone())
                .map_err(|e| format!("Cognitive trace parse failed: {e}"))?;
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
            Ok((rows, stage_metrics))
        }
        .await;
        let _ = tx.send(match result {
            Ok((rows, stage_metrics)) => BgOp::CognitiveTraceFetched {
                rows,
                stage_metrics,
            },
            Err(e) => BgOp::CognitiveTraceFailed(e),
        });
    });
    rx
}

/// Spawn fetch cognitive trace history.
pub fn spawn_fetch_cognitive_trace_history(
    bridge_address: String,
    sop_id: Option<String>,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let mut url = format!("{}/api/cognitive/trace/history?limit=100", bridge_address);
        if let Some(sop) = sop_id {
            // sop_id 仅含 ASCII 标识符（如 "sop-main"），直接拼接即可。
            url.push_str(&format!("&sop_id={sop}"));
        }
        let stage_url = format!("{}/api/cognitive/stage-metrics", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let data: serde_json::Value =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            let rows: Vec<CognitiveTraceRow> = serde_json::from_value(data["entries"].clone())
                .map_err(|e| format!("Cognitive trace parse failed: {e}"))?;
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
            Ok((rows, stage_metrics))
        }
        .await;
        let _ = tx.send(match result {
            Ok((rows, stage_metrics)) => BgOp::CognitiveTraceHistoryFetched {
                rows,
                stage_metrics,
            },
            Err(e) => BgOp::CognitiveTraceFailed(e),
        });
    });
    rx
}

/// Spawn fetch cognitive summary.
pub fn spawn_fetch_cognitive_summary(
    bridge_address: String,
    sop_id: Option<String>,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let mut url = format!("{}/api/cognitive/summary?limit=1000", bridge_address);
        if let Some(sop) = sop_id {
            // sop_id 仅含 ASCII 标识符（如 "sop-main"），直接拼接即可。
            url.push_str(&format!("&sop_id={sop}"));
        }
        let stage_url = format!("{}/api/cognitive/stage-metrics", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let summary: CognitiveSummaryRow =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;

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
            Ok((summary, stage_metrics))
        }
        .await;
        let _ = tx.send(match result {
            Ok((summary, stage_metrics)) => BgOp::CognitiveSummaryFetched {
                summary,
                stage_metrics,
            },
            Err(e) => BgOp::CognitiveSummaryFailed(e),
        });
    });
    rx
}

/// 拉取仪表盘异常明细（REST `/api/anomaly`）。
///
/// 不带 `sop_id` 时返回全部作用域内的异常；服务端对空日志返回空数组。
pub fn spawn_fetch_anomaly_report(bridge_address: String) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let url = format!("{}/api/anomaly", bridge_address);
        let result = async {
            let resp = crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url))
                .send()
                .await
                .map_err(|e| format!("HTTP request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Bridge returned error status: {}", resp.status()));
            }
            let rows: Vec<AnomalyRow> =
                resp.json().await.map_err(|e| format!("JSON parse failed: {e}"))?;
            Ok(rows)
        }
        .await;
        let _ = tx.send(match result {
            Ok(rows) => BgOp::AnomalyReportFetched { rows },
            Err(e) => BgOp::AnomalyReportFailed(e),
        });
    });
    rx
}
