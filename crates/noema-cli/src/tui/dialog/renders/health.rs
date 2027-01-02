//! `:health` 健康度对话框渲染。

use super::prelude::*;

/// 渲染 `:health` 对话框（bridge `/health/deep` 启动健康度）。
///
/// 顶端状态条（OK / DEGRADED）+ 组件清单表格 + raw JSON 详情。
pub(in crate::tui::dialog) fn render_health_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    use ratatui::layout::{Constraint, Direction, Layout};

    let theme = app.theme();

    let verdict = if app.health_all_ok { "OK" } else { "DEGRADED" };
    let verdict_style = if app.health_all_ok {
        Style::default().fg(theme.success).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.error).add_modifier(Modifier::BOLD)
    };

    // 1) 顶部状态条
    let mut status_lines = vec![Line::from(vec![
        Span::raw("Overall: "),
        Span::styled(verdict, verdict_style),
        Span::raw(format!("  ({})", app.health_status)),
    ])];
    let http_stats_line = match &app.http_client_stats {
        Some(stats) if stats.available => format!(
            "Shared HTTP: req={} err={} in_flight={} shutdowns={} (uptime {}s)",
            stats.requests_total,
            stats.errors_total,
            stats.in_flight,
            stats.shutdowns_total,
            stats.uptime_seconds
        ),
        Some(_) => "Shared HTTP: unavailable".to_string(),
        None => format!("Shared HTTP: {}", app.http_client_stats_status),
    };
    status_lines.push(Line::from(Span::styled(
        http_stats_line,
        Style::default().fg(theme.muted),
    )));
    let token_budget_line = app
        .health_components
        .get("token_budget")
        .map(format_token_budget_summary)
        .unwrap_or_else(|| "Token budget: (no data; refresh :health)".to_string());
    status_lines.push(Line::from(Span::styled(
        token_budget_line,
        Style::default().fg(theme.muted),
    )));
    if let Some(t) = app.health_last_refresh {
        let elapsed = t.elapsed().as_secs();
        status_lines.push(Line::from(Span::styled(
            format!("Last refresh: {elapsed}s ago  (r: refresh, Esc: close)"),
            Style::default().fg(theme.muted),
        )));
    } else {
        status_lines.push(Line::from(Span::styled(
            "No refresh yet — press r to probe /health/deep".to_string(),
            Style::default().fg(theme.muted),
        )));
    }

    let status_block = Block::default().borders(Borders::ALL).title(" Bridge Health (`:health`) ");
    let status_para = Paragraph::new(Text::from(status_lines)).block(status_block);
    frame.render_widget(status_para, area);

    // 内部布局：状态条 + 组件表 + 详情
    let inner = area.inner(Margin::new(1, 1));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Min(5),
            Constraint::Length(8),
        ])
        .split(inner);

    // 2) 组件清单（status / path 等）
    let header = Row::new(vec![
        Cell::from("Component")
            .style(Style::default().fg(theme.muted).add_modifier(Modifier::BOLD)),
        Cell::from("Status").style(Style::default().fg(theme.muted).add_modifier(Modifier::BOLD)),
        Cell::from("Detail").style(Style::default().fg(theme.muted).add_modifier(Modifier::BOLD)),
    ]);

    let rows: Vec<Row> = if app.health_components.is_empty() {
        vec![Row::new(vec![
            Cell::from("—"),
            Cell::from("—"),
            Cell::from("no data; press r"),
        ])]
    } else {
        // 排序：ok → absent → degraded，便于快速读出异常
        let mut keys: Vec<&String> = app.health_components.keys().collect();
        keys.sort_by_key(|k| {
            let status = app
                .health_components
                .get(*k)
                .and_then(|v| v.get("status"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match status {
                "ok" => 0,
                "absent" => 1,
                _ => 2,
            }
        });
        keys.into_iter()
            .map(|k| {
                let v = app.health_components.get(k).cloned().unwrap_or(serde_json::Value::Null);
                let status =
                    v.get("status").and_then(|s| s.as_str()).unwrap_or("unknown").to_string();
                // 优先显示组件特定字段：
                //   session_db → path
                //   token_budget → usage/cap/exhausted 摘要
                //   其他 → 整 JSON
                let detail = if let Some(p) = v.get("path").and_then(|p| p.as_str()) {
                    p.to_string()
                } else if k == "token_budget" {
                    let usage = v.get("usage").and_then(|n| n.as_u64()).unwrap_or(0);
                    let cap = v.get("cap").and_then(|n| n.as_u64());
                    let exhausted = v.get("exhausted").and_then(|b| b.as_bool()).unwrap_or(false);
                    match cap {
                        Some(c) => format!(
                            "{}/{} tokens{}",
                            usage,
                            c,
                            if exhausted { " (exhausted)" } else { "" }
                        ),
                        None => format!("{} tokens (unbounded)", usage),
                    }
                } else {
                    v.to_string()
                };

                let status_style = match status.as_str() {
                    "ok" => Style::default().fg(theme.success),
                    "degraded" => Style::default().fg(theme.error),
                    "absent" => Style::default().fg(theme.muted),
                    _ => Style::default(),
                };
                Row::new(vec![
                    Cell::from(k.clone()),
                    Cell::from(status).style(status_style),
                    Cell::from(detail),
                ])
            })
            .collect()
    };

    let table = Table::new(
        rows,
        [
            Constraint::Length(16),
            Constraint::Length(12),
            Constraint::Min(20),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title(" Components "));
    frame.render_widget(table, chunks[1]);

    // 3) Token budget 聚合 + DAG/阶段进度 + 原始 JSON 预览（clamp scroll）
    let mut detail_lines: Vec<Line> = Vec::new();
    detail_lines.push(Line::from(Span::styled(
        "─ Token budget (aggregated) ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    )));
    if let Some(v) = app.health_components.get("token_budget") {
        detail_lines.push(Line::from(Span::raw(format_token_budget_summary(v))));
    } else {
        detail_lines.push(Line::from(Span::styled(
            "no token budget data (refresh :health)",
            Style::default().fg(theme.muted),
        )));
    }
    detail_lines.push(Line::from(Span::raw("")));
    detail_lines.push(Line::from(Span::styled(
        "─ Cognitive DAG / stage progress ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    )));
    if app.cognitive_stage_metrics.is_empty() {
        detail_lines.push(Line::from(Span::styled(
            "no stage metrics (refresh via :health or :cogsum)",
            Style::default().fg(theme.muted),
        )));
    } else {
        let total_count: u64 = app.cognitive_stage_metrics.iter().map(|m| m.count).sum();
        let total_tokens: u64 = app.cognitive_stage_metrics.iter().map(|m| m.tokens_total).sum();
        detail_lines.push(Line::from(Span::raw(format!(
            "stages={} total_count={} total_tokens={}",
            app.cognitive_stage_metrics.len(),
            total_count,
            total_tokens
        ))));
        for m in &app.cognitive_stage_metrics {
            let pct = if total_count == 0 {
                0.0
            } else {
                (m.count as f64) * 100.0 / (total_count as f64)
            };
            detail_lines.push(Line::from(Span::raw(format!(
                "  {:<8} count={:<4} ({:>5.1}%) duration={:.3}s tokens={}",
                m.stage, m.count, pct, m.duration_seconds_total, m.tokens_total
            ))));
        }
    }
    detail_lines.push(Line::from(Span::raw("")));
    detail_lines.push(Line::from(Span::styled(
        "raw components JSON:",
        Style::default().fg(theme.muted),
    )));
    let raw_text =
        serde_json::to_string_pretty(&serde_json::Value::Object(app.health_components.clone()))
            .unwrap_or_else(|_| "<failed to serialize>".into());
    detail_lines.extend(raw_text.lines().map(|l| Line::from(Span::raw(l.to_string()))));

    let visible: Vec<Line> = detail_lines.into_iter().skip(app.health_scroll).collect();
    let raw_para = Paragraph::new(Text::from(visible)).block(
        Block::default().borders(Borders::ALL).title(" Cognitive stage metrics / Raw JSON "),
    );
    frame.render_widget(raw_para, chunks[2]);
}
