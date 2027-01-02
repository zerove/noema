//! 主开发循环（顺序/并行执行、审批、检查点恢复与最终验收）。

use std::sync::atomic::Ordering;

use tokio::task::JoinSet;

use crate::types::{DevOverallStatus, DevStep, DevelopmentReport, StepResult, StepStatus};
use crate::Developer;

use super::gates::{build_report, dev_denied_message, track_artifact};

impl Developer {
    /// Main development loop with optional parallelism and checkpoint resume.
    ///
    /// - `project_context`: current state / constraints
    /// - `parallel`: if true, run steps concurrently using JoinSet (max 4 at a time)
    /// - `resume`: if true, try to load a checkpoint and skip already-completed steps
    pub async fn develop(
        &self,
        goal: &str,
        project_context: &str,
        parallel: bool,
        resume: bool,
    ) -> Result<DevelopmentReport, String> {
        // --- Wisdom: inject past knowledge at start ---
        if self.enable_wisdom {
            let _ = noema_tools_system::wisdom::wisdom_record(
                "dev-goals",
                &format!("Goal: {goal}\nContext: {project_context}"),
            )
            .await;
        }

        // --- Resume: load checkpoint and skip completed steps ---
        // 检查点仅在目标与上下文一致时复用：目录被复用（例如 CLI 按目标派生目录
        // 后目标文本微调）时，旧检查点的已完成步骤不能被当成新目标的进度跳过。
        let (plan, existing_results, mut artifacts) = if resume {
            let reusable = self
                .load_checkpoint()
                .await
                .filter(|cp| cp.goal == goal && cp.project_context == project_context);
            if let Some(cp) = reusable {
                let plan = self.plan(goal, project_context).await?;
                (plan, cp.step_results, cp.artifacts)
            } else {
                (
                    self.plan(goal, project_context).await?,
                    Vec::new(),
                    Vec::new(),
                )
            }
        } else {
            (
                self.plan(goal, project_context).await?,
                Vec::new(),
                Vec::new(),
            )
        };

        // 计划每次由模型重新生成：检查点中当前计划不存在的 step_id 直接丢弃，
        // 避免把上次计划的步骤结果当成当前计划的进度（幻影步骤会进最终报告）。
        let mut existing_results = existing_results;
        let plan_step_ids: std::collections::HashSet<usize> =
            plan.steps.iter().map(|s| s.id).collect();
        existing_results.retain(|r| plan_step_ids.contains(&r.step_id));

        // Filter out already-completed steps
        let completed_ids: std::collections::HashSet<usize> =
            existing_results.iter().map(|r| r.step_id).collect();
        let pending_steps: Vec<&DevStep> =
            plan.steps.iter().filter(|s| !completed_ids.contains(&s.id)).collect();

        if pending_steps.is_empty() && !existing_results.is_empty() {
            // All done from checkpoint
            return Ok(build_report(goal, existing_results, artifacts, None));
        }

        let mut step_results: Vec<StepResult> = existing_results;
        let mut cancelled = false;

        if parallel && pending_steps.len() > 1 {
            // --- Parallel execution ---
            let llm = self.llm.clone();
            let checkpoint_dir = self.checkpoint_dir.clone();
            let mut join_set = JoinSet::new();
            for step in &pending_steps {
                if self.interrupt.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                if !self.approve_step(step).await? {
                    step_results.push(StepResult {
                        step_id: step.id,
                        status: StepStatus::Failed(dev_denied_message(&step.action)),
                        output: String::new(),
                        verification_output: None,
                    });
                    self.save_checkpoint(
                        goal,
                        project_context,
                        &step_results.iter().map(|r| r.step_id).collect::<Vec<_>>(),
                        &step_results,
                        &artifacts,
                    )
                    .await;
                    continue;
                }
                let step = (*step).clone();
                let llm = llm.clone();
                let checkpoint_dir = checkpoint_dir.clone();
                let usage_scope = noema_llm_traits::usage_scope::captured_scope();
                join_set.spawn(noema_llm_traits::usage_scope::attach_scope(
                    usage_scope,
                    async move {
                        let dev = Developer::new(llm).with_checkpoint_path(checkpoint_dir);
                        let result = dev.run_step_with_fix(&step).await;
                        (step, result)
                    },
                ));
                // Limit concurrency: if 4 already queued, wait for one to finish
                if join_set.len() >= 4 {
                    if let Some(Ok((step, result))) = join_set.join_next().await {
                        track_artifact(&step, &mut artifacts);
                        step_results.push(result);
                        self.save_checkpoint(
                            goal,
                            project_context,
                            &step_results.iter().map(|r| r.step_id).collect::<Vec<_>>(),
                            &step_results,
                            &artifacts,
                        )
                        .await;
                    }
                }
            }
            // Drain remaining
            while let Some(res) = join_set.join_next().await {
                if let Ok((step, result)) = res {
                    track_artifact(&step, &mut artifacts);
                    step_results.push(result);
                    self.save_checkpoint(
                        goal,
                        project_context,
                        &step_results.iter().map(|r| r.step_id).collect::<Vec<_>>(),
                        &step_results,
                        &artifacts,
                    )
                    .await;
                }
            }
        } else {
            // --- Sequential execution ---
            for step in &pending_steps {
                if self.interrupt.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                if !self.approve_step(step).await? {
                    step_results.push(StepResult {
                        step_id: step.id,
                        status: StepStatus::Failed(dev_denied_message(&step.action)),
                        output: String::new(),
                        verification_output: None,
                    });
                    self.save_checkpoint(
                        goal,
                        project_context,
                        &step_results.iter().map(|r| r.step_id).collect::<Vec<_>>(),
                        &step_results,
                        &artifacts,
                    )
                    .await;
                    continue;
                }
                let result = self.run_step_with_fix(step).await;
                track_artifact(step, &mut artifacts);
                step_results.push(result);
                self.save_checkpoint(
                    goal,
                    project_context,
                    &step_results.iter().map(|r| r.step_id).collect::<Vec<_>>(),
                    &step_results,
                    &artifacts,
                )
                .await;
            }
        }

        // --- 最终客观验收门（用户给定命令，优先于模型自选的 verification）---
        let final_verification = if cancelled {
            None
        } else {
            self.run_final_verification(goal, &mut step_results).await
        };

        let mut report = build_report(goal, step_results, artifacts, final_verification);
        if cancelled {
            report.overall_status = DevOverallStatus::Cancelled;
        }

        // --- Wisdom: record outcome ---
        if self.enable_wisdom {
            let status_str = match &report.overall_status {
                DevOverallStatus::Success => "SUCCESS",
                DevOverallStatus::PartialFailure { .. } => "PARTIAL",
                DevOverallStatus::Failed(_) => "FAILED",
                DevOverallStatus::Cancelled => "CANCELLED",
            };
            let _ = noema_tools_system::wisdom::wisdom_record(
                "dev-outcomes",
                &format!(
                    "Goal: {goal}\nStatus: {status_str}\nSteps: {} total",
                    report.steps.len()
                ),
            )
            .await;
        }

        // Clear checkpoint on success
        if report.overall_status == DevOverallStatus::Success {
            self.clear_checkpoint().await;
        }

        Ok(report)
    }
}
