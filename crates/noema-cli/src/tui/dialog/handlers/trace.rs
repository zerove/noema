//! 追踪类对话框按键处理（执行追踪、认知决策链、认知摘要）与事件格式化。

use crossterm::event::KeyCode;

use crate::tui::App;

pub(crate) fn handle_cognitive_trace_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
            app.cog_trace_detail = None;
        },
        KeyCode::Up => {
            app.cog_trace_scroll = app.cog_trace_scroll.saturating_sub(1);
            app.cog_trace_detail = None;
        },
        KeyCode::Down => {
            app.cog_trace_scroll = app.cog_trace_scroll.saturating_add(1);
            app.cog_trace_detail = None;
        },
        KeyCode::PageUp => {
            app.cog_trace_scroll = app.cog_trace_scroll.saturating_sub(10);
            app.cog_trace_detail = None;
        },
        KeyCode::PageDown => {
            app.cog_trace_scroll = app.cog_trace_scroll.saturating_add(10);
            app.cog_trace_detail = None;
        },
        KeyCode::Home | KeyCode::Char('g') => {
            app.cog_trace_scroll = 0;
            app.cog_trace_detail = None;
        },
        KeyCode::End | KeyCode::Char('G') => {
            app.cog_trace_scroll = usize::MAX;
            app.cog_trace_detail = None;
        },
        KeyCode::Enter => {
            // 显示选中决策的完整详情（预测/实际/理由/指标）
            if app.cog_trace_detail.is_some() {
                app.cog_trace_detail = None;
            } else if let Some(row) = app.cog_trace.get(app.cog_trace_scroll) {
                app.cog_trace_detail = Some(format_cognitive_event(&row.event));
            }
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            // 重新拉取决策链
            app.fetch_cognitive_trace();
        },
        KeyCode::Char('h') | KeyCode::Char('H') => {
            // 切换热缓冲 ⇄ SQL 历史
            app.toggle_cog_trace_history();
        },
        _ => {},
    }
}

/// 将认知事件格式化为可读的详情文本（Enter 查看）。
pub(crate) fn format_cognitive_event(event: &noema_sop_model::ExecutionEvent) -> String {
    match event {
        noema_sop_model::ExecutionEvent::NodeStarted { node_name } => {
            format!("▶ Node started: {node_name}")
        }
        noema_sop_model::ExecutionEvent::NodeCompleted {
            node_name,
            output,
            fuel_consumed,
            duration_ms,
        } => {
            let out = serde_json::to_string_pretty(&output.0)
                .unwrap_or_else(|_| output.0.to_string());
            format!(
                "✔ Node completed: {node_name}\nfuel: {fuel_consumed} | duration: {duration_ms}ms\n\noutput:\n{out}"
            )
        }
        noema_sop_model::ExecutionEvent::NodeFailed {
            node_name,
            error,
            fuel_consumed,
            duration_ms,
        } => format!(
            "✖ Node failed: {node_name}\nerror: {error}\nfuel: {fuel_consumed} | duration: {duration_ms}ms"
        ),
        noema_sop_model::ExecutionEvent::ToolCall {
            tool_id,
            phase,
            duration_ms,
            success,
            error,
        } => {
            let mut out = format!("🔧 Tool {tool_id}: {phase}");
            if let Some(ms) = duration_ms {
                out.push_str(&format!("\nduration: {ms}ms"));
            }
            if let Some(ok) = success {
                out.push_str(&format!("\nsuccess: {ok}"));
            }
            if let Some(err) = error.as_deref() {
                out.push_str(&format!("\nerror: {err}"));
            }
            out
        },
        noema_sop_model::ExecutionEvent::TokenUsage {
            model,
            prompt_tokens,
            completion_tokens,
            total_tokens,
        } => format!(
            "🪙 Token usage ({})\nprompt: {prompt_tokens} | completion: {completion_tokens} | total: {total_tokens}",
            model.as_deref().unwrap_or("llm")
        ),
        noema_sop_model::ExecutionEvent::ExecutionComplete { result } => {
            format!("✓ Execution complete\nresult: {}", result.0)
        }
        noema_sop_model::ExecutionEvent::CognitivePlan { plan } => {
            format!(
                "🧠 Cognitive plan: {}\nsteps: {}",
                plan.goal,
                plan.steps.len()
            )
        }
        noema_sop_model::ExecutionEvent::CognitiveStep {
            step,
            message,
            metrics,
        } => {
            let mut out = format!("🧠 Step[{step}]: {message}");
            if let Some(m) = metrics {
                out.push_str(&format!(
                    "\niteration: {} | deviation: {:.2} | confidence: {:.2} | progress: {:.1}%",
                    m.iteration, m.deviation, m.confidence, m.progress * 100.0
                ));
                out.push_str(&format!(
                    "\nstability: {:.2} | info_gain: {:.2} | token_cost: {}",
                    m.stability, m.info_gain, m.token_cost
                ));
            }
            out
        }
        noema_sop_model::ExecutionEvent::MicroReflection {
            node_name,
            prediction,
            actual,
            decision,
            updates,
            reason,
        } => {
            let mut out = format!(
                "🔍 Micro-reflection @ {node_name}\nprediction: {prediction}\nactual: {actual}\ndecision: {decision}"
            );
            if let Some(ref r) = reason {
                out.push_str(&format!("\nreason: {r}"));
            }
            if let Some(ref ups) = updates {
                for (k, v) in ups {
                    out.push_str(&format!("\nupdate {k}: {v}"));
                }
            }
            out
        }
        noema_sop_model::ExecutionEvent::CognitiveComplete { report } => {
            format!("🎯 Cognitive loop complete\nreport:\n{report}")
        }
    }
}

pub(crate) fn handle_trace_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
            app.sop_trace_detail = None;
        },
        KeyCode::Up => {
            app.sop_trace_scroll = app.sop_trace_scroll.saturating_sub(1);
            app.sop_trace_detail = None;
        },
        KeyCode::Down => {
            app.sop_trace_scroll = app.sop_trace_scroll.saturating_add(1);
            app.sop_trace_detail = None;
        },
        KeyCode::PageUp => {
            app.sop_trace_scroll = app.sop_trace_scroll.saturating_sub(10);
            app.sop_trace_detail = None;
        },
        KeyCode::PageDown => {
            app.sop_trace_scroll = app.sop_trace_scroll.saturating_add(10);
            app.sop_trace_detail = None;
        },
        KeyCode::Home | KeyCode::Char('g') => {
            app.sop_trace_scroll = 0;
            app.sop_trace_detail = None;
        },
        KeyCode::End | KeyCode::Char('G') => {
            app.sop_trace_scroll = usize::MAX;
            app.sop_trace_detail = None;
        },
        KeyCode::Enter => {
            // 显示选中轨迹行的输出
            if app.sop_trace_detail.is_some() {
                app.sop_trace_detail = None;
            } else if let Some(ev) = app.sop_trace.get(app.sop_trace_scroll) {
                app.sop_trace_detail = ev.output.clone();
            }
        },
        _ => {},
    }
}

pub(crate) fn handle_cognitive_summary_key(code: KeyCode, app: &mut App) {
    match code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('Q') => {
            app.dialog = None;
        },
        KeyCode::Char('r') | KeyCode::Char('R') => {
            // 重新拉取健康摘要
            app.fetch_cognitive_summary();
        },
        _ => {},
    }
}
