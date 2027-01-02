//! 帮助对话框渲染。

use super::prelude::*;

pub(in crate::tui::dialog) fn render_help_dialog(
    frame: &mut ratatui::Frame,
    area: Rect,
    app: &App,
) {
    let theme = app.theme();

    let lines = vec![
        Line::from(Span::styled(
            "  Navigation",
            Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("  Ctrl+K     ", Style::default().fg(theme.secondary)),
            Span::styled("Command palette", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+L     ", Style::default().fg(theme.secondary)),
            Span::styled("Session list", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+H     ", Style::default().fg(theme.secondary)),
            Span::styled("Go home", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+X h   ", Style::default().fg(theme.secondary)),
            Span::styled("Help (leader then h)", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+X p   ", Style::default().fg(theme.secondary)),
            Span::styled("Palette (leader then p)", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+Q     ", Style::default().fg(theme.secondary)),
            Span::styled("Exit (twice to confirm)", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Tab        ", Style::default().fg(theme.secondary)),
            Span::styled("Toggle all thought blocks", Style::default().fg(theme.fg)),
        ]),
        Line::from(Span::raw("")),
        Line::from(Span::styled(
            "  Session Input",
            Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("  Enter      ", Style::default().fg(theme.secondary)),
            Span::styled("Send message", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Esc        ", Style::default().fg(theme.secondary)),
            Span::styled("Cancel/back", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  ↑ ↓       ", Style::default().fg(theme.secondary)),
            Span::styled("Cycle input history", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  ← →       ", Style::default().fg(theme.secondary)),
            Span::styled("Move cursor", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Home/End   ", Style::default().fg(theme.secondary)),
            Span::styled("Cursor start/end", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+A/E   ", Style::default().fg(theme.secondary)),
            Span::styled("Start/end of line", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+U     ", Style::default().fg(theme.secondary)),
            Span::styled("Clear line", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+W     ", Style::default().fg(theme.secondary)),
            Span::styled("Delete word backward", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+K     ", Style::default().fg(theme.secondary)),
            Span::styled("Delete to end of line", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Backspace  ", Style::default().fg(theme.secondary)),
            Span::styled("Delete before cursor", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Delete     ", Style::default().fg(theme.secondary)),
            Span::styled("Delete at cursor", Style::default().fg(theme.fg)),
        ]),
        Line::from(Span::raw("")),
        Line::from(Span::styled(
            "  Slash Commands (in input)",
            Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("  /help      ", Style::default().fg(theme.secondary)),
            Span::styled("Open this help", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  /dev       ", Style::default().fg(theme.secondary)),
            Span::styled("Open dev dialog", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  /home      ", Style::default().fg(theme.secondary)),
            Span::styled("Go to home", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  /sessions  ", Style::default().fg(theme.secondary)),
            Span::styled("Go to sessions", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  /clear     ", Style::default().fg(theme.secondary)),
            Span::styled("Clear input", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  /new       ", Style::default().fg(theme.secondary)),
            Span::styled("Create new session", Style::default().fg(theme.fg)),
        ]),
        Line::from(Span::raw("")),
        Line::from(Span::styled(
            "  Session History",
            Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("  ↑ ↓       ", Style::default().fg(theme.secondary)),
            Span::styled("Scroll messages", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  PgUp/PgDn  ", Style::default().fg(theme.secondary)),
            Span::styled("Scroll 10 lines", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  g / G      ", Style::default().fg(theme.secondary)),
            Span::styled("Top / bottom", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  t          ", Style::default().fg(theme.secondary)),
            Span::styled("Toggle last thought block", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+F     ", Style::default().fg(theme.secondary)),
            Span::styled("Search messages", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  y          ", Style::default().fg(theme.secondary)),
            Span::styled("Copy last assistant reply", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  Y          ", Style::default().fg(theme.secondary)),
            Span::styled("Copy selected message", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  C          ", Style::default().fg(theme.secondary)),
            Span::styled("Copy all messages", Style::default().fg(theme.fg)),
        ]),
        Line::from(Span::raw("")),
        Line::from(Span::styled(
            "  Session List",
            Style::default().fg(theme.primary).add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![
            Span::styled("  r          ", Style::default().fg(theme.secondary)),
            Span::styled("Refresh", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  d / Del    ", Style::default().fg(theme.secondary)),
            Span::styled("Delete session", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  R          ", Style::default().fg(theme.secondary)),
            Span::styled("Rename session", Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("  c          ", Style::default().fg(theme.secondary)),
            Span::styled("Create new session", Style::default().fg(theme.fg)),
        ]),
        Line::from(Span::raw("")),
        Line::from(Span::styled(
            "Pro tip: Type / in session input for slash commands",
            Style::default().fg(theme.info),
        )),
    ];

    let line_count = lines.len() as u16;
    let visible_height = area.height.saturating_sub(2);
    let max_scroll = line_count.saturating_sub(visible_height);
    let scroll = app.help_scroll.min(max_scroll as usize);

    let title_bottom = if max_scroll > 0 {
        format!(
            " ↑↓/scroll: {} | Esc/q to close ",
            widgets::scroll_pct(scroll, max_scroll as usize)
        )
    } else {
        " Esc/q to close ".into()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Help ")
        .title_bottom(title_bottom)
        .border_style(Style::default().fg(theme.primary));

    let para = Paragraph::new(Text::from(lines)).block(block).scroll((scroll as u16, 0));
    frame.render_widget(para, area);
}
