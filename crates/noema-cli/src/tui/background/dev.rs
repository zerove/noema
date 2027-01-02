//! `dev` 后台任务生成器。

use std::path::PathBuf;

use super::*;
use crate::bridge::BridgeClient;

/// T2.1 MVP：开发 Agent 运行句柄。
///
/// - `result`：任务最终结果（`DevResult`）接收端。
/// - `asks`：任务等待用户审批时下发的 `DevAsk` 消息队列。
/// - `answer`：审批应答通道（TUI → 任务）。
pub struct DevRunHandle {
    pub result: tokio::sync::oneshot::Receiver<BgOp>,
    pub asks: tokio::sync::mpsc::UnboundedReceiver<BgOp>,
    pub answer: tokio::sync::mpsc::UnboundedSender<bool>,
    /// 中断标志（T2.1 MVP）：TUI 置位后，开发循环在步骤边界返回 `Cancelled`。
    pub interrupt: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// T2.1 MVP：开发 Agent 审批 approver。
///
/// 判定走**统一权限体系**（T2.2）：先按 `CliPermission` 规则（glob / 危险默认 ask）
/// 判定 —— 命中 allow/deny 直接放行/拒绝并写审计；只有需要人工确认（Ask）时才
/// 向 TUI 下发 `DevAsk` 弹窗，等待用户应答。
///
/// 应答通道关闭（用户已离开）视为拒绝（fail-safe）。
pub(super) struct DevAskApprover {
    pub(super) ask: tokio::sync::mpsc::UnboundedSender<BgOp>,
    pub(super) answer: tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<bool>>,
    pub(super) perms: crate::permission::CliPermission,
}

#[async_trait::async_trait]
impl crate::tools::developer::DevApprover for DevAskApprover {
    async fn approve(&self, tool_id: &str, action: &serde_json::Value) -> Result<bool, String> {
        use crate::permission::Decision;

        // M2.2 命令内容护栏：灾难性 shell 命令直接拒绝（不进入审批弹窗）。
        if crate::tools::permissions::is_shell_tool_name(tool_id) {
            let command = action
                .get("params")
                .and_then(|p| p.get("command"))
                .or_else(|| action.get("command"))
                .and_then(|c| c.as_str());
            if let Some(command) = command {
                if let Some(hit) =
                    crate::tools::permissions::detect_dangerous_shell_command(command)
                {
                    let decision = crate::permission::PermissionDecision {
                        decision: Decision::Deny,
                        source: crate::permission::DecisionSource::Rule(format!(
                            "guardrail:{}",
                            hit.pattern
                        )),
                    };
                    self.perms.record_decision(tool_id, &decision, "guardrail-denied");
                    return Ok(false);
                }
            }
        }

        let decision = self.perms.evaluate(tool_id);
        match decision.decision {
            Decision::Allow => {
                self.perms.record_decision(tool_id, &decision, "allowed");
                return Ok(true);
            },
            Decision::Deny => {
                self.perms.record_decision(tool_id, &decision, "denied");
                return Ok(false);
            },
            Decision::Ask => {},
        }

        let _ = self.ask.send(crate::tui::background::BgOp::DevAsk {
            tool_id: tool_id.to_string(),
        });
        let mut answer = self.answer.lock().await;
        let answered =
            answer.recv().await.ok_or_else(|| "dev approval channel closed".to_string())?;
        self.perms.record_decision(
            tool_id,
            &decision,
            if answered {
                "asked-approved"
            } else {
                "asked-denied"
            },
        );
        Ok(answered)
    }
}

/// 派生 dev 运行的 checkpoint 目录（按目标区分）。
///
/// 同一目标的中断与恢复必须落在同一目录（resume 才能读到 checkpoint）；
/// 不同目标必须隔离 —— 否则 A 的 checkpoint 会被 B 覆盖，恢复 A 时按 B 的
/// 已完成步骤跳过，造成「跳过了没做过的步骤」。
///
/// TUI（`spawn_dev_agent`）与命令行 `dev --resume` 共用同一派生规则，
/// 保证同一目标在两种入口间中断后仍能互相恢复。
pub fn dev_checkpoint_dir(goal: &str) -> std::path::PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    goal.hash(&mut hasher);
    let digest = hasher.finish();
    let slug: String = goal
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    let slug = if slug.is_empty() {
        "goal".to_string()
    } else {
        slug
    };
    std::env::temp_dir().join("noema_dev_agent").join(format!("{slug}-{digest:016x}"))
}

/// 统一权限加载（纯函数，可测）：加载规则、挂同目录审计路径；
/// 加载失败（规则文件 JSON 损坏 / 未知 permission 取值 / 读失败）时回退为空规则
/// （与此前 `unwrap_or_default()` 静默回退语义一致），但返回含路径与原始错误的
/// 告警文案。无文件时 `load_with_data_dir` 本就返回 Ok 空规则，不产生告警。
///
/// 三处生产点共用本函数（`main.rs` 非 TUI 路径、`tui/mod.rs` TUI 主路径、
/// 开发代理后台 `dev_permissions`），仅呈现通道不同。告警文案同时给出数据目录与
/// 当前工作目录两个候选规则文件路径（`{err:#}` 的 anyhow 上下文链不携带具体文件
/// 名，即便其包含路径也与两处候选一并给出，不丢信息）。
pub fn load_permissions_with_warning(
    data_dir: &std::path::Path,
) -> (crate::permission::CliPermission, Option<String>) {
    let data_file = data_dir.join(".noema-permissions.json");
    let cwd_file = std::path::PathBuf::from(".").join(".noema-permissions.json");
    match crate::permission::CliPermission::load_with_data_dir(data_dir) {
        Ok(perms) => (
            perms.with_audit_path(data_dir.join("audit").join("permissions.jsonl")),
            None,
        ),
        Err(err) => (
            crate::permission::CliPermission::default()
                .with_audit_path(data_dir.join("audit").join("permissions.jsonl")),
            Some(format!(
                "权限规则加载失败，已回退为空规则（deny 等规则不生效）：{err:#}；候选规则文件：{}、{}",
                data_file.display(),
                cwd_file.display()
            )),
        ),
    }
}

/// 开发代理权限构造（与主路径同口径）：优先数据目录规则文件并挂同目录审计路径。
///
/// 本函数在后台线程构造（`spawn_dev_agent`），其 `ask_tx` 通道仅有弹窗提醒
/// （`DevAsk`）与结果回传（`DevResult`）两类消息，无日志通道（`BgOp::BridgeCmd`
/// 属于其他 `spawn_*` 独立 oneshot，不经 `DevRunHandle`）。向两类既有消息硬塞告警
/// 会污染弹窗触发或报告内容，故后台线程降级为 `eprintln!(warning:)`：同为
/// bin 进程的 stderr，消息仍可见，只是 TUI 绘制期可能被 ratatui 覆盖（stderr 与
/// stdout 共用同一终端时）。
pub(super) fn dev_permissions(data_dir: &std::path::Path) -> crate::permission::CliPermission {
    let (perms, warning) = load_permissions_with_warning(data_dir);
    if let Some(warning) = warning {
        eprintln!("warning: {warning}");
    }
    perms
}

/// 启动运行开发代理并返回格式化报告的后台任务。
///
/// T2.1 MVP：同时接线 checkpoint（支持 resume）、中断标志与审批闸（`DevApprover`）。
pub fn spawn_dev_agent(
    config: noema_config::Config,
    goal: String,
    context: String,
    parallel: bool,
    resume: bool,
    verify_cmd: Option<String>,
    verify_fix_attempts: Option<usize>,
    data_dir: PathBuf,
) -> DevRunHandle {
    let (tx, result) = tokio::sync::oneshot::channel();
    let (ask_tx, asks) = tokio::sync::mpsc::unbounded_channel::<BgOp>();
    let (answer_tx, answer_rx) = tokio::sync::mpsc::unbounded_channel::<bool>();
    let interrupt = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let interrupt_task = interrupt.clone();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let config = std::sync::Arc::new(std::sync::RwLock::new(config));
        // TUI `/dev`：优先使用 UI 传入值；未提供时回退配置（含 env 覆盖）默认值。
        let cfg_verify_cmd = config
            .read()
            .ok()
            .map(|c| c.dev.verify_cmd.trim().to_string())
            .filter(|s| !s.is_empty());
        let cfg_verify_fix_attempts =
            config.read().ok().map(|c| c.dev.verify_fix_attempts).filter(|&n| n > 0);
        let llm: std::sync::Arc<dyn crate::tools::metis::LlmClient> =
            std::sync::Arc::new(crate::tools::llm::DynamicLlmClient::new(config.clone()));
        let verify_cmd = verify_cmd
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or(cfg_verify_cmd)
            .or_else(|| {
                std::env::var("NOEMA_DEV_VERIFY_CMD")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            });
        let verify_fix_attempts = verify_fix_attempts
            .filter(|&n| n > 0)
            .or(cfg_verify_fix_attempts)
            .or_else(|| {
                std::env::var("NOEMA_DEV_VERIFY_FIX_ATTEMPTS")
                    .ok()
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .filter(|&n| n > 0)
            })
            .or(if verify_cmd.is_some() { Some(2) } else { None });
        let mut developer = crate::tools::developer::Developer::new(llm)
            .with_checkpoint(dev_checkpoint_dir(&goal))
            .with_interrupt(interrupt_task)
            .with_approval_handler(std::sync::Arc::new(DevAskApprover {
                ask: ask_tx,
                answer: tokio::sync::Mutex::new(answer_rx),
                // 统一权限体系：dev 的工具调用同样受 glob 规则 / 危险默认 / 审计约束
                perms: dev_permissions(&data_dir),
            }));
        if let Some(cmd) = verify_cmd {
            developer = developer.with_final_verification(cmd);
            if let Some(attempts) = verify_fix_attempts {
                developer = developer.with_final_fix_attempts(attempts);
            }
        }
        let goal_c = goal.clone();
        match developer.develop(&goal, &context, parallel, resume).await {
            Ok(report) => {
                let formatted = crate::tools::developer::format_report(&report);
                let success =
                    report.overall_status == crate::tools::developer::DevOverallStatus::Success;
                let _ = tx.send(BgOp::DevResult {
                    goal: goal_c,
                    report: formatted,
                    success,
                });
            },
            Err(e) => {
                let _ = tx.send(BgOp::DevResult {
                    goal: goal_c,
                    report: format!("Development agent failed:\n{e}"),
                    success: false,
                });
            },
        }
    });
    DevRunHandle {
        result,
        asks,
        answer: answer_tx,
        interrupt,
    }
}

/// Spawn approve proposal.
pub fn spawn_approve_proposal(
    client: Option<crate::bridge::BridgeClient>,
    bridge_address: String,
    proposal_id: String,
    reviewer: String,
) -> tokio::sync::oneshot::Receiver<BgOp> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // usage-scope: no-llm:non_llm_task
    tokio::spawn(async move {
        let result = async {
            let mut client = match client {
                Some(c) => c,
                None => BridgeClient::connect(&bridge_address)
                    .await
                    .map_err(|e| format!("connect: {e}"))?,
            };
            let args = serde_json::json!({
                "proposal_id": proposal_id,
                "reviewer": reviewer,
            });
            client
                .execute_tool("strategic:approve_proposal", &args.to_string())
                .await
                .map_err(|e| format!("approve: {e}"))
        }
        .await;
        let _ = tx.send(match result {
            Ok(_) => BgOp::BridgeCmd {
                entries: vec![crate::tui::LogEntry::Success(
                    "Proposal approved".to_string(),
                )],
            },
            Err(e) => BgOp::BridgeCmd {
                entries: vec![crate::tui::LogEntry::Error(format!("Approve failed: {e}"))],
            },
        });
    });
    rx
}
