// v2 认知循环仪表盘面板
// 显示引擎运行状态、异常仪表盘和混沌工程快照。

use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Gauge, Row, Table},
};

use super::App;

const STATUS_LABELS: &[&str] = &[
    "Cognitive Loop",
    "Anomaly Detector",
    "Chaos Engineering",
    "Quality Monitor",
    "Self-Programming",
];

pub(crate) fn handle_dashboard_key(key: crossterm::event::KeyEvent, app: &mut App) {
    // 仪表盘只读；`r` 手动刷新异常明细（REST /api/anomaly）。
    if key.code == crossterm::event::KeyCode::Char('r') {
        app.fetch_dashboard_anomalies();
    }
}

pub(crate) fn render_dashboard(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();

    // 分为顶部卡片与底部详情
    let [top_area, bottom_area] = Layout::vertical([
        Constraint::Length(8), // status cards + gauges
        Constraint::Min(6),    // anomaly / chaos detail table
    ])
    .areas(area);

    // ── 顶部：一行 5 张状态卡 ──────────────────────
    let card_widths = [
        Constraint::Length(22),
        Constraint::Length(24),
        Constraint::Length(22),
        Constraint::Length(22),
        Constraint::Length(22),
    ];
    let cards = Layout::horizontal(card_widths).split(top_area);

    let statuses = render_status_cards(app);
    for (i, card_area) in cards.iter().enumerate() {
        if i < statuses.len() {
            let (block, gauge_pct) = &statuses[i];
            let [label_area, bar_area] =
                Layout::vertical([Constraint::Length(3), Constraint::Length(3)]).areas(*card_area);
            frame.render_widget(block.clone(), label_area);
            let gauge = Gauge::default()
                .gauge_style(
                    Style::default()
                        .fg(theme.primary)
                        .bg(theme.border)
                        .add_modifier(Modifier::BOLD),
                )
                .percent(*gauge_pct);
            frame.render_widget(gauge, bar_area);
        }
    }

    // ── 底部：最近异常 / 混沌实验 / 状态表 ──
    let bottom_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.primary))
        .title(" Operational Status ");
    let inner = bottom_block.inner(bottom_area);
    frame.render_widget(bottom_block, bottom_area);

    let [left_table, right_side] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(inner);
    let [chaos_area, team_area] =
        Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)])
            .areas(right_side);

    render_anomaly_table(frame, left_table, app);
    render_chaos_table(frame, chaos_area, app);
    render_team_table(frame, team_area, app);
}

/// 返回 5 张状态卡各自的 (block, gauge_percent)。
fn render_status_cards(app: &App) -> Vec<(Block<'static>, u16)> {
    let theme = app.theme();
    let cog_active = app.dashboard_cog_active;
    let anomaly_count = app.dashboard_anomaly_count;
    let chaos_running = app.dashboard_chaos_running;
    // 质量与自编程卡片由已安装技能（含自编程注册的 quality:<n> 标签）驱动；
    // 无数据时显式显示 "n/a" 而不是伪造一个分数。
    let sp_stats = app.dashboard_sp_stats;
    let quality_score = sp_stats.average_quality;
    let sp_count = sp_stats.self_programmed;

    let states: [(u16, String); 5] = [
        (
            if cog_active { 75 } else { 10 },
            if cog_active { "active" } else { "idle" }.to_string(),
        ),
        (
            ((anomaly_count as u16).min(10).saturating_sub(1) * 10).min(100),
            if anomaly_count > 0 { "alert" } else { "normal" }.to_string(),
        ),
        (
            if chaos_running { 90 } else { 10 },
            if chaos_running { "running" } else { "stopped" }.to_string(),
        ),
        (
            quality_score.unwrap_or(0),
            match quality_score {
                Some(q) if q > 70 => format!("good {q}%"),
                Some(q) => format!("poor {q}%"),
                None => "n/a".to_string(),
            },
        ),
        (
            if sp_count > 0 { 100 } else { 10 },
            if sp_count > 0 {
                format!("{sp_count} skills")
            } else {
                "idle".to_string()
            },
        ),
    ];

    STATUS_LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let (pct, status) = &states[i];
            let fg = match status.as_str() {
                "active" | "running" | "normal" => theme.success,
                "alert" | "pending" => theme.warning,
                "idle" | "stopped" | "n/a" => theme.muted,
                s if s.starts_with("good") => theme.success,
                s if s.starts_with("poor") => theme.warning,
                s if s.ends_with("skills") => theme.secondary,
                _ => theme.fg,
            };
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme.border))
                .title(Line::from(vec![
                    Span::styled(
                        *label,
                        Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw("  "),
                    Span::styled(status.clone(), Style::default().fg(fg)),
                ]))
                .title_alignment(ratatui::layout::Alignment::Center)
                .to_owned();
            (block, *pct)
        })
        .collect()
}

fn render_anomaly_table(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let rows: Vec<Row> = if app.dashboard_anomalies.is_empty() {
        // 无异常（或尚未拉取到）时只显示一行真实状态，不再伪造演示数据——
        // 之前用 fuel_spike / fail_rate 占位会让运维误以为系统真的在报警。
        let status = if app.dashboard_anomaly_status.is_empty() {
            "no anomalies".to_string()
        } else {
            app.dashboard_anomaly_status.clone()
        };
        vec![Row::new(vec![
            Cell::from(Span::styled("—", Style::default().fg(theme.muted))),
            Cell::from(Span::styled(status, Style::default().fg(theme.muted))),
            Cell::from(Span::styled("—", Style::default().fg(theme.muted))),
            Cell::from(Span::styled("—", Style::default().fg(theme.muted))),
        ])]
    } else {
        // 最新的在最后：倒序遍历，最多展示 5 条。
        app.dashboard_anomalies
            .iter()
            .rev()
            .take(5)
            .map(|row| {
                let severity_color = match row.severity.as_str() {
                    "critical" | "high" => theme.error,
                    "medium" => theme.warning,
                    "low" => theme.success,
                    _ => theme.fg,
                };
                let delta = if row.expected.abs() > f64::EPSILON {
                    format!("{:.1}x", row.observed / row.expected)
                } else {
                    format!("{:.1}", row.observed)
                };
                Row::new(vec![
                    Cell::from(Span::styled(
                        row.severity.clone(),
                        Style::default().fg(severity_color),
                    )),
                    Cell::from(Span::styled(
                        row.node_name.clone(),
                        Style::default().fg(theme.fg),
                    )),
                    Cell::from(Span::styled(
                        row.metric.clone(),
                        Style::default().fg(theme.fg),
                    )),
                    Cell::from(Span::styled(delta, Style::default().fg(severity_color))),
                ])
            })
            .collect()
    };

    let title = format!(" Anomalies ({} shown) ", app.dashboard_anomaly_count.min(5));
    let table = Table::new(
        rows,
        [
            Constraint::Length(9),
            Constraint::Length(16),
            Constraint::Length(12),
            Constraint::Min(8),
        ],
    )
    .block(Block::default().title(title));
    frame.render_widget(table, area);
}

fn render_chaos_table(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let rows: Vec<Row> = if app.dashboard_chaos_running {
        vec![Row::new(vec![
            Cell::from(Span::styled("active", Style::default().fg(theme.warning))),
            Cell::from(Span::styled("running", Style::default().fg(theme.success))),
            Cell::from(Span::styled("—", Style::default().fg(theme.muted))),
        ])]
    } else {
        vec![Row::new(vec![
            Cell::from(Span::styled("none", Style::default().fg(theme.muted))),
            Cell::from(Span::styled("—", Style::default().fg(theme.muted))),
            Cell::from(Span::styled("—", Style::default().fg(theme.muted))),
        ])]
    };

    let table = Table::new(
        rows,
        [
            Constraint::Length(16),
            Constraint::Length(14),
            Constraint::Length(10),
        ],
    )
    .block(Block::default().title(" Chaos Experiments "));
    frame.render_widget(table, area);
}

/// 团队并行视图（M3.1）：任务状态/任务树（扁平）+ 冲突影响 + 事件日志。
fn render_team_table(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let [tasks_area, log_area] =
        Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(area);

    // 任务状态（按最近更新顺序展示；可视作并行任务树的扁平视图）
    let mut task_rows: Vec<Row> = Vec::new();
    for t in app.team_tasks.iter().rev().take(8) {
        let (status_style, status_label) = match t.status.as_str() {
            "ok" => (Style::default().fg(theme.success), "ok"),
            "failed" => (Style::default().fg(theme.error), "failed"),
            "running" => (Style::default().fg(theme.warning), "running"),
            other => (Style::default().fg(theme.muted), other),
        };
        let mut detail = format!("{} {}", t.agent_id, t.tool_id).trim().to_string();
        if detail.is_empty() {
            detail = t.task_id.clone();
        }
        if let Some(err) = &t.error {
            detail = format!("{detail} ! {err}");
        }
        task_rows.push(Row::new(vec![
            Cell::from(Span::styled(status_label.to_string(), status_style)),
            Cell::from(Span::styled(
                t.task_id.clone(),
                Style::default().fg(theme.secondary),
            )),
            Cell::from(Span::styled(detail, Style::default().fg(theme.fg))),
            Cell::from(Span::styled(
                if t.duration_ms > 0 {
                    format!("{}ms", t.duration_ms)
                } else {
                    "-".into()
                },
                Style::default().fg(theme.muted),
            )),
        ]));
    }

    // 无任务时回退展示冲突/影响摘要，避免面板空白。
    if task_rows.is_empty() {
        for c in app.team_conflicts.iter().rev().take(2) {
            task_rows.push(Row::new(vec![
                Cell::from(Span::styled("conflict", Style::default().fg(theme.error))),
                Cell::from(Span::styled(
                    c.kind.clone(),
                    Style::default().fg(theme.warning),
                )),
                Cell::from(Span::styled(
                    format!("{} ({})", c.key, c.task_ids.join(",")),
                    Style::default().fg(theme.fg),
                )),
                Cell::from(Span::styled(
                    "-".to_string(),
                    Style::default().fg(theme.muted),
                )),
            ]));
        }
        for i in app.team_impacts.iter().rev().take(2) {
            task_rows.push(Row::new(vec![
                Cell::from(Span::styled("impact", Style::default().fg(theme.warning))),
                Cell::from(Span::styled(
                    format!("batch {}", i.batch_index),
                    Style::default().fg(theme.secondary),
                )),
                Cell::from(Span::styled(
                    format!(
                        "{} paths -> {} tasks",
                        i.changed_paths.len(),
                        i.affected_task_ids.len()
                    ),
                    Style::default().fg(theme.fg),
                )),
                Cell::from(Span::styled(
                    "-".to_string(),
                    Style::default().fg(theme.muted),
                )),
            ]));
        }
    }
    if task_rows.is_empty() {
        task_rows.push(Row::new(vec![
            Cell::from(Span::styled("idle", Style::default().fg(theme.muted))),
            Cell::from(Span::styled(
                "-".to_string(),
                Style::default().fg(theme.muted),
            )),
            Cell::from(Span::styled(
                "no team tasks/conflicts/impacts".to_string(),
                Style::default().fg(theme.muted),
            )),
            Cell::from(Span::styled(
                "-".to_string(),
                Style::default().fg(theme.muted),
            )),
        ]));
    }

    let task_title = format!(
        " Team Tasks ({}, {} conflicts, {} impacts) ",
        app.team_event_status,
        app.team_conflicts.len(),
        app.team_impacts.len()
    );
    let task_table = Table::new(
        task_rows,
        [
            Constraint::Length(8),
            Constraint::Length(16),
            Constraint::Min(10),
            Constraint::Length(8),
        ],
    )
    .header(
        Row::new(["status", "task", "agent/tool/detail", "dur"])
            .style(Style::default().fg(theme.muted)),
    )
    .block(Block::default().title(task_title));
    frame.render_widget(task_table, tasks_area);

    // 事件日志
    let mut log_rows: Vec<Row> = Vec::new();
    for ev in app.team_events.iter().rev().take(6) {
        let style = match ev.event_type.as_str() {
            "team_error" => Style::default().fg(theme.error),
            "team_task_completed" => Style::default().fg(theme.secondary),
            "team_complete" => Style::default().fg(theme.success),
            "team_conflict_detected" => Style::default().fg(theme.warning),
            _ => Style::default().fg(theme.fg),
        };
        log_rows.push(Row::new(vec![
            Cell::from(Span::styled(ev.event_type.clone(), style)),
            Cell::from(Span::styled(
                ev.summary.clone(),
                Style::default().fg(theme.fg),
            )),
        ]));
    }
    if log_rows.is_empty() {
        log_rows.push(Row::new(vec![
            Cell::from(Span::styled(
                "log".to_string(),
                Style::default().fg(theme.muted),
            )),
            Cell::from(Span::styled(
                "no team events yet".to_string(),
                Style::default().fg(theme.muted),
            )),
        ]));
    }
    let log_table = Table::new(log_rows, [Constraint::Length(24), Constraint::Min(10)])
        .block(Block::default().title(" Team Event Log "));
    frame.render_widget(log_table, log_area);
}
