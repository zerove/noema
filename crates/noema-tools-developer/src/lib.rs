//! Autonomous development agent.
//!
//! LLM-driven planning, step execution, verification, and checkpoint-based resume.
//!
//! ## Sub-modules
//! - [`types`]: Shared types (DevAction, DevStep, DevelopmentPlan, etc.).
//! - `plan_parsing`: 宽松的计划解析兜底（弱模型经常漏字段/用错变体）。
//! - `developer`: `Developer` 方法按职责拆分的实现（config / plan / execute /
//!   checkpoint / develop）与辅助函数（gates / parsing）。

pub mod plan_parsing;
pub mod types;

pub use types::{
    DevAction, DevCheckpoint, DevOverallStatus, DevStep, DevelopmentPlan, DevelopmentReport,
    FinalVerification, StepResult, StepStatus, VerificationMethod,
};

pub use developer::gates::format_report;
pub use developer::parsing::{
    deleted_public_apis, merge_missing_public_apis, public_api_signatures,
};

mod developer;

use noema_tools_llm_contract::LlmClient;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

/// 在阻塞线程池执行同步文件 I/O 或子进程，避免占用 tokio 工作线程。
async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    // usage-scope: no-llm:file-io/command helper offloads blocking work, no LLM usage
    tokio::task::spawn_blocking(f).await.map_err(|e| format!("blocking task failed: {e}"))
}

/// 审批闸点（T2.1 MVP）：工具执行前询问用户是否放行。
///
/// MVP 阶段由 TUI 侧注入（审批待确认态 → `approve` 放行/拒绝）；
/// `approve` 内部应 fail-safe（异常/未接待视为拒绝）。
#[async_trait]
pub trait DevApprover: Send + Sync {
    /// 返回 `true` = 放行 / `false` = 拒绝。
    async fn approve(&self, tool_id: &str, _action: &Value) -> Result<bool, String>;
}

/// Developer.
pub struct Developer {
    llm: Arc<dyn LlmClient>,
    checkpoint_dir: Option<PathBuf>,
    enable_wisdom: bool,
    interrupt: Arc<AtomicBool>,
    approver: Option<Arc<dyn DevApprover>>,
    /// 客观验收命令（`dev --verify-cmd`）。
    ///
    /// 步骤的 `verification` 由**模型自选**，可能与用户目标不一致 —— 例如目标是
    /// 「clippy -D warnings 通过」，模型却声明 `CargoCheck`（警告不是错误 → 通过），
    /// 于是「全部步骤成功」而目标其实没达成。这里提供一条用户给定的命令作为最终闸门：
    /// 未通过则带着输出重试有界次数，仍不通过则整体状态判 Failed。
    final_verification: Option<String>,
    /// 最终闸门的自动修复尝试次数（默认 2）。
    final_fix_attempts: usize,
}

#[cfg(test)]
#[path = "developer_tests.rs"]
mod tests;
