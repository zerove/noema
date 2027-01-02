//! 客观闸门、报告构建与格式化辅助。

use crate::types::{
    DevAction, DevOverallStatus, DevStep, DevelopmentReport, FinalVerification, StepResult,
    StepStatus,
};

use super::parsing::gate_test_context;

/// Map a dev step action to the external tool id it corresponds to (MVP).
///
/// 每个动作都有对应工具 id —— 审批闸按 id 判定，`None` 会让动作**整个跳过**
/// 审批（deny 规则拦不住）。`ComplexChange` 做的是批量文件编辑，映射到
/// `builtin:file_edit`。
pub(crate) fn dev_tool_id(action: &DevAction) -> Option<&'static str> {
    match action {
        DevAction::RunCommand { .. } => Some("builtin:bash_exec"),
        DevAction::CreateFile { .. } => Some("builtin:file_write"),
        DevAction::EditFile { .. } => Some("builtin:file_edit"),
        DevAction::ReadFile { .. } => Some("builtin:file_read"),
        // ComplexChange 实际做的是「批量文件编辑」，映射到 file_edit。
        // 此前返回 None → **整个审批闸被跳过**：deny 规则拦不住它。
        // 映射后它与普通编辑走同一套规则（默认 allow，deny 规则可拦）。
        DevAction::ComplexChange { .. } => Some("builtin:file_edit"),
    }
}

/// Human-readable denial message for an action denied by the user (T2.1 MVP).
pub(super) fn dev_denied_message(action: &DevAction) -> String {
    dev_tool_id(action)
        .map(|tool_id| format!("denied by user: {tool_id}"))
        .unwrap_or_else(|| "denied by user: unknown action".to_string())
}

/// 按字符截断（避免在多字节 UTF-8 边界上 panic）。
pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push_str("\n...[truncated]");
    out
}

/// 收集工作区相对 HEAD 的改动（若在 git 仓库内），供闸门修复参考。
///
/// 实测失败模式：3B 模型把 `pub fn` 改成私有函数触发 `dead_code`，修复环节
/// 只看当前文件，看不到自己引入的回归，于是一遍遍输出同样的私有版本。
/// diff 让它看到「这一步改了什么」，才有机会撤销回归。
pub(super) fn gate_change_diff() -> String {
    let out = noema_tools_core::process::run_command_blocking(
        "git",
        ["diff", "--no-color", "--", "."],
        noema_tools_core::process::CommandOpts::default(),
    );
    match out {
        Ok(o) if o.exit_code == 0 && !o.stdout.trim().is_empty() => {
            format!(
                "Changes made so far (git diff):\n{}\n",
                truncate_chars(&o.stdout, 3000)
            )
        },
        _ => String::new(),
    }
}

/// 工作区里已改动或新增的文件（`git status --porcelain`）。
///
/// 修复环节最常重写的就是这些文件；若不把它们的**当前内容**给模型，弱模型
/// 会凭记忆「重建」整份文件并丢掉不相关的代码。实测：3B 模型重写 `src/lib.rs`
/// 时丢掉 `format_sum`，闸门因此永远无法通过。
fn changed_paths() -> Vec<String> {
    let out = noema_tools_core::process::run_command_blocking(
        "git",
        ["status", "--porcelain", "--", "."],
        noema_tools_core::process::CommandOpts::default(),
    );
    let Ok(out) = out else {
        return Vec::new();
    };
    if out.exit_code != 0 {
        return Vec::new();
    }

    let mut paths = Vec::new();
    for line in out.stdout.lines() {
        // porcelain 格式：`XY path` 或 `XY old -> new`
        let Some(raw) = line.get(3..) else { continue };
        let path = raw.rsplit(" -> ").next().unwrap_or(raw).trim().trim_matches('"');
        if !(path.ends_with(".rs") || path.ends_with(".toml")) {
            continue;
        }
        if !std::path::Path::new(path).is_file() {
            continue;
        }
        if !paths.iter().any(|p| p == path) {
            paths.push(path.to_string());
        }
    }
    paths
}

/// 从（clippy/rustc 的）验证输出里提取被点名的源文件并读回内容。
///
/// 弱模型在修复环节没有工具可用，只能靠 prompt 里的上下文；只给错误行不够，
/// 它需要看到 `old_string` 要匹配的真实文本。这里按 `--> src/lib.rs:2:8`
/// 之类的形式收集路径（也接受裸路径），再补上工作区已改动/新增的文件
/// （重写这些文件时同样需要看到当前内容），合计最多 4 个文件。
pub(crate) fn gate_file_context(output: &str) -> String {
    let mut paths: Vec<String> = Vec::new();
    for token in output.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| {
            !c.is_alphanumeric() && c != '/' && c != '.' && c != '_' && c != '-'
        });
        let path = cleaned.split(':').next().unwrap_or(cleaned);
        if !(path.ends_with(".rs") || path.ends_with(".toml")) {
            continue;
        }
        if !std::path::Path::new(path).is_file() {
            continue;
        }
        if paths.iter().any(|p| p == path) {
            continue;
        }
        paths.push(path.to_string());
        if paths.len() >= 3 {
            break;
        }
    }
    for path in changed_paths() {
        if paths.len() >= 4 {
            break;
        }
        if !paths.iter().any(|p| p == &path) {
            paths.push(path);
        }
    }

    if paths.is_empty() {
        return String::new();
    }

    let mut ctx = String::from(
        "Current file contents (preserve unrelated code; old_string must match exactly):\n",
    );
    for p in &paths {
        if let Ok(content) = std::fs::read_to_string(p) {
            ctx.push_str(&format!(
                "--- {p} ---\n{}\n",
                truncate_chars(&content, 3000)
            ));
        }
    }
    ctx.push_str(&gate_test_context());
    ctx
}

pub(super) fn track_artifact(step: &DevStep, artifacts: &mut Vec<String>) {
    if let DevAction::CreateFile { path, .. } = &step.action {
        artifacts.push(path.clone());
    } else if let DevAction::EditFile { path, .. } = &step.action {
        artifacts.push(path.clone());
    }
}

pub(super) fn build_report(
    goal: &str,
    step_results: Vec<StepResult>,
    artifacts: Vec<String>,
    final_verification: Option<FinalVerification>,
) -> DevelopmentReport {
    let completed = step_results.iter().filter(|r| r.status == StepStatus::Success).count();
    let total = step_results.len();

    // 配置了验收门时，「用户命令是否通过」是唯一的**目标**判据：
    // - 未通过 → Failed，无论步骤自报多么成功（S2 的真实缺陷）；
    // - 通过但仍有步骤失败 → PartialFailure（目标达成，但过程有失败，需如实展示）；
    // - 通过且步骤全成功 → Success。
    let overall_status = match &final_verification {
        Some(gate) if !gate.passed => DevOverallStatus::Failed(format!(
            "objective verification failed after {} fix attempt(s): `{}`",
            gate.fix_attempts, gate.command
        )),
        Some(_) if completed == total => DevOverallStatus::Success,
        Some(_) => DevOverallStatus::PartialFailure { completed, total },
        None if completed == total => DevOverallStatus::Success,
        None if completed > 0 => DevOverallStatus::PartialFailure { completed, total },
        None => DevOverallStatus::Failed("No steps succeeded".to_string()),
    };

    DevelopmentReport {
        goal: goal.to_string(),
        overall_status,
        steps: step_results,
        artifacts,
        final_verification,
    }
}

/// Format report.
pub fn format_report(report: &DevelopmentReport) -> String {
    let mut output = format!("Development Report for Goal: {}\n", report.goal);
    output.push_str("--------------------------------------------------\n");

    match &report.overall_status {
        DevOverallStatus::Success => output.push_str("Overall Status: SUCCESS\n"),
        DevOverallStatus::PartialFailure { completed, total } => {
            output.push_str(&format!(
                "Overall Status: PARTIAL FAILURE ({completed} / {total} steps completed)\n"
            ));
        },
        DevOverallStatus::Failed(e) => output.push_str(&format!("Overall Status: FAILED ({e})\n")),
        DevOverallStatus::Cancelled => output.push_str("Overall Status: CANCELLED\n"),
    }

    match &report.final_verification {
        Some(gate) => {
            output.push_str(&format!(
                "Objective verification: {} (`{}`, {} fix attempt(s))\n",
                if gate.passed { "PASSED" } else { "FAILED" },
                gate.command,
                gate.fix_attempts
            ));
            if !gate.passed {
                output.push_str(&format!("Verification output:\n{}\n", gate.output));
            }
        },
        None => {
            // 没配闸门时，结论只是**模型自评**。必须显式说明，否则这份报告与
            // 「闸门已通过」的报告长得一样 —— 而 CLI 的历史已经证明模型自选的
            // verification 会报 SUCCESS 而实际 clippy 仍失败。
            // TUI 的 /dev 路径目前也不设闸门，这个区分对它尤其重要。
            output.push_str(
                "Objective verification: NOT CONFIGURED —— 本结论来自**模型自评**，未经客观闸门判定\n",
            );
        },
    }
    output.push_str("--------------------------------------------------\n");

    output.push_str("--------------------------------------------------\n");
    for step in &report.steps {
        output.push_str(&format!(
            "Step {}: Status: {:?}\n",
            step.step_id, step.status
        ));
        output.push_str(&format!("Output: {}\n", step.output));
        if let Some(v_out) = &step.verification_output {
            output.push_str(&format!("Verification: {v_out}\n"));
        }
        output.push_str("--------------------------------------------------\n");
    }

    if !report.artifacts.is_empty() {
        output.push_str("\nArtifacts:\n");
        for art in &report.artifacts {
            output.push_str(&format!("- {art}\n"));
        }
    }

    output
}
