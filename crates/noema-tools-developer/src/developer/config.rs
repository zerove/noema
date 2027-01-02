//! `Developer` 构造器、配置项与审批闸。

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use noema_tools_llm_contract::LlmClient;

use crate::types::DevStep;
use crate::{DevApprover, Developer};

use super::gates::dev_tool_id;

impl Developer {
    /// New.
    pub fn new(llm: Arc<dyn LlmClient>) -> Self {
        Self {
            llm,
            checkpoint_dir: None,
            enable_wisdom: false,
            interrupt: Arc::new(AtomicBool::new(false)),
            approver: None,
            final_verification: None,
            final_fix_attempts: 2,
        }
    }

    /// Enable wisdom/notepads integration: auto-inject past knowledge and record outcomes.
    pub fn with_wisdom(mut self) -> Self {
        self.enable_wisdom = true;
        self
    }

    /// Enable checkpoint-based resume: saves progress after each step.
    pub fn with_checkpoint<P: AsRef<Path>>(mut self, dir: P) -> Self {
        self.checkpoint_dir = Some(dir.as_ref().to_path_buf());
        self
    }

    /// Enable cancellation: setting the flag interrupts the run at a step boundary.
    ///
    /// MVP（T2.1）：中断即「前端设置 flag → 循环在步骤边界检查 → 保存 checkpoint → 返回 Cancelled」。
    /// 恢复仍复用 [`Developer::develop`] 的 `resume` 参数（checkpoint 加载 + 跳过已完成 step）。
    pub fn with_interrupt(mut self, flag: Arc<AtomicBool>) -> Self {
        self.interrupt = flag;
        self
    }

    /// Enable the approval gate: tool execution asks the approver before running.
    pub fn with_approval_handler(mut self, approver: Arc<dyn DevApprover>) -> Self {
        self.approver = Some(approver);
        self
    }

    /// 设置客观验收命令（最终闸门），例如 `cargo clippy -- -D warnings`。
    ///
    /// 步骤的 `verification` 由模型自选，可能与用户目标不一致；该命令是唯一
    /// 客观判据：未通过则整体判 [`DevOverallStatus::Failed`]。
    pub fn with_final_verification(mut self, command: impl Into<String>) -> Self {
        self.final_verification = Some(command.into());
        self
    }

    /// 最终闸门失败后的自动修复尝试次数（默认 2，0 表示只判定不修复）。
    pub fn with_final_fix_attempts(mut self, attempts: usize) -> Self {
        self.final_fix_attempts = attempts;
        self
    }

    /// Approval gate for a step action (T2.1 MVP).
    ///
    /// Returns `Ok(true)` to execute, `Ok(false)` to deny.
    ///
    /// 所有动作都经 `dev_tool_id` 映射到统一权限体系的 tool_id，**没有例外**：
    /// `ComplexChange` 曾因映射不到而整体绕过审批闸（deny 规则拦不住它），
    /// 现在映射为 `builtin:file_edit`，与普通编辑走同一套规则。
    pub(super) async fn approve_step(&self, step: &DevStep) -> Result<bool, String> {
        let Some(approver) = self.approver.as_ref() else {
            return Ok(true);
        };
        let Some(tool_id) = dev_tool_id(&step.action) else {
            return Ok(true);
        };
        let action_json = serde_json::to_value(&step.action).map_err(|e| e.to_string())?;
        let allowed = approver.approve(tool_id, &action_json).await.map_err(|e| e.to_string())?;
        Ok(allowed)
    }
}

// --- Internal helper for checkpoint path (not public) ---
impl Developer {
    pub(super) fn with_checkpoint_path(self, dir: Option<PathBuf>) -> Self {
        Self {
            checkpoint_dir: dir,
            ..self
        }
    }
}
