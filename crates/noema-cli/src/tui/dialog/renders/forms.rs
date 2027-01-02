//! 表单/确认类对话框渲染（确认、技能市场、重命名、工具审批）。

use super::prelude::*;

pub(in crate::tui::dialog) fn render_confirm_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
    target: super::super::ConfirmTarget,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Confirm ")
        .border_style(Style::default().fg(theme.warning));

    let question = match target {
        super::super::ConfirmTarget::Session => "Delete this session?",
        super::super::ConfirmTarget::Todo => "Delete this todo?",
        super::super::ConfirmTarget::Workspace => "Delete this workspace?",
    };

    let text = Text::from(vec![
        Line::from(Span::styled(question, Style::default().fg(theme.fg))),
        Line::from(""),
        Line::from(Span::styled(
            "Press y to confirm, n or Esc to cancel",
            Style::default().fg(theme.muted),
        )),
    ]);

    let para = Paragraph::new(text).block(block);
    frame.render_widget(para, area);
}
pub(in crate::tui::dialog) fn render_skill_market_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Skill Market ")
        .title_bottom(
            " r: refresh available | i: refresh installed | Enter: install/uninstall | Esc: close "
                .to_string(),
        )
        .border_style(Style::default().fg(theme.primary));

    let layout = Layout::vertical([
        Constraint::Length(1),      // Status
        Constraint::Percentage(50), // Available
        Constraint::Length(1),      // Separator
        Constraint::Percentage(49), // Installed
    ])
    .split(area);

    // 1. 状态
    let sp = app.dashboard_sp_stats;
    let sp_summary = if sp.self_programmed == 0 {
        String::new()
    } else {
        match sp.average_quality {
            Some(q) => format!(
                " | self-programmed: {} (avg quality {q}%)",
                sp.self_programmed
            ),
            None => format!(" | self-programmed: {}", sp.self_programmed),
        }
    };
    let status_text = Text::from(Line::from(Span::styled(
        format!(" Status: {} {sp_summary}", app.skill_market_status),
        Style::default().fg(theme.info),
    )));
    frame.render_widget(
        Paragraph::new(status_text).block(Block::default().borders(Borders::NONE)),
        layout[0],
    );

    // 2. 可用技能
    let available_items: Vec<ListItem> = app
        .skill_market_available
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let is_sel = i == app.skill_market_sel;
            let style = if is_sel {
                Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED)
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!(" [+] {} ", s.name),
                    style.add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" v{} by {} ", s.version, s.author),
                    Style::default().fg(theme.muted),
                ),
                Span::styled(format!("\n  {}", s.description), style),
            ]))
        })
        .collect();

    let avail_block = Block::default().borders(Borders::NONE).title(" Available Skills ");
    let avail_list = List::new(available_items).block(avail_block);
    frame.render_stateful_widget(
        avail_list,
        layout[1],
        &mut ratatui::widgets::ListState::default().with_selected(Some(app.skill_market_sel)),
    );

    // 3. 分隔线
    frame.render_widget(
        Paragraph::new(
            "────────────────────────────────────────────────────────────────────────────────",
        )
        .style(Style::default().fg(theme.muted)),
        layout[2],
    );

    // 4. 已安装技能
    let installed_offset = app.skill_market_available.len();
    let installed_items: Vec<ListItem> = app
        .skill_market_installed
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let is_sel = (i + installed_offset) == app.skill_market_sel;
            let style = if is_sel {
                Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED)
            } else {
                Style::default().fg(theme.fg)
            };
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!(" [-] {} ", s.name),
                    style.add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" v{} by {} ", s.version, s.author),
                    Style::default().fg(theme.muted),
                ),
                Span::styled(
                    crate::tui::widgets::self_programmed_badge(s),
                    Style::default().fg(theme.success),
                ),
                Span::styled(format!("\n  {}", s.description), style),
            ]))
        })
        .collect();

    let inst_block = Block::default().borders(Borders::NONE).title(" Installed Skills ");
    let inst_list = List::new(installed_items).block(inst_block);
    frame.render_stateful_widget(
        inst_list,
        layout[3],
        &mut ratatui::widgets::ListState::default()
            .with_selected(Some(app.skill_market_sel.saturating_sub(installed_offset))),
    );

    frame.render_widget(block, area);
}
pub(in crate::tui::dialog) fn render_rename_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
    name: &str,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Rename Session ")
        .border_style(Style::default().fg(theme.primary));
    let [_, inner, _] = Layout::vertical([
        Constraint::Percentage(50),
        Constraint::Length(3),
        Constraint::Percentage(50),
    ])
    .areas(area);

    let display = if name.is_empty() {
        " (empty — cancels) "
    } else {
        name
    };
    let input = Paragraph::new(Line::from(Span::styled(
        format!(" {} ", display),
        Style::default().fg(theme.fg),
    )))
    .block(
        Block::default().borders(Borders::ALL).border_style(Style::default().fg(theme.secondary)),
    );
    let hint = Paragraph::new(Line::from(Span::styled(
        " Enter to confirm | Esc to cancel ",
        Style::default().fg(theme.muted),
    )));

    let layout = Layout::vertical([Constraint::Length(3), Constraint::Length(1)]).split(inner);
    frame.render_widget(block, area);
    frame.render_widget(input, layout[0]);
    frame.render_widget(hint, layout[1]);
}
pub(in crate::tui::dialog) fn render_tool_approval_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Approval Required ")
        .border_style(Style::default().fg(theme.warning));

    let (tool, detail) = match &app.pending_tool_approval {
        Some(request) => (request.tool.clone(), request.detail.clone()),
        None => (String::new(), String::new()),
    };

    let mut lines = vec![Line::from(Span::styled(
        format!("  Tool: {tool}"),
        Style::default().fg(theme.primary),
    ))];
    if !detail.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("  {detail}"),
            Style::default().fg(theme.fg),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  y = approve    n = deny    Esc = deny",
        Style::default().fg(theme.muted),
    )));

    let para = Paragraph::new(Text::from(lines)).block(block).wrap(Wrap { trim: false });
    frame.render_widget(para, area);
}
