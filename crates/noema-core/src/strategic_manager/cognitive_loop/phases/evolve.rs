//! 阶段 4（演进）与阶段 4.5（验证）：应用演进洞察并校验收益。

use std::sync::Arc;

use tokio::sync::mpsc;

use noema_intel::reflect::ReflectionReport;
use noema_intel::SimulationResult;
use noema_sop_model::{CognitiveEvent, SOPGraph};

use crate::ExecutionContext;

use super::super::super::StrategicManager;

impl StrategicManager {
    /// 阶段 4（演进）：从记事本、经验库和失败模式中
    /// 收集演进洞察，然后演进 SOP 图谱。
    pub(in crate::strategic_manager::cognitive_loop) async fn evolve_phase(
        &self,
        ctx: &ExecutionContext,
        current_ref: &Arc<SOPGraph>,
        reflection: &ReflectionReport,
        prediction: &SimulationResult,
        sop_id: &str,
        goal_text: Option<&str>,
        project_id: Option<&str>,
    ) -> Option<Arc<SOPGraph>> {
        // 5. 演进（Evolve）
        tracing::info!(sop_id, "phase=evolve");
        let mut evolution_insights = ctx
            .notepad
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .read_section("cognitive.insights")
            .cloned();

        // 用经验库增强演进洞察
        let exp_query = noema_types::experience::ExperienceQuery {
            query_text: goal_text.unwrap_or(sop_id).to_string(),
            context_hash: format!("{:x}", md5::compute(goal_text.unwrap_or(sop_id))),
            action_id: None,
            // 演进只应借鉴同项目的经验，跨项目取用会让一个项目的失败模式
            // 污染另一个项目的演进方向。
            project_id: project_id.map(str::to_string),
            visual_embedding: None,
            limit: 5,
        };

        if let Ok(exps) = self.experience_bank.query_similar(exp_query).await {
            let mut exp_hints = Vec::new();
            for exp in exps {
                if exp.outcome_success {
                    exp_hints.push(format!(
                        "Success Case [{}]: Goal: '{}', Deviation: {:.4}{}",
                        exp.action_id,
                        exp.context_text,
                        exp.deviation_score,
                        exp.insight
                            .as_ref()
                            .map(|i| format!(" | Insight: {}", i))
                            .unwrap_or_default()
                    ));
                } else {
                    exp_hints.push(format!(
                        "Failure Case [{}]: Goal: '{}', Deviation: {:.4}{}",
                        exp.action_id,
                        exp.context_text,
                        exp.deviation_score,
                        exp.insight
                            .as_ref()
                            .map(|i| format!(" | Insight: {}", i))
                            .unwrap_or_default()
                    ));
                }
            }
            if !exp_hints.is_empty() {
                let hints_str = format!("Semantic Historical Guidance:\n{}", exp_hints.join("\n"));
                evolution_insights = Some(match evolution_insights {
                    Some(existing) => format!("{}\n{}", existing, hints_str),
                    None => hints_str,
                });
            }
        }

        // ── 失败模式演进 ──────────────────────────────────────
        // 使用失败模式演进器生成针对性的演进操作，
        // 其依据是失败模式库中积累的失败模式。
        {
            let evolver =
                noema_intel::FailurePatternEvolver::new(self.failure_pattern_library.clone());

            // 根据反思结果从失败模式生成演进操作
            let failure_ops = evolver.generate_evolution_ops(reflection);
            if !failure_ops.is_empty() {
                tracing::info!(
                    sop_id,
                    ops = failure_ops.len(),
                    "Failure pattern evolver generated {} evolution operations",
                    failure_ops.len()
                );

                // 将失败信息提示附加到演进洞察中
                let failure_hints: Vec<String> = failure_ops
                    .iter()
                    .map(|op| format!("Failure-Driven Evolution: {:?}", op))
                    .collect();

                evolution_insights = Some(match evolution_insights {
                    Some(existing) => format!(
                        "{}\nFailure-Driven Evolution:\n{}",
                        existing,
                        failure_hints.join("\n")
                    ),
                    None => format!("Failure-Driven Evolution:\n{}", failure_hints.join("\n")),
                });
            }
        }
        // ──────────────────────────────────────────────────────────────────

        self.intelligence_manager
            .intel
            .evolver
            .evolve(
                Arc::clone(current_ref),
                reflection,
                prediction,
                evolution_insights.as_deref(),
            )
            .await
            .ok()
    }

    /// 阶段 4.5（验证）：检查演进后的图谱是否真正提升了
    /// 成功概率或稳定性，再决定是否采纳。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::strategic_manager::cognitive_loop) async fn verify_evolution(
        &self,
        evolved_graph: Arc<SOPGraph>,
        ctx: &ExecutionContext,
        prediction: &SimulationResult,
        sop_id: &str,
        project_id: Option<&str>,
        goal_text: Option<&str>,
        iteration: usize,
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
    ) -> Option<Arc<SOPGraph>> {
        // 查询 key 必须与 run_cognitive_loop 插入时一致（即 sop_id）。
        let active_key = sop_id.to_string();

        // --- 验证步骤 ---
        // 验证演进后的图谱是否确实优于当前图谱。
        let mut final_evolved_graph = None;

        let verification_prediction = self
            .intelligence_manager
            .intel
            .simulator
            .simulate(
                Arc::clone(&evolved_graph),
                ctx,
                project_id.unwrap_or("default"),
                sop_id,
                goal_text,
            )
            .await
            .ok();

        if let Some(v_pred) = verification_prediction {
            // 仅当成功概率提升或稳定性显著改善时才接受演进结果。
            if v_pred.success_probability > prediction.success_probability
                || (v_pred.success_probability >= prediction.success_probability
                    && v_pred.predicted_stability > prediction.predicted_stability)
            {
                final_evolved_graph = Some(evolved_graph);

                // 记录验证成功
                if let Some(mut status) =
                    self.execution_manager.active_executions.get_mut(&active_key)
                {
                    status.thought_logs.push(format!(
                        "Iteration {}: Evolution verified. Prob: {:.2} -> {:.2}",
                        iteration, prediction.success_probability, v_pred.success_probability
                    ));
                }
            } else {
                // 记录验证被拒
                if let Some(mut status) =
                    self.execution_manager.active_executions.get_mut(&active_key)
                {
                    status.thought_logs.push(format!(
                        "Iteration {}: Evolution rejected. New Prob ({:.2}) <= Old Prob ({:.2})",
                        iteration, v_pred.success_probability, prediction.success_probability
                    ));
                }
            }
        } else {
            // 仿真失败，为安全起见视为拒绝
            if let Some(mut status) = self.execution_manager.active_executions.get_mut(&active_key)
            {
                status.thought_logs.push(format!(
                    "Iteration {}: Evolution verification failed (simulation error).",
                    iteration
                ));
            }
        }

        // 推送演进事件
        if let Some(ref tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::Evolve {
                revised_plan: final_evolved_graph
                    .as_ref()
                    .and_then(|g| noema_sop_model::SOPGraphConfig::from_graph(g).ok())
                    .unwrap_or_default(),
            });
        }

        final_evolved_graph
    }
}
