//! 列表类对话框渲染（工作区、会话、待办、LSP、SOP、路线图）。

use super::prelude::*;

pub(in crate::tui::dialog) fn render_workspace_list_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Workspaces ")
        .title_bottom(
            " ↑↓ select | Enter switch | d/Del: delete | r: refresh | Esc: close ".to_string(),
        )
        .border_style(Style::default().fg(theme.primary));

    if app.workspaces.is_empty() {
        let text = Text::from(Line::from(Span::styled(
            "No workspaces configured. Press 'r' to refresh.",
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(Paragraph::new(text).block(block), area);
        return;
    }

    let items: Vec<ListItem> = app
        .workspaces
        .iter()
        .enumerate()
        .map(|(i, ws)| {
            let style = if i == app.workspace_sel {
                Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED)
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {} ", ws.name), style.add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!(" (ID: {}) ", ws.id),
                    Style::default().fg(theme.muted),
                ),
                Span::styled(format!("\n  Project: {}", ws.project_id), style),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list,
        area,
        &mut ratatui::widgets::ListState::default().with_selected(Some(app.workspace_sel)),
    );
}

pub(in crate::tui::dialog) fn render_session_list_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let items: Vec<ListItem> = app
        .sessions
        .iter()
        .map(|s| {
            ListItem::new(Line::from(vec![
                Span::styled(&s.name, Style::default().fg(theme.fg)),
                Span::styled(
                    format!(" ({} msgs)", s.message_count),
                    Style::default().fg(theme.muted),
                ),
            ]))
        })
        .collect();
    widgets::render_list(
        frame,
        area,
        items,
        app.session_sel,
        " Sessions ".into(),
        &theme,
    );
}
pub(in crate::tui::dialog) fn render_todos_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Todos ")
        .border_style(Style::default().fg(theme.primary));

    if app.todo_items.is_empty() {
        let text = Text::from(Line::from(Span::styled(
            "No todos yet. Press a to add one.",
            Style::default().fg(theme.muted),
        )));
        frame.render_widget(Paragraph::new(text).block(block), area);
        return;
    }

    let items: Vec<ListItem> = app
        .todo_items
        .iter()
        .map(|item| {
            let checkbox = match item.status {
                crate::tools::TodoStatus::Pending => "[ ]",
                crate::tools::TodoStatus::InProgress => "[~]",
                crate::tools::TodoStatus::Completed => "[✓]",
                crate::tools::TodoStatus::Cancelled => "[✗]",
            };
            let style = match item.status {
                crate::tools::TodoStatus::Completed => {
                    Style::default().fg(theme.success).add_modifier(Modifier::DIM)
                },
                crate::tools::TodoStatus::Cancelled => {
                    Style::default().fg(theme.error).add_modifier(Modifier::DIM)
                },
                crate::tools::TodoStatus::InProgress => Style::default().fg(theme.primary),
                crate::tools::TodoStatus::Pending => Style::default().fg(theme.fg),
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", checkbox), style),
                Span::styled(&item.content, style),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list,
        area,
        &mut ratatui::widgets::ListState::default().with_selected(Some(app.todo_sel)),
    );
}
pub(in crate::tui::dialog) fn render_lsp_dialog(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let filtered: Vec<&crate::tools::lsp::LspDiagnostic> = if app.dialog_query.is_empty() {
        app.lsp_diagnostics.iter().collect()
    } else {
        let q = app.dialog_query.to_lowercase();
        app.lsp_diagnostics.iter().filter(|d| d.message.to_lowercase().contains(&q)).collect()
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(
            " LSP Diagnostics [{} {}] ",
            app.lsp_language, app.lsp_server
        ))
        .title_bottom(format!(
            " {} / {} | Type to filter... ",
            filtered.len(),
            app.lsp_diagnostics.len()
        ))
        .border_style(Style::default().fg(theme.primary));

    let items: Vec<ListItem> = filtered
        .iter()
        .map(|d| {
            let sev = d.severity.map(crate::tools::lsp::severity_name).unwrap_or("?");
            let style = match sev {
                "error" => Style::default().fg(theme.error),
                "warning" => Style::default().fg(theme.warning),
                "info" => Style::default().fg(theme.info),
                _ => Style::default().fg(theme.muted),
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:>6} ", sev), style),
                Span::styled(&d.message, Style::default().fg(theme.fg)),
            ]))
        })
        .collect();

    let list = List::new(items).block(block);
    frame.render_stateful_widget(
        list,
        area,
        &mut ratatui::widgets::ListState::default().with_selected(Some(app.lsp_scroll)),
    );
}
pub(in crate::tui::dialog) fn render_sop_dialog(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let filtered: Vec<&crate::bridge::SopInfo> = if app.sop_query.is_empty() {
        app.sop_sops.iter().collect()
    } else {
        let q = app.sop_query.to_lowercase();
        app.sop_sops.iter().filter(|s| s.sop_id.to_lowercase().contains(&q)).collect()
    };

    let items: Vec<ListItem> = if filtered.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "Press r to refresh / connect to bridge",
            Style::default().fg(theme.muted),
        )))]
    } else {
        filtered
            .iter()
            .map(|sop| {
                ListItem::new(Line::from(vec![
                    Span::styled(&sop.sop_id, Style::default().fg(theme.fg)),
                    Span::styled(
                        format!(" ({} nodes)", sop.node_count),
                        Style::default().fg(theme.muted),
                    ),
                ]))
            })
            .collect()
    };
    widgets::render_list(frame, area, items, app.sop_sel, " SOP List ".into(), &theme);
}
pub(in crate::tui::dialog) fn render_roadmap_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Project Roadmap & Strategic Proposals ")
        .border_style(Style::default().fg(theme.primary));

    let layout = Layout::vertical([
        Constraint::Percentage(60), // Roadmap Progress
        Constraint::Length(1),      // Separator
        Constraint::Percentage(40), // Strategic Proposals
    ])
    .split(area);

    // 1. 路线图进度区
    let roadmap_lines = if let Some(p) = &app.roadmap_projection {
        let mut lines = vec![Line::from(Span::styled(
            "── Current Progress ──",
            Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
        ))];
        lines.push(Line::from(Span::raw("")));
        lines.push(Line::from(Span::styled(p, Style::default().fg(theme.fg))));
        lines
    } else {
        vec![Line::from(Span::styled(
            "No roadmap data available. Press 'r' to fetch.",
            Style::default().fg(theme.muted),
        ))]
    };

    let roadmap_para = Paragraph::new(Text::from(roadmap_lines))
        .block(Block::default().borders(Borders::NONE))
        .wrap(Wrap { trim: false })
        .scroll((app.roadmap_scroll as u16, 0));
    frame.render_widget(roadmap_para, layout[0]);

    // 2. 分隔线
    frame.render_widget(
        Paragraph::new(
            "────────────────────────────────────────────────────────────────────────────────",
        )
        .style(Style::default().fg(theme.muted)),
        layout[1],
    );

    // 3. 战略提案区
    let proposal_lines = if let Some(b) = &app.roadmap_bottlenecks {
        let mut lines = vec![Line::from(Span::styled(
            "── Pending Strategic Proposals ──",
            Style::default().fg(theme.warning).add_modifier(Modifier::BOLD),
        ))];
        lines.push(Line::from(Span::raw("")));
        lines.push(Line::from(Span::styled(b, Style::default().fg(theme.fg))));
        lines.push(Line::from(Span::raw("")));
        lines.push(Line::from(Span::styled(
            "  [ Enter ] Approve selected proposal",
            Style::default().fg(theme.info),
        )));
        lines
    } else {
        vec![Line::from(Span::styled(
            "No pending strategic proposals.",
            Style::default().fg(theme.muted),
        ))]
    };

    let prop_para = Paragraph::new(Text::from(proposal_lines))
        .block(Block::default().borders(Borders::NONE))
        .wrap(Wrap { trim: false });
    frame.render_widget(prop_para, layout[2]);

    // 在布局外围渲染主块
    frame.render_widget(block, area);
}
