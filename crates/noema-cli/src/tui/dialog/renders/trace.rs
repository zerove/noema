//! 追踪类对话框渲染（认知追踪、执行追踪、认知健康摘要）。

use super::prelude::*;

pub(in crate::tui::dialog) fn render_cognitive_trace_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let source_label = if app.cog_trace_history_mode {
        "SQL history (persisted)"
    } else {
        "live buffer (memory)"
    };
    let stage_hint = if app.cognitive_stage_metrics.is_empty() {
        "stages: n/a (:health/:cogsum)".to_string()
    } else {
        let parts: Vec<String> = app
            .cognitive_stage_metrics
            .iter()
            .map(|m| format!("{}:n{} tok{}", m.stage, m.count, m.tokens_total))
            .collect();
        format!("stages: {}", parts.join(" "))
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" Cognitive Trace (Decision Chain) — {source_label} "))
        .title_bottom(format!(
            "{} | {} | Enter: details | r: refresh | h: {}/history | ↑↓/PgUp/PgDn: {} | g/G top/bottom | Esc close ",
            app.cog_trace_status,
            stage_hint,
            if app.cog_trace_history_mode { "live" } else { "history" },
            widgets::scroll_pct(app.cog_trace_scroll, app.cog_trace.len()),
        ))
        .border_style(Style::default().fg(theme.primary));

    if app.cog_trace.is_empty() {
        let text = Text::from(Line::from(Span::styled(
            "No cognitive decisions recorded yet. Run a goal/SOP first, then press 'r'.",
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(Paragraph::new(text).block(block), area);
        return;
    }

    // 布局：上方表格，下方可选详情
    let (table_area, detail_area) = if app.cog_trace_detail.is_some() {
        let chunks =
            Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).split(area);
        (chunks[0], Some(chunks[1]))
    } else {
        (area, None)
    };

    let rows: Vec<Row> = app
        .cog_trace
        .iter()
        .map(|row| {
            let time = if app.cog_trace_history_mode {
                let ms = row.timestamp_ms as i64;
                format_unix_millis(ms)
            } else {
                format!("{:.1}s", row.timestamp_ms as f64 / 1000.0)
            };
            let (tag, summary, tag_style) = cognitive_event_summary(&row.event, &theme);
            Row::new(vec![
                Span::styled(time, Style::default().fg(theme.muted)),
                Span::styled(&row.sop_id, Style::default().fg(theme.fg)),
                Span::styled(tag, tag_style),
                Span::styled(summary, Style::default().fg(theme.fg)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(9),
            Constraint::Percentage(14),
            Constraint::Percentage(16),
            Constraint::Percentage(61),
        ],
    )
    .header(Row::new(vec![
        Span::styled(
            "Time",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "SOP",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "Event",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "Summary",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
    ]))
    .block(Block::default().borders(Borders::NONE))
    .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

    frame.render_stateful_widget(
        table,
        table_area,
        &mut ratatui::widgets::TableState::default().with_selected(Some(app.cog_trace_scroll)),
    );

    // 决策详情面板
    if let Some(ref detail) = app.cog_trace_detail {
        let detail_block = Block::default()
            .borders(Borders::ALL)
            .title(" Decision Detail ")
            .border_style(Style::default().fg(theme.secondary));
        let detail_lines: Vec<Line> = detail
            .lines()
            .map(|l| Line::from(Span::styled(l.to_string(), Style::default().fg(theme.fg))))
            .collect();
        let detail_para =
            Paragraph::new(Text::from(detail_lines)).block(detail_block).wrap(Wrap { trim: false });
        frame.render_widget(detail_para, detail_area.unwrap_or(area));
    }

    frame.render_widget(block, area);
}
pub(in crate::tui::dialog) fn render_trace_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
    sop_id: &str,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" Execution Trace - {} ", sop_id))
        .title_bottom(format!(
            "{}{}{}",
            if app.sop_trace_detail.is_some() {
                "Enter: hide output | "
            } else {
                "Enter: show output | "
            },
            format_args!(
                "↑↓/PgUp/PgDn scroll: {} | g/G top/bottom | Esc close ",
                widgets::scroll_pct(app.sop_trace_scroll, app.sop_trace.len()),
            ),
            "",
        ))
        .border_style(Style::default().fg(theme.primary));

    if app.sop_trace.is_empty() {
        let para = Paragraph::new("No trace data available. Please run the SOP first.")
            .block(block)
            .style(Style::default().fg(theme.muted));
        frame.render_widget(para, area);
        return;
    }

    // 布局：上方表格，下方可选输出详情
    let (table_area, detail_area) = if app.sop_trace_detail.is_some() {
        let chunks =
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).split(area);
        (chunks[0], Some(chunks[1]))
    } else {
        (area, None)
    };

    let rows: Vec<Row> = app
        .sop_trace
        .iter()
        .map(|ev| {
            let status_style = match ev.status.as_str() {
                "ok" => Style::default().fg(theme.success),
                "error" => Style::default().fg(theme.error),
                _ => Style::default().fg(theme.fg),
            };
            Row::new(vec![
                Span::styled(&ev.node_id, Style::default().fg(theme.fg)),
                Span::styled(&ev.status, status_style),
                Span::styled(
                    format!("{}ms", ev.duration),
                    Style::default().fg(theme.muted),
                ),
                Span::styled(ev.fuel.to_string(), Style::default().fg(theme.muted)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Percentage(30),
            Constraint::Percentage(20),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
        ],
    )
    .header(Row::new(vec![
        Span::styled(
            "Node",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "Status",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "Duration",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "Fuel",
            Style::default().fg(theme.secondary).add_modifier(Modifier::BOLD),
        ),
    ]))
    .block(Block::default().borders(Borders::NONE))
    .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

    frame.render_stateful_widget(
        table,
        table_area,
        &mut ratatui::widgets::TableState::default().with_selected(Some(app.sop_trace_scroll)),
    );

    // 输出详情面板
    if let Some(ref output) = app.sop_trace_detail {
        let detail_block = Block::default()
            .borders(Borders::ALL)
            .title(" Node Output ")
            .border_style(Style::default().fg(theme.secondary));
        let detail_lines: Vec<Line> = if output.is_empty() {
            vec![Line::from(Span::styled(
                "(no output)",
                Style::default().fg(theme.muted),
            ))]
        } else {
            output
                .lines()
                .map(|l| Line::from(Span::styled(l.to_string(), Style::default().fg(theme.fg))))
                .collect()
        };
        let detail_para =
            Paragraph::new(Text::from(detail_lines)).block(detail_block).wrap(Wrap { trim: false });
        frame.render_widget(detail_para, detail_area.unwrap_or(area));
    }

    frame.render_widget(block, area);
}
/// 认知决策健康摘要对话框（跨会话聚合）。
pub(in crate::tui::dialog) fn render_cognitive_summary_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    use ratatui::layout::Constraint;
    let theme = app.theme();

    let Some(summary) = &app.cog_summary else {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Cognitive Health Summary (cross-session) ")
            .title_bottom(format!(
                "{} | r: refresh | Esc close ",
                app.cog_summary_status
            ))
            .border_style(Style::default().fg(theme.primary));
        let text = Text::from(Line::from(Span::styled(
            "No cognitive summary yet. Run a goal/SOP first, then press 'r'.",
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(Paragraph::new(text).block(block), area);
        return;
    };

    let (left, right) = {
        let chunks = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(area);
        (chunks[0], chunks[1])
    };

    let dev_style = |d: f64| {
        if d < 0.3 {
            theme.success
        } else if d < 0.6 {
            theme.warning
        } else {
            theme.error
        }
    };
    let conf_style = |c: f64| {
        if c >= 0.8 {
            theme.success
        } else if c >= 0.6 {
            theme.warning
        } else {
            theme.error
        }
    };

    let mut lines: Vec<Line> = vec![Line::from(Span::styled(
        "─ Decisions ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    ))];
    lines.push(Line::from(Span::raw(format!(
        "Total:  {}",
        summary.total_decisions
    ))));
    lines.push(Line::from(Span::raw(format!(
        "Steps:  {}    Reflections:  {}",
        summary.step_count, summary.reflection_count
    ))));
    lines.push(Line::from(Span::raw("")));
    lines.push(Line::from(Span::styled(
        "─ Quality (means) ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(vec![
        Span::styled("Deviation:  ", Style::default().fg(theme.muted)),
        Span::styled(
            format!("{:.3}", summary.avg_deviation),
            Style::default().fg(dev_style(summary.avg_deviation)),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("Confidence: ", Style::default().fg(theme.muted)),
        Span::styled(
            format!("{:.3}", summary.avg_confidence),
            Style::default().fg(conf_style(summary.avg_confidence)),
        ),
    ]));
    lines.push(Line::from(Span::raw(format!(
        "Stability:  {:.3}    Info gain:  {:.3}",
        summary.avg_stability, summary.avg_info_gain
    ))));
    lines.push(Line::from(Span::raw(format!(
        "Token cost: {}",
        summary.total_token_cost
    ))));

    let left_para =
        Paragraph::new(Text::from(lines)).block(Block::default().borders(Borders::NONE));
    frame.render_widget(left_para, left);

    // 右侧：决策分布 + 时间范围 + 健康判定
    let mut right_lines: Vec<Line> = vec![Line::from(Span::styled(
        "─ Reflection decisions ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    ))];
    let total_refl = summary.reflection_count.max(1);
    let bar_w = 18_usize;
    if summary.decision_counts.is_empty() {
        right_lines.push(Line::from(Span::styled(
            "no micro-reflections recorded",
            Style::default().fg(theme.muted),
        )));
    } else {
        let mut sorted: Vec<(&String, &u64)> = summary.decision_counts.iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(a.1));
        for (decision, count) in sorted {
            let ratio = *count as f64 / total_refl as f64;
            let filled = (ratio * bar_w as f64).round() as usize;
            let bar: String =
                "█".repeat(filled.min(bar_w)) + &"░".repeat(bar_w - filled.min(bar_w));
            right_lines.push(Line::from(Span::raw(format!(
                "{decision:<9} {:>4}  {bar} {:.0}%",
                count,
                ratio * 100.0
            ))));
        }
    }
    right_lines.push(Line::from(Span::raw("")));
    right_lines.push(Line::from(Span::styled(
        "─ Window ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    )));
    let fmt_ts = |ms: u128| -> String { format_unix_millis(ms as i64) };
    right_lines.push(Line::from(Span::raw(format!(
        "from: {}",
        fmt_ts(summary.first_timestamp_ms)
    ))));
    right_lines.push(Line::from(Span::raw(format!(
        "to:   {}",
        fmt_ts(summary.last_timestamp_ms)
    ))));
    right_lines.push(Line::from(Span::raw("")));
    right_lines.push(Line::from(Span::styled(
        "─ Health verdict ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    )));
    let (verdict, vstyle) = if summary.total_decisions == 0 {
        ("NO DATA".to_string(), theme.muted)
    } else if summary.avg_deviation < 0.3 && summary.avg_confidence >= 0.6 {
        ("STABLE".to_string(), theme.success)
    } else if summary.avg_deviation < 0.6 && summary.avg_confidence >= 0.4 {
        ("CAUTION".to_string(), theme.warning)
    } else {
        ("DRIFTING".to_string(), theme.error)
    };
    right_lines.push(Line::from(vec![
        Span::styled(
            format!("{verdict:<10}"),
            Style::default().fg(vstyle).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "low deviation + high confidence = stable loop",
            Style::default().fg(theme.muted),
        ),
    ]));

    right_lines.push(Line::from(Span::raw("")));
    right_lines.push(Line::from(Span::styled(
        "─ Stage cost (from :health/:cogsum) ─",
        Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
    )));
    if app.cognitive_stage_metrics.is_empty() {
        right_lines.push(Line::from(Span::styled(
            "no stage metrics (refresh via :health or :cogsum)",
            Style::default().fg(theme.muted),
        )));
    } else {
        for m in &app.cognitive_stage_metrics {
            right_lines.push(Line::from(Span::raw(format!(
                "{:<8} n={:<4} t={:.2}s tok={}",
                m.stage, m.count, m.duration_seconds_total, m.tokens_total
            ))));
        }
    }

    let right_para =
        Paragraph::new(Text::from(right_lines)).block(Block::default().borders(Borders::NONE));
    frame.render_widget(right_para, right);
}
