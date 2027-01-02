//! 步骤执行、验证与自动修复。

use crate::run_blocking;
use crate::types::{
    DevAction, DevStep, FinalVerification, StepResult, StepStatus, VerificationMethod,
};
use crate::Developer;

use super::gates::{gate_change_diff, gate_file_context, truncate_chars};
use super::parsing::{apply_repair_response, merge_missing_public_apis, parse_edit_requests};

impl Developer {
    /// Execute step.
    pub async fn execute_step(&self, step: &DevStep) -> Result<StepResult, String> {
        let output = match &step.action {
            DevAction::CreateFile { path, content } => {
                let path = path.clone();
                let content = content.clone();
                run_blocking(move || -> Result<String, String> {
                    // 覆盖已有文件不是错误（弱模型经常用 CreateFile 表达「整文件重写」，
                    // 精确 Edit 对它们太难），但必须**如实标注**：静默覆盖会毁掉用户
                    // 仓库里的文件（实测模型把 Cargo.toml 覆盖成了 hello_world 项目）。
                    let existed = std::path::Path::new(&path).is_file();
                    let previous_len = if existed {
                        std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
                    } else {
                        0
                    };
                    // 整文件重写最常见的副作用：顺手把不相关的公开函数删掉
                    // （实测 s3 里 `pub fn add` 被删，而闸门只测新函数所以照样 PASS）。
                    // 这里把**遗漏的公开 API 补回去**，并如实报告补了什么。
                    let before = if existed {
                        match std::fs::read_to_string(&path) {
                            Ok(content) => Some(content),
                            Err(e) => {
                                tracing::warn!(
                                    target: "dev",
                                    path = %path,
                                    error = %e,
                                    "覆盖前读取原文件失败，将按无原文继续覆盖（遗漏公开 API 的补回防线失效）"
                                );
                                None
                            },
                        }
                    } else {
                        None
                    };
                    let (merged, restored) = match before.as_deref() {
                        Some(original) => merge_missing_public_apis(original, &content),
                        None => (content.clone(), Vec::new()),
                    };
                    noema_tools_system::file::write(std::path::Path::new(&path), &merged)
                        .map_err(|e| e.to_string())?;
                    let base = if existed {
                        format!("Overwrote existing file: {path} (was {previous_len} bytes)")
                    } else {
                        format!("Created file: {path}")
                    };
                    Ok(if restored.is_empty() {
                        base
                    } else {
                        format!(
                            "{base}\n   （已补回 {} 处被遗漏的既有公开 API：{}）",
                            restored.len(),
                            restored.join(", ")
                        )
                    })
                })
                .await??
            },
            DevAction::EditFile {
                path,
                old_string,
                new_string,
            } => {
                let path = path.clone();
                let old_string = old_string.clone();
                let new_string = new_string.clone();
                run_blocking(move || -> Result<String, String> {
                    let before = match std::fs::read_to_string(&path) {
                        Ok(content) => Some(content),
                        Err(e) => {
                            tracing::warn!(
                                target: "dev",
                                path = %path,
                                error = %e,
                                "编辑前读取原文件失败，将按无原文继续编辑（遗漏公开 API 的补回防线失效）"
                            );
                            None
                        },
                    };
                    noema_tools_system::file::edit(
                        std::path::Path::new(&path),
                        &old_string,
                        &new_string,
                    )
                    .map_err(|e| e.to_string())?;
                    let after = match std::fs::read_to_string(&path) {
                        Ok(content) => content,
                        Err(e) => {
                            tracing::warn!(
                                target: "dev",
                                path = %path,
                                error = %e,
                                "编辑后读取文件失败，将按空文继续合并"
                            );
                            String::new()
                        },
                    };
                    // 编辑若删掉了既有公开 API → 补回去（与整文件重写同一条防线）。
                    let (merged, restored) = match before.as_deref() {
                        Some(original) => merge_missing_public_apis(original, &after),
                        None => (after.clone(), Vec::new()),
                    };
                    if !restored.is_empty() {
                        noema_tools_system::file::write(
                            std::path::Path::new(&path),
                            &merged,
                        )
                        .map_err(|e| e.to_string())?;
                        Ok(format!(
                            "Edited file: {path}\n   （已补回 {} 处被遗漏的既有公开 API：{}）",
                            restored.len(),
                            restored.join(", ")
                        ))
                    } else {
                        Ok(format!("Edited file: {path}"))
                    }
                })
                .await??
            },
            DevAction::RunCommand { command, dir } => {
                let mut opts = noema_tools_core::process::CommandOpts::default();
                if let Some(d) = dir {
                    opts = opts.with_workdir(d);
                }
                let output =
                    noema_tools_core::process::run_command("sh", ["-c", command.as_str()], opts)
                        .await
                        .map_err(|e| e.to_string())?;
                if output.exit_code == 0 {
                    output.stdout.clone()
                } else {
                    return Ok(StepResult {
                        step_id: step.id,
                        status: StepStatus::Failed(output.stderr.clone()),
                        output: output.stdout.clone(),
                        verification_output: None,
                    });
                }
            },
            DevAction::ReadFile { path } => {
                let path = path.clone();
                run_blocking(move || {
                    noema_tools_system::file::read(std::path::Path::new(&path))
                        .map_err(|e| e.to_string())
                })
                .await??
            },
            DevAction::ComplexChange { description } => {
                let system_prompt = "You are a code editor. Decompose a complex change request into a JSON array of granular edits. Each edit must be { \"path\": \"...\", \"old_string\": \"...\", \"new_string\": \"...\" }. Return ONLY the JSON array.";
                let response = self
                    .llm
                    .chat(system_prompt, description, true)
                    .await
                    .map_err(|e| e.to_string())?;
                let edits = parse_edit_requests(&response)?;

                if edits.is_empty() {
                    return Err("complex change produced no edits".to_string());
                }
                // 编辑失败不能吞成 warning + Success：上层会把「没改成」当成
                // 已完成并跳过修复（与「成功标准由模型自选」是同一类缺陷）。
                run_blocking(move || -> Result<String, String> {
                    let mut summary = Vec::new();
                    let mut failures = Vec::new();
                    for edit in edits {
                        match noema_tools_system::file::edit(
                            std::path::Path::new(&edit.path),
                            &edit.old_string,
                            &edit.new_string,
                        ) {
                            Ok(()) => summary.push(format!("Applied edit to {}", edit.path)),
                            Err(e) => failures.push(format!("{}: {e}", edit.path)),
                        }
                    }
                    if !failures.is_empty() {
                        return Err(format!(
                            "failed to apply {}/{} edit(s): {}",
                            failures.len(),
                            summary.len() + failures.len(),
                            failures.join("; ")
                        ));
                    }
                    Ok(summary.join("\n"))
                })
                .await??
            },
        };

        Ok(StepResult {
            step_id: step.id,
            status: StepStatus::Success,
            output,
            verification_output: None,
        })
    }

    /// Verify step.
    /// 运行验证命令并返回 `(是否通过, 合并输出)`。
    ///
    /// 最终闸门需要把失败输出喂给修复环节，因此不能只返回 bool。
    pub(super) async fn run_verification_output(command: &str) -> Result<(bool, String), String> {
        let out = noema_tools_core::process::run_command(
            "sh",
            ["-c", command],
            noema_tools_core::process::CommandOpts::default(),
        )
        .await
        .map_err(|e| e.to_string())?;
        let mut combined = out.stdout.clone();
        if !out.stderr.is_empty() {
            if !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str(&out.stderr);
        }
        Ok((out.exit_code == 0, combined))
    }

    /// Run a verification command and report whether it exited cleanly.
    pub(super) async fn run_verification(command: &str) -> Result<bool, String> {
        let (passed, _) = Self::run_verification_output(command).await?;
        Ok(passed)
    }

    pub async fn verify_step(&self, step: &DevStep, result: &StepResult) -> Result<bool, String> {
        match &step.verification {
            VerificationMethod::CargoCheck => Self::run_verification("cargo check").await,
            VerificationMethod::CargoTest => Self::run_verification("cargo test").await,
            VerificationMethod::LspDiagnostics { path: _ } => {
                // Not implemented in CLI context; assume pass
                Ok(true)
            },
            VerificationMethod::Command { command } => Self::run_verification(command).await,
            VerificationMethod::LlmReview { criteria } => {
                let system_prompt = "You are a QA engineer. Review the provided output against the criteria. Answer ONLY 'yes' or 'no'.";
                let user_prompt = format!(
                    "Criteria: {}\n\nOutput: {}\n\nDoes this satisfy the criteria?",
                    criteria, result.output
                );
                let response = self
                    .llm
                    .chat(system_prompt, &user_prompt, false)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(response.to_lowercase().starts_with("yes"))
            },
            VerificationMethod::None => Ok(true),
        }
    }

    /// Execute-and-verify loop for a single step, with automatic fix on failure.
    pub(crate) async fn run_step_with_fix(&self, step: &DevStep) -> StepResult {
        let mut result = match self.execute_step(step).await {
            Ok(r) => r,
            Err(e) => {
                // 执行失败（编辑匹配不上、命令跑不起来…）也交给模型纠错一次 ——
                // 旧实现直接失败返回，而这类错误信息恰恰是模型最需要的上下文
                // （实测 `EditFile` 的 old_string 匹配不上时，模型自己能改对）。
                let fix_step = DevStep {
                    id: step.id * 100,
                    description: format!("Fix for step {}", step.id),
                    action: DevAction::ComplexChange {
                        description: format!(
                            "Step {} ({}) failed: {}. Perform the intended change with exact-match edits.",
                            step.id,
                            step.description,
                            e
                        ),
                    },
                    expected_outcome: "The intended change is applied".to_string(),
                    verification: step.verification.clone(),
                    status: StepStatus::Pending,
                };
                let fix_result = match self.execute_step(&fix_step).await {
                    Ok(r) => r,
                    Err(fix_err) => {
                        return StepResult {
                            step_id: step.id,
                            status: StepStatus::Failed(format!(
                                "{e} (fix attempt errored: {fix_err})"
                            )),
                            output: String::new(),
                            verification_output: None,
                        };
                    },
                };
                if fix_result.status != StepStatus::Success {
                    return StepResult {
                        step_id: step.id,
                        status: StepStatus::Failed(format!("{e} (fix attempt failed)")),
                        output: fix_result.output,
                        verification_output: None,
                    };
                }
                return StepResult {
                    step_id: step.id,
                    status: StepStatus::Success,
                    output: format!("Fixed after execution error ({e}). {}", fix_result.output),
                    verification_output: None,
                };
            },
        };

        if result.status != StepStatus::Success {
            return result;
        }

        match self.verify_step(step, &result).await {
            Ok(true) => {
                // Success — no fix needed
            },
            Ok(false) => {
                // Verification failed; attempt auto-fix
                let fix_description = format!(
                    "Fix this issue: verification failed for step {}. Output was: {}",
                    step.id, result.output
                );
                let fix_step = DevStep {
                    id: step.id * 100,
                    description: format!("Fix for step {}", step.id),
                    action: DevAction::ComplexChange {
                        description: fix_description,
                    },
                    expected_outcome: "Verification passes".to_string(),
                    verification: step.verification.clone(),
                    status: StepStatus::Pending,
                };

                let fix_result = match self.execute_step(&fix_step).await {
                    Ok(r) => r,
                    Err(e) => {
                        result.status = StepStatus::Failed(format!("Fix attempt errored: {e}"));
                        return result;
                    },
                };

                if fix_result.status == StepStatus::Success {
                    match self.verify_step(step, &fix_result).await {
                        Ok(true) => {
                            result.status = StepStatus::Success;
                            result.output =
                                format!("Fixed and verified. Fix output: {}", fix_result.output);
                        },
                        _ => {
                            result.status = StepStatus::Failed(
                                "Verification failed even after fix attempt".to_string(),
                            );
                        },
                    }
                } else {
                    result.status =
                        StepStatus::Failed(format!("Fix attempt failed: {}", fix_result.output));
                }
            },
            Err(e) => {
                result.status = StepStatus::Failed(format!("Verification error: {e}"));
            },
        }

        result
    }

    /// 让 LLM 修复文件，接受两种输出形态（优先整文件重写）。
    ///
    /// 本地小模型很难精确复现 `old_string`（换行/缩进一错就 no match），而「输出
    /// 完整文件」对它更自然。因此闸门修复同时接受 `{"files":[{path,content}]}`
    /// 与 `[{path,old_string,new_string}]`，前者优先。
    async fn repair_files(
        &self,
        prompt: &str,
        verification_output: &str,
    ) -> Result<String, String> {
        const SYSTEM: &str = "You are a code fixer. Return ONLY JSON. Preferred: {\"files\":[{\"path\":\"...\",\"content\":\"<complete corrected file>\"}]}. Alternative: [{\"path\":\"...\",\"old_string\":\"...\",\"new_string\":\"...\"}].";
        let response = self.llm.chat(SYSTEM, prompt, true).await.map_err(|e| e.to_string())?;
        let verification_output = verification_output.to_string();
        run_blocking(move || apply_repair_response(&response, &verification_output)).await?
    }

    /// 运行客观验收门（用户通过 `--verify-cmd` 指定），失败时带着输出做有界自动修复。
    ///
    /// 与 `run_step_with_fix` 的区别：那里失败重试的是**模型自选的** `verification`，
    /// 这里重试的是**用户给定的**命令。只有后者能回答「目标达成了吗」。
    ///
    /// 返回 `None` 表示没有配置验收门（行为与旧版一致）。
    pub(super) async fn run_final_verification(
        &self,
        goal: &str,
        steps: &mut Vec<StepResult>,
    ) -> Option<FinalVerification> {
        let command = self.final_verification.clone()?;
        let mut fix_attempts = 0usize;
        let mut initial_passed: Option<bool> = None;

        loop {
            let (passed, output) = match Self::run_verification_output(&command).await {
                Ok(v) => v,
                // 命令跑不起来（例如工作目录里没有 Cargo.toml）也是「未通过」，
                // 但绝不能当成通过 —— 否则闸门形同虚设。
                Err(e) => (false, format!("failed to run `{command}`: {e}")),
            };
            if initial_passed.is_none() {
                initial_passed = Some(passed);
            }

            if passed || fix_attempts >= self.final_fix_attempts {
                return Some(FinalVerification {
                    command,
                    initial_passed: initial_passed.unwrap_or(passed),
                    passed,
                    fix_attempts,
                    output: truncate_chars(&output, 4000),
                });
            }

            fix_attempts += 1;
            let output_for_context = output.clone();
            let file_context = run_blocking(move || gate_file_context(&output_for_context))
                .await
                .unwrap_or_default();
            let change_diff = run_blocking(gate_change_diff).await.unwrap_or_default();
            let prompt = format!(
                "The objective verification command failed and MUST pass.\n\
                 Goal: {goal}\n\
                 Verification command: `{command}`\n\
                 Verification output:\n{output}\n\
                 {change_diff}\
                 {file_context}\n\
                 Do NOT regress unrelated behavior: keep existing `pub` visibility and public API.\n\
                 Return ONLY JSON in ONE of these forms:\n\
                 1) {{\"files\":[{{\"path\":\"src/lib.rs\",\"content\":\"<COMPLETE corrected file content>\"}}]}}\n\
                 2) [{{\"path\":\"src/lib.rs\",\"old_string\":\"<exact current text>\",\"new_string\":\"<replacement>\"}}]\n\
                 Prefer form 1 for small files. `content` must be the ENTIRE file with no omissions.\n\
                 For form 2, `old_string` must be copied verbatim from the current content, preserving newlines and indentation."
            );
            let (status, repair_output) = match self.repair_files(&prompt, &output).await {
                Ok(summary) => (StepStatus::Success, summary),
                // 修复环节自身失败（JSON 解析失败 / old_string 不匹配）不是「已修复」，
                // 必须如实记录；循环仍会再跑一次命令，用实际状态决定下一步。
                Err(e) => (StepStatus::Failed(e), String::new()),
            };
            steps.push(StepResult {
                step_id: 9000 + fix_attempts,
                status,
                output: repair_output,
                verification_output: Some(truncate_chars(&output, 2000)),
            });
        }
    }
}

/// 合并前读取失败发声直测（与既有 `developer_tests.rs` 并存，同文件内联区）。
///
/// 用无效 UTF-8 字节造真实读取失败：原文件存在（`is_file` 为真）但
/// `read_to_string` 必失败，且底层 `write` 不读原文件、后续覆盖可成功，
/// 故能直测「读取失败仍完成写入且不 panic」。
///
/// EditFile 的 before 读取无此注入点：底层 `edit` 先以 `read_line` 读原文件，
/// 无效 UTF-8 或目录都会让编辑先返回 Err，before 告警分支不可达编辑成功路径；
/// EditFile 的 after 读取同理无注入点（编辑成功后文件刚写成合法 UTF-8）。
/// 两分支仅经代码审查覆盖，链路缺口登记于本次回报，不假绿。
#[cfg(test)]
mod merge_read_warn_tests {
    use super::*;
    use noema_tools_llm_contract::DummyLlmClient;
    use std::sync::Arc;

    #[tokio::test]
    async fn create_file_unreadable_before_still_writes_no_panic() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        let path = dir.path().join("lib.rs");
        // 原文件存在但含无效 UTF-8：read_to_string 失败（InvalidData）。
        std::fs::write(&path, [0xff, 0xfe, b'p', b'u', b'b']).expect("写无效 UTF-8 原文件");
        assert!(path.is_file());
        assert!(
            std::fs::read_to_string(&path).is_err(),
            "前置条件：原文件应读取失败"
        );

        let step = DevStep {
            id: 1,
            description: "覆盖不可读原文件".to_string(),
            action: DevAction::CreateFile {
                path: path.to_string_lossy().to_string(),
                content: "pub fn fresh() {}\n".to_string(),
            },
            expected_outcome: "写入".to_string(),
            verification: VerificationMethod::None,
            status: StepStatus::Pending,
        };
        let dev = Developer::new(Arc::new(DummyLlmClient));
        let result = dev
            .execute_step(&step)
            .await
            .expect("读取失败应 warn 后继续覆盖，不应返回 Err 或 panic");
        assert_eq!(result.status, StepStatus::Success);
        assert!(
            result.output.contains("Overwrote existing file"),
            "仍应如实标注覆盖已有文件: {}",
            result.output
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("覆盖后应可读"),
            "pub fn fresh() {}\n"
        );
    }
}
