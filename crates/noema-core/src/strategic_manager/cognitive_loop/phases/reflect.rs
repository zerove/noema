//! 阶段 3（反思）：执行轨迹反思、深度反思、批判与经验记录。

use std::sync::Arc;

use tokio::sync::mpsc;
use tracing::Instrument;

use noema_intel::reflect::ReflectionReport;
use noema_intel::SimulationResult;
use noema_sop_model::{CognitiveEvent, CognitiveMetrics, SOPGraph};

use crate::{CoreError, ExecutionContext};

use super::super::super::StrategicManager;

impl StrategicManager {
    /// 阶段 3（反思）：构建执行轨迹，运行反思与深度
    /// 反思，批判结果，并将洞察记录到经验库。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::strategic_manager::cognitive_loop) async fn reflect_phase(
        &self,
        current_ref: &Arc<SOPGraph>,
        final_ctx: &Arc<ExecutionContext>,
        prediction: &SimulationResult,
        pivot_reason: &Option<String>,
        sop_id: &str,
        iteration: usize,
        max_iterations: usize,
        convergence_threshold: f64,
        goal_text: Option<&str>,
        project_id: Option<&str>,
        stream_tx: &Option<mpsc::UnboundedSender<CognitiveEvent>>,
    ) -> Result<ReflectionReport, CoreError> {
        // 3. 反思（Reflect）
        tracing::info!(iteration, "phase=reflect");
        let mut trace = String::with_capacity(current_ref.graph.node_count() * 64);
        for node in current_ref.graph.node_indices() {
            if let Some(nw) = current_ref.graph.node_weight(node) {
                trace.push_str(nw.name());
                trace.push(':');
                if let Some(out) = final_ctx.get_result(nw.name()) {
                    trace.push_str(&out.to_string());
                }
                trace.push('\n');
            }
        }

        let mut reflection = if let Some(reason) = pivot_reason.as_ref() {
            noema_intel::reflect::ReflectionReport {
                deviation_score: convergence_threshold + 0.1,
                suggested_improvements: vec![reason.clone()],
                // pivot 原因是给人看的信息，不是机器可执行的演进信号
                improvement_signals: vec![],
                original_sop_id: sop_id.to_string(),
                evolved_sop_structure: None,
                records: vec![],
            }
        } else {
            let reflection = self
                .intelligence_manager
                .reflect_on_trace(&trace, prediction, final_ctx)
                .instrument(tracing::info_span!("reflect_on_trace", iteration))
                .await
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            // 反思提示词的主体就是执行轨迹，用它的字节数估算输入侧成本。
            self.record_llm_stage_usage(sop_id, "reflect", Some(trace.len()));
            reflection
        };

        // ── 深度反思分析 ──────────────────────────────────────
        // 使用深度反思器进行多维偏差分析
        {
            let mut deep_reflector = self.deep_reflector.write();
            let deep_report = deep_reflector.analyze(&reflection, prediction);

            tracing::info!(
                sop_id,
                overall_score = deep_report.overall_score,
                corrections = deep_report.corrections.len(),
                patterns = deep_report.patterns.len(),
                "Deep reflection: {} dimensions analyzed, {} corrections suggested",
                deep_report.dimensions.len(),
                deep_report.corrections.len()
            );

            // 将高优先级修正作为额外建议应用
            for correction in &deep_report.corrections {
                if correction.priority <= noema_intel::deep_reflector::CorrectionPriority::High {
                    reflection.suggested_improvements.push(format!(
                        "[DEEP {}] {}: {}",
                        format!("{:?}", correction.priority).to_uppercase(),
                        correction.target_node,
                        correction.description
                    ));
                }
            }

            // 从反思结果中记录失败模式
            if let Some(reason) = pivot_reason.as_ref() {
                let mut lib = self.failure_pattern_library.write();
                lib.record_failure(
                    reflection.records.first().map(|r| r.node.as_str()).unwrap_or("unknown"),
                    noema_intel::failure_pattern_evolver::FailureCategory::LogicError,
                    reason,
                );
            }

            // 推送深度反思事件
            if let Some(ref tx) = stream_tx {
                let _ = tx.send(CognitiveEvent::CognitiveStep {
                    step: "DeepReflect".into(),
                    message: format!(
                        "Score: {:.3} | {} corrections, {} patterns detected",
                        deep_report.overall_score,
                        deep_report.corrections.len(),
                        deep_report.patterns.len()
                    ),
                    metrics: Some(CognitiveMetrics {
                        iteration,
                        deviation: deep_report.overall_score,
                        confidence: 1.0 - deep_report.overall_score,
                        progress: (iteration as f32 / max_iterations as f32) * 100.0,
                        token_cost: 0,
                        stability: prediction.predicted_stability,
                        info_gain: 0.0,
                    }),
                });
            }
        }
        // ──────────────────────────────────────────────────────────────────

        // 推送反思事件
        if let Some(ref tx) = stream_tx {
            let _ = tx.send(CognitiveEvent::Reflect {
                report: serde_json::to_value(&reflection).unwrap_or_default(),
            });
        }

        // Token 预算检查（review P2-8 step 2 接线）：
        // 若 budget 已耗尽到保留阈值以下，跳过 critique LLM 调用，
        // 改用宽松默认值（与 timeout_secs=0 语义一致），保留认知循环继续推进。
        if self.token_budget.read().should_skip_llm() {
            tracing::info!(sop_id, "Token budget exhausted; skipping critique LLM call");
            reflection
                .suggested_improvements
                .push("[CRITIQUE] skipped: token budget exhausted".to_string());
        } else {
            // 批判（Critique）。先读出统一的 LLM 阶段超时并立刻释放读锁，
            // 避免 parking_lot 守卫跨越 await 导致 future 不满足 Send。
            let llm_stage_timeout_secs = self.config.read().llm_stage_timeout_secs;
            let critique = self
                .intelligence_manager
                .critique_reflection(&reflection, prediction, llm_stage_timeout_secs)
                .await
                .map_err(|e| CoreError::Internal(e.to_string()))?;
            // 批判提示词包含序列化后的反思报告，按它的字节数估算。
            let critique_payload =
                serde_json::to_string(&reflection).map(|s| s.len()).unwrap_or_default();
            self.record_llm_stage_usage(sop_id, "critique", Some(critique_payload));
            reflection
                .suggested_improvements
                .push(format!("[CRITIQUE] {}", critique.suggested_refinement));
        }

        // 从反思中提炼语义洞察并记录到经验库
        let insight = if !reflection.suggested_improvements.is_empty() {
            Some(format!(
                "Deviation {:.4}. Key lessons: {}",
                reflection.deviation_score,
                reflection
                    .suggested_improvements
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            ))
        } else {
            None
        };

        let exp_to_record = noema_types::experience::ExperienceTuple {
            context_text: goal_text.unwrap_or(sop_id).to_string(),
            context_hash: format!("{:x}", md5::compute(goal_text.unwrap_or(sop_id))),
            action_id: sop_id.to_string(),
            outcome_success: reflection.deviation_score < 0.2,
            deviation_score: reflection.deviation_score,
            cost: 0,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            // 反思产生的经验必须落在项目作用域内，否则按项目检索时取不到，
            // 且多项目共享经验库时无法区分归属。
            project_id: project_id.map(str::to_string),
            visual_embedding: None,
            embedding: None,
            insight,
            version: 0,
            vector_clock: std::collections::BTreeMap::new(),
        };
        let exp_record_started = std::time::Instant::now();
        if let Err(e) = self.experience_bank.record(exp_to_record).await {
            tracing::warn!(
                project_id = project_id.unwrap_or("<none>"),
                sop_id,
                error = %e,
                elapsed_ms = exp_record_started.elapsed().as_millis() as u64,
                "failed to record reflection experience; continuing with reflection result"
            );
        } else {
            tracing::debug!(
                sop_id,
                elapsed_ms = exp_record_started.elapsed().as_millis() as u64,
                "reflection experience recorded"
            );
        }

        Ok(reflection)
    }
}
