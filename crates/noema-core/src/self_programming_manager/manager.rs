//! `SelfProgrammingManager` 的核心流程（生成/编译/校验/注册）。

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::ExecutionManager;
use noema_intel::{ToolCoder, ToolGap, WasmCompiler};
use noema_mem::SkillStore;
use noema_sop_model::skill::{SkillBundle, SkillMetadata};
use noema_sop_model::CognitiveEvent;
use noema_tool_spec::ToolSpec;

use super::{
    spec_completeness_score, EventSenderBinding, ProbeOutcome, QualityAxis, QualityReport,
    RegressionTestResult, SelfProgrammingManager, PROBE_FUEL_LIMIT,
};

impl SelfProgrammingManager {
    /// New.
    pub fn new(
        llm_client: Arc<dyn noema_llm_traits::LlmClient>,
        execution_manager: Arc<ExecutionManager>,
        knowledge_manager: Arc<noema_knowledge::AssetManager>,
        skill_store: Option<Arc<SkillStore>>,
    ) -> Self {
        Self {
            coder: ToolCoder::new(llm_client.clone()),
            compiler: WasmCompiler::new(),
            verifier: noema_intel::ToolVerifier::new(llm_client),
            execution_manager,
            knowledge_manager,
            skill_store,
            event_tx: parking_lot::Mutex::new(None),
        }
    }

    /// Set event sender.
    pub fn set_event_sender(&self, tx: mpsc::UnboundedSender<CognitiveEvent>) {
        *self.event_tx.lock() = Some(tx);
    }

    /// 绑定事件通道，直到返回的守卫被释放。
    ///
    /// 长期持有 sender 克隆会让接收端在目标结束后仍等不到通道关闭（例如
    /// gRPC 认知事件流挂起），因此需要通知的生命周期有限时使用本方法，
    /// 由守卫在任务结束（含 panic 展开）时解除绑定。
    pub fn bind_event_sender(
        self: &Arc<Self>,
        tx: mpsc::UnboundedSender<CognitiveEvent>,
    ) -> EventSenderBinding {
        *self.event_tx.lock() = Some(tx.clone());
        EventSenderBinding {
            manager: Arc::clone(self),
            tx,
        }
    }

    /// 覆盖生成产物的落盘目录。
    ///
    /// 必须与沙箱执行器的 `tools_path` 一致，否则探针读不到刚编译的产物。
    /// bridge 用 `sandbox.wasm_tools_dir` 调用它完成接线。
    pub fn set_tools_dir(&self, dir: impl Into<std::path::PathBuf>) {
        self.compiler.set_tools_dir(dir);
    }

    /// 当前生成产物目录。
    pub fn tools_dir(&self) -> std::path::PathBuf {
        self.compiler.tools_dir()
    }

    async fn notify(&self, event: CognitiveEvent) {
        if let Some(tx) = self.event_tx.lock().clone() {
            let _ = tx.send(event);
        }
    }

    // ---------------------------------------------------------------
    // 核心缺口解决流水线（增强版）
    // ---------------------------------------------------------------

    /// 为检测到的缺口执行完整的自编程循环，包括
    /// 真实编译、静态/语义验证、行为探针、部署后回归与自动化技能注册。
    ///
    /// # Errors
    /// 三次尝试都没拿到「可部署 + 探针通过」的证据时返回
    /// [`crate::CoreError::Internal`]，并把最后一次失败原因带上。
    /// LLM 调用本身失败则直接返回错误（重试没有意义）。
    pub async fn resolve_gap(&self, gap: ToolGap) -> Result<(), crate::CoreError> {
        let tool_id = gap.suggested_tool_spec.tool_id.clone();
        info!(gap_id = %gap.gap_id, tool_id = %tool_id, "Starting self-programming loop to resolve tool gap");

        let mut feedback: Option<String> = None;
        let max_retries = 3;
        let mut last_error = String::from("no attempt produced a result");

        for attempt in 1..=max_retries {
            info!("Self-programming attempt {}/{}", attempt, max_retries);

            // 1. 通知开始
            self.notify(CognitiveEvent::ToolGenerationStarted {
                tool_id: tool_id.clone(),
                capability: gap.required_capability.clone(),
            })
            .await;

            // 2. 生成代码
            let code = self
                .coder
                .generate_code(&gap.suggested_tool_spec, feedback.clone())
                .await
                .map_err(|e| crate::CoreError::Internal(e.to_string()))?;

            // 3. 真实编译。编译失败是最常见的生成问题，必须可重试——
            //    把 rustc 的 stderr 原样回灌给 coder，否则下一轮只会重复同样的错误。
            let wasm_path = match self.compiler.compile(&tool_id, &code).await {
                Ok(path) => path,
                Err(e) => {
                    warn!(attempt, tool_id = %tool_id, error = %e, "WASM compilation failed");
                    last_error = e.to_string();
                    feedback = Some(format!("Attempt {attempt} failed to compile:\n{e}"));
                    continue;
                },
            };

            // 4. 静态契约 + 语义审计
            let v_report = self
                .verifier
                .verify(&gap.suggested_tool_spec, &code, &wasm_path)
                .await
                .map_err(|e| crate::CoreError::Internal(e.to_string()))?;

            if !v_report.is_deployable() {
                warn!(
                    attempt,
                    tool_id = %tool_id,
                    score = v_report.confidence_score,
                    failures = ?v_report.failures,
                    "Tool verification failed"
                );
                last_error = v_report.failures.join("; ");
                feedback = Some(format!(
                    "Attempt {attempt} verification failures:\n{}",
                    v_report.failures.join("\n")
                ));
                continue;
            }

            // 5. 行为探针：让沙箱真的执行一次刚编译出来的模块。
            //    先失效缓存，保证读到的是本轮产物而不是上一轮的。
            self.execution_manager.notify_tool_deployed(&tool_id);
            let probe = self.probe_tool(&gap.suggested_tool_spec).await;
            if !probe.is_passed() {
                warn!(attempt, tool_id = %tool_id, probe = %probe.describe(), "Behavioral probe did not pass");
                last_error = probe.describe();
                feedback = Some(format!(
                    "Attempt {attempt} behavioral probe: {}",
                    probe.describe()
                ));
                continue;
            }

            self.notify(CognitiveEvent::ToolVerified {
                tool_id: tool_id.clone(),
                score: v_report.confidence_score as f64,
            })
            .await;
            info!(
                "Tool verified (score {:.2}) and probed: {}",
                v_report.confidence_score,
                probe.describe()
            );

            // 6. 部署并沉淀（Sediment）
            let asset_id = self
                .knowledge_manager
                .sediment_tool(gap.suggested_tool_spec.clone(), wasm_path)
                .await
                .map_err(|e| crate::CoreError::Internal(e.to_string()))?;

            self.notify(CognitiveEvent::ToolDeployed {
                tool_id: tool_id.clone(),
                asset_id: asset_id.clone(),
            })
            .await;
            self.execution_manager.notify_tool_deployed(&tool_id);

            info!(
                "Tool deployed (asset_id: {}). Running regression tests...",
                asset_id
            );

            // 7. 对已部署工具运行回归测试
            let regress_result =
                self.run_regression_tests(&gap.suggested_tool_spec, &asset_id).await;

            // 8. 评估质量
            let quality =
                self.evaluate_quality(&gap.suggested_tool_spec, &regress_result, &probe).await;

            self.notify(CognitiveEvent::QualityEvaluation {
                tool_id: tool_id.clone(),
                unit_tests_passed: quality.unit_tests_passed,
                integration_tests_passed: quality.integration_tests_passed,
                regression_score: regress_result.success_rate(),
                quality_score: quality.overall_score,
            })
            .await;

            if quality.meets_registration_bar() {
                // 9. 质量合格时自动注册为技能
                self.register_skill(&gap, &quality).await;
            } else {
                warn!(
                    tool_id = %tool_id,
                    quality = quality.overall_score,
                    spec_completeness = quality.spec_completeness(),
                    reason = ?quality.rejection_reason(),
                    "Tool quality below registration bar; skipping skill registration"
                );
            }

            info!(
                "Successfully resolved tool gap {}. Tool {tool_id} deployed, probed, tested, and quality-scored.",
                gap.gap_id
            );
            return Ok(());
        }

        // 所有尝试都失败：清掉半成品，避免沙箱把一个行为错误的模块当成可用工具。
        self.remove_artifact(&tool_id).await;

        Err(crate::CoreError::Internal(format!(
            "Failed to resolve gap after {max_retries} attempts; last error: {last_error}"
        )))
    }

    /// 删除本工具的落盘产物（尽力而为，失败只记日志）。
    async fn remove_artifact(&self, tool_id: &str) {
        let path = match noema_intel::artifact_path(&self.tools_dir(), tool_id) {
            Ok(path) => path,
            Err(reason) => {
                warn!(tool_id = %tool_id, %reason, "Cannot compute artifact path for cleanup");
                return;
            },
        };
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {
                info!(tool_id = %tool_id, path = %path.display(), "Removed failed tool artifact")
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
            Err(e) => {
                warn!(tool_id = %tool_id, path = %path.display(), error = %e, "Failed to remove artifact")
            },
        }
    }

    /// 在沙箱里真实执行一次工具，作为「它确实能用」的证据。
    ///
    /// 用 `execute_measured` 而不是 `execute`：只有能报告测量的执行器
    /// （`WasmToolExecutor` / `SandboxdClient`）才证明模块真的跑过。
    /// 默认实现的 `measurement = None` 意味着执行器可能是任意 mock，
    /// 此时如实返回 [`ProbeOutcome::Unavailable`]，而不是假装通过。
    pub async fn probe_tool(&self, spec: &ToolSpec) -> ProbeOutcome {
        let input = serde_json::to_vec(&spec.expected_input).unwrap_or_else(|_| b"{}".to_vec());

        let outcome = self
            .execution_manager
            .tool_router
            .default
            .execute_measured(&spec.tool_id, input, PROBE_FUEL_LIMIT)
            .await;

        let (data, measurement) = match outcome {
            Ok(pair) => pair,
            Err(e) => {
                return ProbeOutcome::Failed {
                    reason: format!("sandbox call failed: {e}"),
                }
            },
        };

        let Some(measurement) = measurement else {
            return ProbeOutcome::Unavailable {
                reason: "the registered default executor reports no execution measurement, \
                         so the probe cannot prove the wasm sandbox actually ran"
                    .into(),
            };
        };

        if data.is_empty() {
            return ProbeOutcome::Failed {
                reason: "tool returned an empty payload".into(),
            };
        }

        // 生成代码用 `{"error": "..."}` 表达业务失败（见编译器的 ABI 适配层）。
        let text = String::from_utf8_lossy(&data);
        if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text)
        {
            if let Some(err) = map.get("error").and_then(serde_json::Value::as_str) {
                return ProbeOutcome::Failed {
                    reason: format!("tool reported an error: {err}"),
                };
            }
        }

        ProbeOutcome::Passed {
            output_len: data.len(),
            fuel_consumed: measurement.fuel_consumed,
        }
    }

    // ---------------------------------------------------------------
    // 回归测试
    // ---------------------------------------------------------------

    /// 对已部署工具运行自动化回归测试。
    ///
    /// 只执行 `spec.test_command` 声明的命令。旧实现会在没有声明时
    /// 自己拼一个 `cargo test --test {tool_id}_test`，跑不通还记成通过
    /// （"soft pass"）——于是「没有测试」和「测试全绿」在质量报告里完全
    /// 无法区分。现在没有 harness 就如实返回 `harness_available = false`。
    pub async fn run_regression_tests(
        &self,
        spec: &ToolSpec,
        _asset_id: &str,
    ) -> RegressionTestResult {
        let start = std::time::Instant::now();
        let tool_id = &spec.tool_id;

        let Some(test_cmd) = spec.test_command.as_deref().map(str::trim) else {
            info!(tool_id = %tool_id, "No test_command declared; skipping regression harness");
            return RegressionTestResult::without_harness(
                tool_id,
                "No test_command declared; nothing was executed".into(),
                start.elapsed().as_millis() as u64,
            );
        };

        if test_cmd.is_empty() {
            info!(tool_id = %tool_id, "Empty test_command; skipping regression harness");
            return RegressionTestResult::without_harness(
                tool_id,
                "test_command is empty; nothing was executed".into(),
                start.elapsed().as_millis() as u64,
            );
        }

        let mut failures = Vec::new();
        let mut total = 0u64;
        let mut passed = 0u64;

        total += 1;
        let unit_ok = match self
            .execution_manager
            .executor
            .test_executor
            .run_test(test_cmd, spec.workdir.as_deref())
            .await
        {
            Ok(result) if result.success => {
                passed += 1;
                info!(tool_id = %tool_id, command = %test_cmd, "Declared test command passed");
                true
            },
            Ok(result) => {
                let detail = result.error_summary.unwrap_or_else(|| {
                    format!("exit code {}; stderr: {}", result.exit_code, result.stderr)
                });
                failures.push(format!("Declared test command failed: {detail}"));
                warn!(tool_id = %tool_id, command = %test_cmd, %detail, "Declared test command failed");
                false
            },
            Err(e) => {
                failures.push(format!("Declared test command could not run: {e}"));
                warn!(tool_id = %tool_id, command = %test_cmd, error = %e, "Test harness unavailable");
                false
            },
        };

        RegressionTestResult {
            tool_id: tool_id.clone(),
            harness_available: true,
            // 这个标记必须来自执行过程的真实结果，不能从 failures 文本里
            // “嗅探”关键词——早期实现写成
            // `failures.iter().any(|f| f.contains("Unit test"))`，语义正好相反。
            unit_tests_passed: unit_ok,
            total_tests: total,
            passed,
            failed: total.saturating_sub(passed),
            duration_ms: start.elapsed().as_millis() as u64,
            failures,
        }
    }

    // ---------------------------------------------------------------
    // 质量评估
    // ---------------------------------------------------------------

    /// 从多个轴评估工具质量。
    /// 返回结构化报告，含总分（0.0 - 1.0）。
    ///
    /// 权重分配的依据是「证据强度」：行为探针是唯一直接证明工具可用的
    /// 信号，权重最高；测试通过率只在声明了 harness 时才有意义；
    /// 规范完整度既是加权项也是独立硬门禁。
    pub async fn evaluate_quality(
        &self,
        spec: &ToolSpec,
        regression: &RegressionTestResult,
        probe: &ProbeOutcome,
    ) -> QualityReport {
        let mut axes = Vec::new();
        let mut recommendations = Vec::new();
        let mut blockers = Vec::new();

        // 轴 1：行为探针
        let probe_score = match probe {
            ProbeOutcome::Passed { .. } => 1.0,
            ProbeOutcome::Failed { .. } => 0.0,
            // 没验证成不等于失败，但也绝不是通过；给中性分并给出建议。
            ProbeOutcome::Unavailable { .. } => 0.5,
        };
        axes.push(QualityAxis {
            name: "behavioral_probe".into(),
            score: probe_score,
            weight: 0.35,
        });

        // 轴 2：声明的测试命令通过率（无 harness 时给中性分，不是满分）
        let test_score = if regression.harness_available {
            regression.success_rate()
        } else {
            0.5
        };
        axes.push(QualityAxis {
            name: "test_coverage".into(),
            score: test_score,
            weight: 0.15,
        });

        // 轴 3：规范完整度
        let spec_score = spec_completeness_score(spec);
        axes.push(QualityAxis {
            name: "spec_completeness".into(),
            score: spec_score,
            weight: 0.25,
        });

        // 轴 4：稳定性 —— 探针通过且测试无失败才算稳
        let stability_score = match probe {
            ProbeOutcome::Passed { .. } if regression.failed == 0 => 0.95,
            ProbeOutcome::Passed { .. } => 0.7,
            ProbeOutcome::Unavailable { .. } => 0.5,
            ProbeOutcome::Failed { .. } => 0.1,
        };
        axes.push(QualityAxis {
            name: "stability".into(),
            score: stability_score,
            weight: 0.15,
        });

        // 轴 5：执行效率 —— 用探针测到的真实燃料消耗，而不是命令字符串长度
        let efficiency_score = match probe {
            ProbeOutcome::Passed {
                fuel_consumed: 0, ..
            } => 0.5,
            ProbeOutcome::Passed { fuel_consumed, .. } if *fuel_consumed < 10_000 => 1.0,
            ProbeOutcome::Passed { fuel_consumed, .. } if *fuel_consumed < 200_000 => 0.8,
            ProbeOutcome::Passed { .. } => 0.5,
            _ => 0.5,
        };
        axes.push(QualityAxis {
            name: "efficiency".into(),
            score: efficiency_score,
            weight: 0.10,
        });

        // 计算加权总分
        let overall_score: f64 = axes.iter().map(|a| a.score * a.weight).sum();

        // 生成建议
        match probe {
            ProbeOutcome::Failed { reason } => {
                blockers.push(format!("behavioral probe failed: {reason}"));
                recommendations.push(format!(
                    "Fix the behavioral failure before deployment: {reason}"
                ));
            },
            ProbeOutcome::Unavailable { .. } => recommendations.push(
                "Wire a measuring tool executor (wasm sandbox) so the probe can prove the tool runs"
                    .to_string(),
            ),
            ProbeOutcome::Passed { .. } => {},
        }
        if regression.harness_available && regression.failed > 0 {
            blockers.push(format!(
                "declared test command reported {} failing test(s)",
                regression.failed
            ));
        }
        if !regression.harness_available {
            recommendations.push("Declare a test_command to get regression coverage".to_string());
        }
        if regression.failed > 0 {
            recommendations.push("Fix failing tests before deployment to production".to_string());
        }
        if spec.success_criteria.trim().is_empty() {
            recommendations.push("Add explicit success criteria to the tool spec".to_string());
        }
        if overall_score < 0.5 {
            recommendations
                .push("Consider regenerating the tool with more detailed spec".to_string());
        }

        QualityReport {
            tool_id: spec.tool_id.clone(),
            overall_score,
            axes,
            unit_tests_passed: regression.unit_tests_passed,
            integration_tests_passed: probe.is_passed(),
            blockers,
            recommendations,
        }
    }

    // ---------------------------------------------------------------
    // 技能注册
    // ---------------------------------------------------------------

    /// 自动将已部署工具注册为 Noema 技能。
    /// 创建 SkillBundle 并通过 SkillStore 安装。
    pub async fn register_skill(&self, gap: &ToolGap, quality: &QualityReport) {
        info!(
            tool_id = %gap.suggested_tool_spec.tool_id,
            quality = quality.overall_score,
            "Registering tool as a skill"
        );

        let tool_id = &gap.suggested_tool_spec.tool_id;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

        // 构建技能元数据
        let metadata = SkillMetadata {
            id: format!("skill:{}:{}", tool_id.replace('/', "_"), now),
            name: tool_id
                .rsplit_once('/')
                .map(|(_, name)| name.to_string())
                .unwrap_or_else(|| tool_id.to_string()),
            version: "0.1.0".into(),
            author: "noema-self-programming".into(),
            description: gap.required_capability.clone(),
            tags: vec![
                "auto-generated".into(),
                "self-programming".into(),
                format!("quality:{:.0}", quality.overall_score * 100.0),
            ],
            created_at: now,
        };

        // 为工具创建最小化的 SOPGraphConfig
        let mut main_sop = noema_sop_model::SOPGraphConfig {
            nodes: vec![],
            edges: vec![],
        };
        main_sop.nodes.push(noema_sop_model::SOPNodeConfig {
            name: tool_id.clone(),
            kind: noema_sop_model::NodeKind::Wasm {
                tool_id: tool_id.clone(),
                fuel_limit: 1000,
                args: Vec::new(),
            },
        });

        let bundle = SkillBundle::new(metadata, main_sop);

        // 通过 SkillStore 注册
        if let Some(ref store) = self.skill_store {
            match store.install(bundle.clone()).await {
                Ok(()) => {
                    info!("Skill {} registered successfully", bundle.metadata.id);
                    self.notify(CognitiveEvent::ToolRegistered {
                        tool_id: tool_id.clone(),
                        skill_id: bundle.metadata.id.clone(),
                        score: quality.overall_score,
                    })
                    .await;
                },
                Err(e) => {
                    warn!("Failed to register skill {}: {}", bundle.metadata.id, e);
                },
            }
        } else {
            info!(
                "No SkillStore configured; skill registration skipped (tool_id: {})",
                tool_id
            );
        }
    }
}
