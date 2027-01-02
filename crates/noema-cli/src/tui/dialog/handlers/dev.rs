//! 自主开发代理对话框按键处理。

use crossterm::event::{KeyCode, KeyEvent};

use crate::tui::background::spawn_dev_agent;
use crate::tui::{App, DevFocus, LogEntry, ToastKind};

pub(crate) fn handle_dev_key(key: KeyEvent, app: &mut App) {
    let code = key.code;
    // 若报告可用，任意键关闭它（用户可按 Esc 关闭）
    if app.dev_report.is_some() {
        match code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
                app.dialog = None;
                app.dev_report = None;
                app.dev_status = "idle".into();
            },
            _ => {},
        }
        return;
    }

    // 待审批的工具调用：y 放行 / n 拒绝 / Esc 拒绝并中断（T2.1 MVP）
    if app.dev_ask.is_some() {
        match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                app.dev_answer(true);
                app.add_log(LogEntry::Success("Dev tool call approved".into()));
            },
            KeyCode::Char('n') | KeyCode::Char('N') => {
                app.dev_answer(false);
                app.add_log(LogEntry::Warn("Dev tool call denied".into()));
            },
            KeyCode::Esc => {
                app.dev_answer(false);
                app.dev_interrupt();
                app.add_log(LogEntry::Warn(
                    "Dev tool call denied and run interrupted".into(),
                ));
            },
            _ => {},
        }
        return;
    }

    // 运行中时，Esc 中断（状态置空闲并切到恢复入口）
    if app.dev_status == "running" {
        if code == KeyCode::Esc {
            app.dev_interrupt();
        }
        return;
    }

    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
            app.dev_goal.clear();
            app.dev_context.clear();
            app.dev_parallel = false;
            app.dev_resume = false;
            app.dev_report = None;
            app.dev_status = "idle".into();
            app.dev_focus = DevFocus::Goal;
        },
        KeyCode::Tab => {
            app.dev_focus = match app.dev_focus {
                DevFocus::Goal => DevFocus::Context,
                DevFocus::Context => DevFocus::VerifyCmd,
                DevFocus::VerifyCmd => DevFocus::VerifyFixAttempts,
                DevFocus::VerifyFixAttempts => DevFocus::Parallel,
                DevFocus::Parallel => DevFocus::Resume,
                DevFocus::Resume => DevFocus::Run,
                DevFocus::Run => DevFocus::Goal,
            };
        },
        KeyCode::BackTab => {
            app.dev_focus = match app.dev_focus {
                DevFocus::Goal => DevFocus::Run,
                DevFocus::Context => DevFocus::Goal,
                DevFocus::VerifyCmd => DevFocus::Context,
                DevFocus::VerifyFixAttempts => DevFocus::VerifyCmd,
                DevFocus::Parallel => DevFocus::VerifyFixAttempts,
                DevFocus::Resume => DevFocus::Parallel,
                DevFocus::Run => DevFocus::Resume,
            };
        },
        KeyCode::Enter => {
            if app.dev_focus == DevFocus::Run {
                let goal = app.dev_goal.trim().to_string();
                if goal.is_empty() {
                    app.add_log(LogEntry::Warn("Dev goal cannot be empty".into()));
                    return;
                }
                app.dev_status = "running".into();
                app.add_toast(ToastKind::Info, format!("Dev agent started: {goal}"));
                let context = app.dev_context.clone();
                let parallel = app.dev_parallel;
                let resume = app.dev_resume;
                let verify_cmd = {
                    let v = app.dev_verify_cmd.trim().to_string();
                    if v.is_empty() {
                        None
                    } else {
                        Some(v)
                    }
                };
                let verify_fix_attempts = {
                    let parsed =
                        app.dev_verify_fix_attempts.trim().parse::<usize>().ok().filter(|&n| n > 0);
                    if verify_cmd.is_some() {
                        Some(parsed.unwrap_or(2))
                    } else {
                        parsed
                    }
                };
                if app.pending_dev.is_none() {
                    let mut config = if let Ok(p) = std::env::var("NOEMA_CONFIG") {
                        noema_config::Config::from_file(&p).unwrap_or_default()
                    } else {
                        noema_config::Config::default()
                    };
                    config.apply_env_overrides();
                    app.pending_dev = Some(spawn_dev_agent(
                        config,
                        goal,
                        context,
                        parallel,
                        resume,
                        verify_cmd,
                        verify_fix_attempts,
                        app.data_dir.clone(),
                    ));
                }
            }
        },
        KeyCode::Backspace => match app.dev_focus {
            DevFocus::Goal => {
                app.dev_goal.pop();
            },
            DevFocus::Context => {
                app.dev_context.pop();
            },
            DevFocus::VerifyCmd => {
                app.dev_verify_cmd.pop();
            },
            DevFocus::VerifyFixAttempts => {
                app.dev_verify_fix_attempts.pop();
            },
            _ => {},
        },
        KeyCode::Char(' ') => match app.dev_focus {
            DevFocus::Parallel => app.dev_parallel = !app.dev_parallel,
            DevFocus::Resume => app.dev_resume = !app.dev_resume,
            DevFocus::Goal => app.dev_goal.push(' '),
            DevFocus::Context => app.dev_context.push(' '),
            DevFocus::VerifyCmd => app.dev_verify_cmd.push(' '),
            DevFocus::VerifyFixAttempts => {}, // 次数不含空格
            DevFocus::Run => {},
        },
        KeyCode::Char(c) => match app.dev_focus {
            DevFocus::Goal => app.dev_goal.push(c),
            DevFocus::Context => app.dev_context.push(c),
            DevFocus::VerifyCmd => app.dev_verify_cmd.push(c),
            DevFocus::VerifyFixAttempts if c.is_ascii_digit() => {
                app.dev_verify_fix_attempts.push(c);
            },
            _ => {},
        },
        _ => {},
    }
}
