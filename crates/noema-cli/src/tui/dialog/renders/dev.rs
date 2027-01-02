//! 开发代理对话框渲染。

use super::prelude::*;

pub(in crate::tui::dialog) fn render_dev_dialog(frame: &mut ratatui::Frame, area: Rect, app: &App) {
    let theme = app.theme();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Dev Agent ")
        .border_style(Style::default().fg(theme.primary));

    let focus_style = |focused: bool| {
        if focused {
            Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED)
        } else {
            Style::default().fg(theme.fg)
        }
    };

    // 报告可用时显示
    if let Some(report) = &app.dev_report {
        let lines: Vec<Line> = report
            .lines()
            .map(|l| {
                let style = if l.starts_with("✅") || l.starts_with("✔") {
                    Style::default().fg(theme.success)
                } else if l.starts_with("❌") || l.starts_with("⚠") {
                    Style::default().fg(theme.error)
                } else {
                    Style::default().fg(theme.fg)
                };
                Line::from(Span::styled(l.to_string(), style))
            })
            .collect();

        let para = Paragraph::new(Text::from(lines)).block(block).wrap(Wrap { trim: false });
        frame.render_widget(para, area);
        return;
    }

    // 显示运行状态（T2.1 MVP：审批卡片 + 工具调用流式卡片 + 中断/恢复提示）
    if app.dev_status == "running" {
        let mut lines = vec![
            Line::from(Span::styled(
                "  Running developer agent...",
                Style::default().fg(theme.primary),
            )),
            Line::from(Span::styled(
                "  This may take a few minutes.",
                Style::default().fg(theme.muted),
            )),
            Line::from(""),
        ];

        // 待审批的工具调用（T2.1 MVP）
        if let Some(tool_id) = &app.dev_ask {
            lines.push(Line::from(Span::styled(
                format!("  ⚠ Approval required: {tool_id}"),
                Style::default().fg(theme.warning),
            )));
            lines.push(Line::from(Span::styled(
                "    y = approve   n = deny   Esc = deny and interrupt",
                Style::default().fg(theme.muted),
            )));
            lines.push(Line::from(""));
        }

        // 工具调用流式卡片（最近若干条）
        let recent: Vec<&crate::tui::app::StreamEvent> =
            app.stream_events.iter().rev().take(8).collect();
        if !recent.is_empty() {
            lines.push(Line::from(Span::styled(
                "  Recent events:",
                Style::default().fg(theme.muted),
            )));
            for ev in recent.iter().rev() {
                lines.push(Line::from(Span::styled(
                    format!("    {} {}", ev.source, ev.message),
                    Style::default().fg(theme.fg),
                )));
            }
            lines.push(Line::from(""));
        }

        lines.push(Line::from(Span::styled(
            "  Press Esc to interrupt (resume available afterwards)",
            Style::default().fg(theme.muted),
        )));
        let para = Paragraph::new(Text::from(lines)).block(block);
        frame.render_widget(para, area);
        return;
    }

    // 显示输入表单
    let mut lines = Vec::new();

    // 目标
    let goal_label = Span::styled("Goal:", focus_style(app.dev_focus == DevFocus::Goal));
    let goal_val = if app.dev_goal.is_empty() {
        Span::styled(" <type your dev goal>", Style::default().fg(theme.muted))
    } else {
        Span::styled(&app.dev_goal, Style::default().fg(theme.fg))
    };
    lines.push(Line::from(vec![goal_label, goal_val]));
    lines.push(Line::from(""));

    // 上下文
    let ctx_label = Span::styled("Context:", focus_style(app.dev_focus == DevFocus::Context));
    let ctx_val = if app.dev_context.is_empty() {
        Span::styled(
            " <optional project context>",
            Style::default().fg(theme.muted),
        )
    } else {
        Span::styled(&app.dev_context, Style::default().fg(theme.fg))
    };
    lines.push(Line::from(vec![ctx_label, ctx_val]));
    lines.push(Line::from(""));

    // 客观验收闸门（同 CLI --verify-cmd / --verify-fix-attempts；空则模型自评）
    let verify_label = Span::styled(
        "VerifyCmd:",
        focus_style(app.dev_focus == DevFocus::VerifyCmd),
    );
    let verify_val = if app.dev_verify_cmd.trim().is_empty() {
        Span::styled(
            " <optional objective gate cmd, e.g. cargo test -q>",
            Style::default().fg(theme.muted),
        )
    } else {
        Span::styled(&app.dev_verify_cmd, Style::default().fg(theme.fg))
    };
    lines.push(Line::from(vec![verify_label, verify_val]));
    lines.push(Line::from(""));

    let fix_label = Span::styled(
        "FixAttempts:",
        focus_style(app.dev_focus == DevFocus::VerifyFixAttempts),
    );
    let fix_val = if app.dev_verify_fix_attempts.trim().is_empty() {
        Span::styled(" <default 2>", Style::default().fg(theme.muted))
    } else {
        Span::styled(&app.dev_verify_fix_attempts, Style::default().fg(theme.fg))
    };
    lines.push(Line::from(vec![fix_label, fix_val]));
    lines.push(Line::from(""));

    // 并行
    let par_checked = if app.dev_parallel { "[x]" } else { "[ ]" };
    let par_label = Span::styled(
        format!("Parallel: {par_checked}  (run steps concurrently, max 4)"),
        focus_style(app.dev_focus == DevFocus::Parallel),
    );
    lines.push(Line::from(par_label));
    lines.push(Line::from(""));

    // 恢复
    let res_checked = if app.dev_resume { "[x]" } else { "[ ]" };
    let res_label = Span::styled(
        format!("Resume: {res_checked}  (skip completed steps from checkpoint)"),
        focus_style(app.dev_focus == DevFocus::Resume),
    );
    lines.push(Line::from(res_label));
    lines.push(Line::from(""));

    // 运行按钮
    let run_style = if app.dev_focus == DevFocus::Run {
        Style::default().fg(theme.secondary).add_modifier(Modifier::REVERSED)
    } else {
        Style::default().fg(theme.success)
    };
    lines.push(Line::from(Span::styled(" [ Run Dev Agent ] ", run_style)));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        " Tab/Shift+Tab: navigate  Enter: run/toggle  Space: toggle/text  Esc: close",
        Style::default().fg(theme.muted),
    )));

    let para = Paragraph::new(Text::from(lines)).block(block);
    frame.render_widget(para, area);
}
