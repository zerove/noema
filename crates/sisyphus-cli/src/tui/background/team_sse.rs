use super::{BgOp, TeamConflictRow, TeamEventRow, TeamImpactRow, TeamTaskRow};

fn string_array(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|items| {
            items.iter().filter_map(|item| item.as_str().map(ToString::to_string)).collect()
        })
        .unwrap_or_default()
}

/// 解析 `/api/events` 的单个 SSE `data:` JSON。
///
/// 识别团队冲突/影响/任务状态/通用团队事件；其他事件与格式错误返回 `None`。
/// 纯函数，便于单测覆盖事件字段映射而不依赖真实 SSE 连接。
pub(crate) fn parse_team_sse_data(data: &str) -> Option<BgOp> {
    let value: serde_json::Value = serde_json::from_str(data).ok()?;
    let event_type = value.get("event_type").and_then(|v| v.as_str())?;
    if !event_type.starts_with("team_") {
        return None;
    }
    let payload = value.get("payload")?;
    let goal_id = payload.get("goal_id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    match event_type {
        "team_conflict_detected" => {
            let kind = payload.get("kind")?.as_str()?.to_string();
            let key = payload.get("key")?.as_str()?.to_string();
            let task_ids = string_array(payload.get("task_ids"));
            Some(BgOp::TeamConflictDetected(TeamConflictRow {
                goal_id,
                kind,
                key,
                task_ids,
            }))
        },
        "team_workspace_impact" => {
            let batch_index = payload
                .get("batch_index")
                .and_then(|v| v.as_u64())
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0);
            let changed_paths = string_array(payload.get("changed_paths"));
            let affected_task_ids = string_array(payload.get("affected_task_ids"));
            Some(BgOp::TeamWorkspaceImpact(TeamImpactRow {
                goal_id,
                batch_index,
                changed_paths,
                affected_task_ids,
            }))
        },
        "team_task_started" => Some(BgOp::TeamTaskUpdated(TeamTaskRow {
            goal_id: goal_id.clone(),
            task_id: payload
                .get("task_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            agent_id: payload
                .get("agent_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            tool_id: payload
                .get("tool_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            status: "running".to_string(),
            duration_ms: 0,
            error: None,
        })),
        "team_task_completed" => {
            let result = payload.get("result");
            let success =
                result.and_then(|r| r.get("success")).and_then(|v| v.as_bool()).unwrap_or(false);
            let error = result.and_then(|r| r.get("error")).and_then(|v| v.as_str()).map(|s| {
                let mut t = s.to_string();
                if t.chars().count() > 120 {
                    t = t.chars().take(120).collect::<String>() + "…";
                }
                t
            });
            Some(BgOp::TeamTaskUpdated(TeamTaskRow {
                goal_id: goal_id.clone(),
                task_id: result
                    .and_then(|r| r.get("task_id"))
                    .or_else(|| payload.get("task_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                agent_id: result
                    .and_then(|r| r.get("agent_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                tool_id: String::new(),
                status: if success {
                    "ok".to_string()
                } else {
                    "failed".to_string()
                },
                duration_ms: result
                    .and_then(|r| r.get("duration_ms"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                error,
            }))
        },
        _ => {
            let summary = match event_type {
                "team_planning" => format!(
                    "planning: {}",
                    payload.get("objective").and_then(|v| v.as_str()).unwrap_or("")
                ),
                "team_plan_ready" => format!(
                    "plan ready: {} tasks",
                    payload.get("task_count").and_then(|v| v.as_u64()).unwrap_or(0)
                ),
                "team_synthesizing" => format!(
                    "synthesizing: ok={} failed={}",
                    payload.get("completed").and_then(|v| v.as_u64()).unwrap_or(0),
                    payload.get("failed").and_then(|v| v.as_u64()).unwrap_or(0)
                ),
                "team_complete" => {
                    let report = payload.get("report");
                    let success = report.and_then(|r| r.get("success")).and_then(|v| v.as_bool());
                    format!("complete: success={}", success.unwrap_or(false))
                },
                "team_error" => format!(
                    "error: {}",
                    payload.get("message").and_then(|v| v.as_str()).unwrap_or("unknown")
                ),
                "team_replanning" => format!(
                    "replanning #{}: {}",
                    payload.get("iteration").and_then(|v| v.as_u64()).unwrap_or(0),
                    payload.get("reason").and_then(|v| v.as_str()).unwrap_or("")
                ),
                "team_reflecting" => format!(
                    "reflecting #{}",
                    payload.get("iteration").and_then(|v| v.as_u64()).unwrap_or(0)
                ),
                "team_recovery_retry" => format!(
                    "recovery retry #{}: {} task(s)",
                    payload.get("round").and_then(|v| v.as_u64()).unwrap_or(0),
                    payload
                        .get("task_ids")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0)
                ),
                "team_impact_retry" => format!(
                    "impact retry #{}: {} task(s)",
                    payload.get("round").and_then(|v| v.as_u64()).unwrap_or(0),
                    payload
                        .get("task_ids")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0)
                ),
                "team_llm_remediation" => format!(
                    "llm remediation #{}: failed={} fixes={}",
                    payload.get("round").and_then(|v| v.as_u64()).unwrap_or(0),
                    payload
                        .get("failed_task_ids")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0),
                    payload.get("remediation_task_count").and_then(|v| v.as_u64()).unwrap_or(0)
                ),
                _ => event_type.trim_start_matches("team_").replace('_', " "),
            };
            Some(BgOp::TeamEventLogged(TeamEventRow {
                goal_id,
                event_type: event_type.to_string(),
                summary,
            }))
        },
    }
}

/// 订阅 bridge SSE 团队事件流，驱动仪表盘团队冲突/影响面板。
///
/// 断线或 bridge 不可达时后台任务静默结束（TUI 其他功能不依赖它）；
/// `App::process_events` 从返回的 channel 轮询事件。
pub fn spawn_team_event_stream(rest_base: String) -> tokio::sync::mpsc::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::mpsc::channel(100);
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        use futures::StreamExt;
        let base = rest_base.trim_end_matches('/');
        let url = format!("{base}/api/events?heartbeat=0");
        let resp =
            match crate::bridge::with_bearer_auth(reqwest::Client::new().get(&url)).send().await {
                Ok(resp) if resp.status().is_success() => resp,
                _ => return,
            };
        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        while let Some(chunk) = stream.next().await {
            let Ok(bytes) = chunk else { break };
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            if buffer.contains('\r') {
                buffer = buffer.replace("\r\n", "\n");
            }
            while let Some(idx) = buffer.find("\n\n") {
                let block: String = buffer.drain(..idx + 2).collect();
                for line in block.lines() {
                    let Some(data) = line.strip_prefix("data:") else {
                        continue;
                    };
                    let Some(op) = parse_team_sse_data(data.trim()) else {
                        continue;
                    };
                    if tx.send(op).await.is_err() {
                        return;
                    }
                }
            }
        }
    });
    rx
}
