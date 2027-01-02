//! 对话框渲染用纯辅助函数（时间格式化、事件摘要、截断、预算摘要）。

use ratatui::style::Style;

use crate::tui::theme::Theme;

/// 把 Unix 毫秒时间戳格式化为 `MM-DD HH:MM:SS`（UTC）。
///
/// 越界或格式化失败时回退到原始毫秒数字，不 panic。用
/// `BrokenDownTime::to_string`（返回 `Result`）而不是 `Timestamp::strftime`
/// 的 `Display`——后者在 `to_string()` 里遇到格式串错误会 panic。
pub(super) fn format_unix_millis(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .ok()
        .and_then(|ts| {
            jiff::fmt::strtime::BrokenDownTime::from(ts).to_string("%m-%d %H:%M:%S").ok()
        })
        .unwrap_or_else(|| format!("{ms}ms"))
}

/// 将认知事件归结为 (标签, 摘要, 标签样式)，供表格单行显示。
pub(super) fn cognitive_event_summary(
    event: &noema_sop_model::ExecutionEvent,
    theme: &Theme,
) -> (String, String, Style) {
    use noema_sop_model::ExecutionEvent;
    match event {
        ExecutionEvent::NodeStarted { node_name } => (
            "START".into(),
            format!("Node started: {node_name}"),
            Style::default().fg(theme.primary),
        ),
        ExecutionEvent::NodeCompleted { node_name, .. } => (
            "DONE".into(),
            format!("Node completed: {node_name}"),
            Style::default().fg(theme.success),
        ),
        ExecutionEvent::NodeFailed { node_name, .. } => (
            "FAIL".into(),
            format!("Node failed: {node_name}"),
            Style::default().fg(theme.error),
        ),
        ExecutionEvent::ToolCall {
            tool_id,
            phase,
            duration_ms,
            success,
            error,
        } => {
            let style = match success {
                Some(false) => theme.error,
                Some(true) => theme.success,
                None => theme.secondary,
            };
            let mut summary = format!("Tool {tool_id}: {phase}");
            if let Some(ms) = duration_ms {
                summary.push_str(&format!(" ({ms}ms)"));
            }
            if let Some(err) = error.as_deref() {
                summary.push_str(&format!(" — {err}"));
            }
            ("TOOL".into(), summary, Style::default().fg(style))
        },
        ExecutionEvent::TokenUsage {
            model,
            prompt_tokens,
            completion_tokens,
            total_tokens,
        } => (
            "TOKENS".into(),
            format!(
                "{}: prompt {prompt_tokens} + completion {completion_tokens} = {total_tokens}",
                model.as_deref().unwrap_or("llm")
            ),
            Style::default().fg(theme.secondary),
        ),
        ExecutionEvent::ExecutionComplete { .. } => (
            "EXEC".into(),
            "Execution complete".into(),
            Style::default().fg(theme.success),
        ),
        ExecutionEvent::CognitivePlan { plan } => (
            "PLAN".into(),
            format!(
                "Cognitive plan for '{}' ({} steps)",
                plan.goal,
                plan.steps.len()
            ),
            Style::default().fg(theme.primary),
        ),
        ExecutionEvent::CognitiveStep {
            step,
            message,
            metrics,
        } => {
            let metrics_txt = metrics.as_ref().map_or_else(String::new, |m| {
                format!(" | dev {:.2} | conf {:.2}", m.deviation, m.confidence)
            });
            (
                "STEP".into(),
                format!("[{step}] {message}{metrics_txt}"),
                Style::default().fg(theme.secondary),
            )
        },
        ExecutionEvent::MicroReflection {
            node_name,
            prediction,
            actual,
            decision,
            ..
        } => {
            let delta = if prediction == actual {
                "match"
            } else {
                "drift"
            };
            let decision_style = if decision.contains("reject") {
                theme.error
            } else if delta == "drift" {
                theme.warning
            } else {
                theme.success
            };
            (
                "REFLECT".into(),
                format!(
                    "{node_name}: {delta} | {} -> {} | {}",
                    truncate(prediction, 24),
                    truncate(actual, 24),
                    decision,
                ),
                Style::default().fg(decision_style),
            )
        },
        ExecutionEvent::CognitiveComplete { .. } => (
            "DONE".into(),
            "Cognitive loop converged".into(),
            Style::default().fg(theme.success),
        ),
    }
}

/// 截断过长的文本，保留尾部省略号。
pub(super) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

pub(super) fn format_token_budget_summary(v: &serde_json::Value) -> String {
    let usage = v.get("usage").and_then(|n| n.as_u64()).unwrap_or(0);
    let cap = v.get("cap").and_then(|n| n.as_u64());
    let exhausted = v.get("exhausted").and_then(|b| b.as_bool()).unwrap_or(false);
    let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("unknown");
    match cap {
        Some(c) if c > 0 => {
            let remaining = c.saturating_sub(usage);
            let pct = (usage as f64) * 100.0 / (c as f64);
            format!(
                "Token budget: {status} usage={usage}/{c} ({pct:.1}%) remaining={remaining}{}",
                if exhausted { " [exhausted]" } else { "" }
            )
        },
        Some(_) => format!(
            "Token budget: {status} usage={usage}/0{}",
            if exhausted { " [exhausted]" } else { "" }
        ),
        None => format!(
            "Token budget: {status} usage={usage} cap=unbounded{}",
            if exhausted { " [exhausted]" } else { "" }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::format_token_budget_summary;
    use serde_json::json;

    #[test]
    fn token_budget_summary_formats_bounded_usage() {
        let v = json!({"status":"ok","usage":1200,"cap":2000,"exhausted":false});
        let s = format_token_budget_summary(&v);
        assert!(s.contains("usage=1200/2000"));
        assert!(s.contains("remaining=800"));
        assert!(s.contains("60.0%"));
        assert!(!s.contains("exhausted"));
    }

    #[test]
    fn token_budget_summary_formats_unbounded() {
        let v = json!({"status":"ok","usage":50,"cap":null,"exhausted":false});
        let s = format_token_budget_summary(&v);
        assert!(s.contains("usage=50"));
        assert!(s.contains("cap=unbounded"));
    }

    #[test]
    fn token_budget_summary_marks_exhausted() {
        let v = json!({"status":"degraded","usage":2000,"cap":2000,"exhausted":true});
        let s = format_token_budget_summary(&v);
        assert!(s.contains("[exhausted]"));
        assert!(s.contains("remaining=0"));
    }
}
