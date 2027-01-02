use super::super::*;

impl App {
    pub(crate) fn apply_bg_op(&mut self, op: crate::tui::background::BgOp) {
        match op {
            crate::tui::background::BgOp::SopsListed { count, sops } => {
                self.sop_sops = sops;
                self.sop_sel = 0;
                self.sop_status = format!("connected ({} SOPs)", count);
            },
            crate::tui::background::BgOp::SopsFailed(e) => {
                self.sop_status = format!("failed: {e}");
            },
            crate::tui::background::BgOp::SopExecuted { sop_id, result } => {
                let rendered = serde_json::from_str::<serde_json::Value>(&result)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or(result);
                self.sop_result = Some(rendered);
                self.sop_status = format!("executed {sop_id}");
            },
            crate::tui::background::BgOp::SopExecuteFailed { sop_id, error } => {
                // 错误提示抽样（T2.4）：统一走 hints 目录，未命中时不附加提示。
                let hint = crate::hints::suggest_hint(&error);
                let hint_line = hint.map(|h| format!(" 提示: {}", h.message)).unwrap_or_default();
                self.sop_result = None;
                self.sop_status = format!("execute {sop_id} failed: {error}{hint_line}");
            },

            crate::tui::background::BgOp::SopTraceFetched { sop_id, trace } => {
                self.sop_trace = trace
                    .into_iter()
                    .map(|e| crate::tui::app::TraceEvent {
                        node_id: e.node_id,
                        status: e.status,
                        output: e.output,
                        fuel: e.fuel_consumed,
                        duration: e.duration_ms,
                    })
                    .collect();
                self.sop_trace_scroll = 0;
                self.add_log(LogEntry::Info(format!("Fetched trace for {sop_id}")));
            },
            crate::tui::background::BgOp::SopTraceFailed(e) => {
                self.add_log(LogEntry::Error(format!("Failed to fetch trace: {e}")));
            },
            crate::tui::background::BgOp::CognitiveTraceFetched {
                rows,
                stage_metrics,
            } => {
                self.cog_trace = rows;
                self.cog_trace_scroll = 0;
                self.cog_trace_detail = None;
                if !stage_metrics.is_empty() {
                    self.cognitive_stage_metrics = stage_metrics;
                }
                self.cog_trace_status = format!("connected ({} decisions)", self.cog_trace.len());
                self.add_log(LogEntry::Info(format!(
                    "Fetched {} cognitive decisions",
                    self.cog_trace.len()
                )));
            },
            crate::tui::background::BgOp::CognitiveTraceHistoryFetched {
                rows,
                stage_metrics,
            } => {
                self.cog_trace = rows;
                self.cog_trace_scroll = 0;
                self.cog_trace_detail = None;
                if !stage_metrics.is_empty() {
                    self.cognitive_stage_metrics = stage_metrics;
                }
                self.cog_trace_status =
                    format!("history ({} persisted decisions)", self.cog_trace.len());
                self.add_log(LogEntry::Info(format!(
                    "Fetched {} persisted cognitive decisions",
                    self.cog_trace.len()
                )));
            },
            crate::tui::background::BgOp::CognitiveSummaryFetched {
                summary,
                stage_metrics,
            } => {
                self.cog_summary = Some(summary);
                if !stage_metrics.is_empty() {
                    self.cognitive_stage_metrics = stage_metrics;
                }
                self.cog_summary_status = "connected".into();
                if let Some(s) = &self.cog_summary {
                    self.add_log(LogEntry::Info(format!(
                        "Fetched cognitive summary ({} decisions, {} stage metrics)",
                        s.total_decisions,
                        self.cognitive_stage_metrics.len()
                    )));
                }
            },
            crate::tui::background::BgOp::CognitiveSummaryFailed(e) => {
                self.cog_summary_status = format!("failed: {e}");
                self.add_log(LogEntry::Error(format!(
                    "Failed to fetch cognitive summary: {e}"
                )));
            },
            crate::tui::background::BgOp::CognitiveTraceFailed(e) => {
                self.cog_trace_status = format!("failed: {e}");
                self.add_log(LogEntry::Error(format!(
                    "Failed to fetch cognitive trace: {e}"
                )));
            },
            crate::tui::background::BgOp::AnomalyReportFetched { rows } => {
                self.dashboard_anomaly_count = rows.len();
                self.dashboard_anomaly_status = format!("connected ({} anomalies)", rows.len());
                self.dashboard_cog_active = true;
                self.dashboard_anomalies = rows;
            },
            crate::tui::background::BgOp::AnomalyReportFailed(e) => {
                // 保留上一次成功拉取的明细，只更新状态，避免界面瞬间清空。
                self.dashboard_anomaly_status = format!("failed: {e}");
                self.add_log(LogEntry::Error(format!("Failed to fetch anomalies: {e}")));
            },
            crate::tui::background::BgOp::TeamConflictDetected(row) => {
                self.team_conflicts.push(row);
                if self.team_conflicts.len() > 50 {
                    let excess = self.team_conflicts.len() - 50;
                    self.team_conflicts.drain(..excess);
                }
                self.team_event_status = format!(
                    "connected ({} conflicts, {} impacts)",
                    self.team_conflicts.len(),
                    self.team_impacts.len()
                );
            },
            crate::tui::background::BgOp::TeamWorkspaceImpact(row) => {
                self.team_impacts.push(row);
                if self.team_impacts.len() > 50 {
                    let excess = self.team_impacts.len() - 50;
                    self.team_impacts.drain(..excess);
                }
                self.team_event_status = format!(
                    "connected ({} conflicts, {} impacts)",
                    self.team_conflicts.len(),
                    self.team_impacts.len()
                );
            },
            crate::tui::background::BgOp::TeamTaskUpdated(row) => {
                if let Some(existing) = self
                    .team_tasks
                    .iter_mut()
                    .find(|t| t.task_id == row.task_id && t.goal_id == row.goal_id)
                {
                    // started 不覆盖已完成状态；completed 补全 agent/tool。
                    if row.status == "running" && existing.status != "running" {
                        // keep terminal status
                    } else {
                        if existing.agent_id.is_empty() {
                            existing.agent_id = row.agent_id.clone();
                        }
                        if existing.tool_id.is_empty() {
                            existing.tool_id = row.tool_id.clone();
                        }
                        existing.status = row.status.clone();
                        if row.duration_ms > 0 {
                            existing.duration_ms = row.duration_ms;
                        }
                        if row.error.is_some() {
                            existing.error = row.error.clone();
                        }
                    }
                    if existing.agent_id.is_empty() {
                        existing.agent_id = row.agent_id;
                    }
                    if existing.tool_id.is_empty() {
                        existing.tool_id = row.tool_id;
                    }
                } else {
                    self.team_tasks.push(row);
                }
                if self.team_tasks.len() > 100 {
                    let excess = self.team_tasks.len() - 100;
                    self.team_tasks.drain(..excess);
                }
                self.team_event_status = format!(
                    "connected ({} conflicts, {} impacts, {} tasks)",
                    self.team_conflicts.len(),
                    self.team_impacts.len(),
                    self.team_tasks.len()
                );
            },
            crate::tui::background::BgOp::TeamEventLogged(row) => {
                self.team_events.push(row);
                if self.team_events.len() > 200 {
                    let excess = self.team_events.len() - 200;
                    self.team_events.drain(..excess);
                }
                self.team_event_status = format!(
                    "connected ({} conflicts, {} impacts, {} tasks)",
                    self.team_conflicts.len(),
                    self.team_impacts.len(),
                    self.team_tasks.len()
                );
            },
            crate::tui::background::BgOp::HealthDeepFetched {
                all_ok,
                components,
                raw: _,
                stage_metrics,
                http_client_stats,
            } => {
                self.health_all_ok = all_ok;
                self.health_components = components;
                self.cognitive_stage_metrics = stage_metrics;
                if let Some(stats) = http_client_stats {
                    let status = if stats.available {
                        "connected"
                    } else {
                        "unavailable"
                    };
                    self.http_client_stats_status = status.into();
                    self.http_client_stats = Some(stats);
                } else {
                    self.http_client_stats_status = "unavailable".into();
                }
                self.health_status = if all_ok {
                    "all components ok".into()
                } else {
                    "one or more components degraded".into()
                };
                self.health_last_refresh = Some(std::time::Instant::now());
                self.add_log(LogEntry::Info(format!(
                    "Health probe: {} ({} components, {} stage metrics)",
                    if all_ok { "ok" } else { "degraded" },
                    self.health_components.len(),
                    self.cognitive_stage_metrics.len()
                )));
            },
            crate::tui::background::BgOp::HealthDeepFailed(e) => {
                self.health_status = format!("failed: {e}");
                self.add_log(LogEntry::Error(format!(
                    "Failed to fetch /health/deep: {e}"
                )));
            },

            crate::tui::background::BgOp::RoadmapFetched {
                projection,
                bottlenecks,
            } => {
                self.roadmap_projection = Some(projection);
                self.roadmap_bottlenecks = Some(bottlenecks);
                self.roadmap_status = "connected".into();
            },
            crate::tui::background::BgOp::RoadmapFailed(e) => {
                self.roadmap_projection = None;
                self.roadmap_bottlenecks = None;
                self.roadmap_status = format!("failed: {e}");
            },
            crate::tui::background::BgOp::BridgeCmd { entries } => {
                for entry in entries {
                    self.add_log(entry.clone());
                    // 作为流式事件捕获
                    self.stream_events.push(crate::tui::app::StreamEvent {
                        source: "bridge".into(),
                        message: entry.entry_text().to_string(),
                    });
                }
            },
            crate::tui::background::BgOp::DevResult {
                goal,
                report,
                success,
            } => {
                if success {
                    self.add_log(LogEntry::Success(format!("Dev agent completed: {goal}")));
                } else {
                    self.add_log(LogEntry::Warn(format!(
                        "Dev agent finished with issues: {goal}"
                    )));
                }
                self.dev_report = Some(report);
                self.dev_status = "done".into();
            },
            crate::tui::background::BgOp::DevAsk { tool_id } => {
                self.dev_ask = Some(tool_id.clone());
                self.add_log(LogEntry::Info(format!(
                    "Dev agent awaiting approval: {tool_id}"
                )));
            },
            crate::tui::background::BgOp::SessionUpdated { session_id, errors } => {
                for entry in &errors {
                    self.add_log(entry.clone());
                }
                if let Some(first_err) = errors.first() {
                    self.notification = Some((
                        first_err.entry_text().to_string(),
                        std::time::Instant::now(),
                    ));
                }
                self.refresh_sessions();
                let viewing_session = self.session_detail.as_ref().map(|d| d.id.clone());
                if viewing_session.as_deref() == Some(&session_id) {
                    let db = self.data_dir.join("sessions.json");
                    if let Ok(session) = crate::tools::session_get(&db, &session_id) {
                        self.set_session_detail(Some(session));
                    }
                    self.session_detail_scroll = usize::MAX;
                    // 代理响应后生成上下文建议
                    let last_role = self
                        .session_detail
                        .as_ref()
                        .and_then(|d| d.messages.last())
                        .map(|m| m.role.as_str());
                    if last_role == Some("assistant") {
                        self.session_suggestions = vec![
                            "Type a follow-up message or press Esc to browse sessions".into(),
                            "Use /agent off to disable AI responses".into(),
                            "Use /suggest <topic> for targeted suggestions".into(),
                        ];
                    } else {
                        self.session_suggestions = vec![
                            "Press Enter to send your message".into(),
                            "Type /help for available commands".into(),
                            "Use @filename to reference a file".into(),
                        ];
                    }
                }
            },
            crate::tui::background::BgOp::TodoUpdated => {
                self.todo_dirty = true;
            },
            crate::tui::background::BgOp::SkillsAvailable { skills } => {
                self.skill_market_available = skills;
                self.skill_market_status = "available skills loaded".into();
            },
            crate::tui::background::BgOp::SkillsInstalled { skills } => {
                self.dashboard_sp_stats = SelfProgrammingStats::from_skills(&skills);
                self.skill_market_installed = skills;
                self.skill_market_status = "installed skills loaded".into();
            },
            crate::tui::background::BgOp::SkillOpResult { success, message } => {
                if success {
                    self.add_log(LogEntry::Success(message));
                    self.skill_market_status = "operation successful".into();
                } else {
                    self.add_log(LogEntry::Error(message));
                    self.skill_market_status = "operation failed".into();
                }
            },
            crate::tui::background::BgOp::WorkspacesListed { workspaces } => {
                self.workspaces = workspaces;
                self.workspace_status = "loaded".into();
            },
            crate::tui::background::BgOp::WorkspaceSwitched { id } => {
                self.workspace_status = format!("switched to {id}");
                self.add_log(LogEntry::Info(format!("Workspace switched to {id}")));
            },
            crate::tui::background::BgOp::WorkspaceOpResult { success, message } => {
                if success {
                    self.add_log(LogEntry::Success(message));
                    self.workspace_status = "operation successful".into();
                } else {
                    self.add_log(LogEntry::Error(message.clone()));
                    self.workspace_status = format!("error: {message}");
                }
            },
            crate::tui::background::BgOp::WorkspaceDeleted { id } => {
                self.workspace_status = format!("deleted {id}");
                self.add_log(LogEntry::Info(format!("Workspace deleted: {id}")));
                // 从本地列表移除
                self.workspaces.retain(|w| w.id != id);
                self.workspace_sel =
                    self.workspace_sel.min(self.workspaces.len().saturating_sub(1));
            },
            crate::tui::background::BgOp::OpUpdate {
                op_id,
                status,
                result,
            } => {
                // 作为流式事件捕获
                let msg = if result.is_empty() {
                    format!("[{}] {}", op_id, status)
                } else {
                    format!("[{}] {}: {}", op_id, status, result)
                };
                self.stream_events.push(crate::tui::app::StreamEvent {
                    source: op_id.clone(),
                    message: msg.clone(),
                });
                // 保持缓冲区有界
                if self.stream_events.len() > 500 {
                    let excess = self.stream_events.len() - 500;
                    self.stream_events.drain(..excess);
                }
                self.stream_show = true;
                if self.stream_scroll == 0 || self.stream_scroll == usize::MAX {
                    self.stream_scroll = usize::MAX; // auto-scroll
                }
                if op_id == "anomaly_detector" {
                    // 从类似 "5 anomalies" 的结果中解析数量
                    let count = result
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(0);
                    self.dashboard_anomaly_count = count;
                    // 状态 "NORMAL" 或 "ANOMALY" — 均表示认知循环处于激活
                    self.dashboard_cog_active = true;
                    self.add_log(LogEntry::Info(format!(
                        "Anomaly detector: {status} ({count} anomalies)"
                    )));
                } else if op_id.starts_with("chaos") {
                    self.dashboard_chaos_running = status == "RUNNING" || status == "STARTED";
                } else {
                    // 通用操作更新：记录日志
                    self.add_log(LogEntry::Info(format!("OpUpdate [{op_id}]: {status}")));
                }
            },
            crate::tui::background::BgOp::TopologyFetched { nodes } => {
                self.topology_nodes = nodes;
                // 选区不越界
                if self.topology_sel >= self.topology_nodes.len() {
                    self.topology_sel = self.topology_nodes.len().saturating_sub(1);
                }
                self.add_log(LogEntry::Info(
                    "System & Cognitive Loop Topology updated from Bridge.".into(),
                ));
            },
            crate::tui::background::BgOp::TopologyFailed(err) => {
                self.add_log(LogEntry::Error(format!("Failed to fetch topology: {err}")));
            },
        }
    }
}
