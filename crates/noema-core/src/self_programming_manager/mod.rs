//! Noema 自编程循环的编排器。
//!
//! ## 能力
//! - **工具缺口解决**：生成 → 真实编译 → 静态/语义验证 → 行为探针 → 部署 → 回归 → 注册
//! - **自动回归测试**：只运行 spec 里声明的测试命令，没有就如实报告「无 harness」
//! - **质量评估**：多轴质量评分（行为探针、测试通过率、规范完整度、稳定性、效率）
//! - **自动化技能注册**：将已部署工具打包为 SkillBundle 并注册到
//!   SkillStore，使系统能够发现它们
//!
//! ## 为什么每一步都必须有真实证据
//! 早期实现里编译是 mock、`unit_tests_passed` 恒为 `true`、回归失败被
//! 「soft pass」吞掉，于是自编程循环永远成功——即使产物根本不能被沙箱加载。
//! 现在每道关卡都要求可验证的证据：rustc 真的产出 wasm、模块真的导出
//! `memory` + `execute`、沙箱真的执行一次并返回可用载荷。任何一步拿不到
//! 证据，就当作失败并重试，绝不算通过。

#![allow(clippy::double_must_use)]
use crate::ExecutionManager;
use noema_intel::{ToolCoder, WasmCompiler};
use noema_mem::SkillStore;
use noema_sop_model::CognitiveEvent;
use noema_tool_spec::ToolSpec;
use std::sync::Arc;
use tokio::sync::mpsc;

/// 行为探针允许消耗的燃料上限。
pub const PROBE_FUEL_LIMIT: u64 = 1_000_000;

/// 行为探针的结论。
///
/// 「拿不到证据」与「证据表明失败」是两件事，必须分开：
/// 前者说明环境没有能力验证（例如默认执行器不是 WASM 沙箱），
/// 后者说明工具真的跑不通。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// 沙箱真实执行成功，返回了非空、非错误载荷。
    Passed {
        /// 输出字节数。
        output_len: usize,
        /// 沙箱报告的燃料消耗（0 表示执行器未计量）。
        fuel_consumed: u64,
    },
    /// 沙箱调用失败，或返回了错误载荷。
    Failed {
        /// 面向人的失败原因。
        reason: String,
    },
    /// 没有能证明「真的在沙箱里跑过」的执行器，无法验证行为。
    Unavailable {
        /// 为什么无法验证。
        reason: String,
    },
}

impl ProbeOutcome {
    /// 是否拿到了「工具可用」的正面证据。
    pub fn is_passed(&self) -> bool {
        matches!(self, Self::Passed { .. })
    }

    /// 单行描述，用于日志与回灌给代码生成器。
    pub fn describe(&self) -> String {
        match self {
            Self::Passed {
                output_len,
                fuel_consumed,
            } => {
                format!("probe passed ({output_len} bytes, {fuel_consumed} fuel)")
            },
            Self::Failed { reason } => format!("probe failed: {reason}"),
            Self::Unavailable { reason } => format!("probe unavailable: {reason}"),
        }
    }
}

/// 单个质量评分轴。
#[derive(Debug, Clone)]
pub struct QualityAxis {
    pub name: String,
    pub score: f64,
    pub weight: f64,
}

/// 质量评估的结果。
#[derive(Debug, Clone)]
pub struct QualityReport {
    pub tool_id: String,
    pub overall_score: f64,
    pub axes: Vec<QualityAxis>,
    pub unit_tests_passed: bool,
    pub integration_tests_passed: bool,
    /// 阻止自动注册的硬失败（行为探针失败、声明的测试失败）。
    ///
    /// 加权总分可以「用其他轴补回来」，但这两类失败是**证据层面的否定**，
    /// 不允许被规范完整度或效率分抵消。
    pub blockers: Vec<String>,
    pub recommendations: Vec<String>,
}

/// 技能注册的最低加权总分。
pub const REGISTRATION_MIN_OVERALL: f64 = 0.6;
/// 技能注册的最低规范完整度。
///
/// 规范完整度是**硬前置条件**而非仅参与加权：一个没有 `success_criteria`
/// 的工具无法被判定“是否正确”，即使测试恰好通过也不应自动注册为技能。
pub const REGISTRATION_MIN_SPEC: f64 = 0.8;

impl QualityReport {
    /// 取某个轴的分值（轴缺失时返回 0.0）。
    pub fn axis_score(&self, name: &str) -> f64 {
        self.axes.iter().find(|a| a.name == name).map(|a| a.score).unwrap_or(0.0)
    }

    /// 规范完整度轴分值。
    pub fn spec_completeness(&self) -> f64 {
        self.axis_score("spec_completeness")
    }

    /// 是否达到自动注册为技能的门槛。
    ///
    /// 需同时满足：没有硬失败（[`QualityReport::blockers`] 为空）、
    /// 加权总分 ≥ [`REGISTRATION_MIN_OVERALL`]、
    /// 规范完整度 ≥ [`REGISTRATION_MIN_SPEC`]。
    pub fn meets_registration_bar(&self) -> bool {
        self.blockers.is_empty()
            && self.overall_score >= REGISTRATION_MIN_OVERALL
            && self.spec_completeness() >= REGISTRATION_MIN_SPEC
    }

    /// 未达标的原因（达标时返回 `None`），用于日志与用户可见诊断。
    pub fn rejection_reason(&self) -> Option<String> {
        if !self.blockers.is_empty() {
            return Some(format!("hard failure: {}", self.blockers.join("; ")));
        }
        if self.overall_score < REGISTRATION_MIN_OVERALL {
            return Some(format!(
                "overall score {:.3} below {:.1}",
                self.overall_score, REGISTRATION_MIN_OVERALL
            ));
        }
        let spec = self.spec_completeness();
        if spec < REGISTRATION_MIN_SPEC {
            return Some(format!(
                "spec completeness {spec:.2} below {REGISTRATION_MIN_SPEC:.1} \
                 (add success_criteria and an input/output contract)"
            ));
        }
        None
    }
}

/// 规范完整度评分（纯函数，供 `evaluate_quality` 与测试共用）。
///
/// 分级语义：
/// - 无 `required_capability` → 0.0（规范没有说明“要做什么”）
/// - 无 `success_criteria` → 0.2（无法判定“做对了没有”）
/// - 输入/输出契约不是对象 → 0.5（下游无法按字段绑定参数）
/// - 三者齐备 → 0.9
pub fn spec_completeness_score(spec: &ToolSpec) -> f64 {
    if spec.required_capability.trim().is_empty() {
        return 0.0;
    }
    if spec.success_criteria.trim().is_empty() {
        return 0.2;
    }
    if !spec.expected_input.is_object() || !spec.expected_output.is_object() {
        return 0.5;
    }
    0.9
}

/// 回归测试执行的结果。
///
/// 只有 `spec.test_command` 声明的命令会真的被执行；没有声明时
/// `harness_available = false`，`total_tests = 0`。**不存在**「没测试算通过」
/// 这种状态——那正是旧实现让质量门禁形同虚设的原因。
#[derive(Debug, Clone)]
pub struct RegressionTestResult {
    pub tool_id: String,
    /// 是否真的跑过声明的测试命令。
    pub harness_available: bool,
    /// 声明的测试命令是否通过（没有 harness 时恒为 `false`）。
    pub unit_tests_passed: bool,
    pub total_tests: u64,
    pub passed: u64,
    pub failed: u64,
    pub duration_ms: u64,
    pub failures: Vec<String>,
}

impl RegressionTestResult {
    /// 通过率。
    ///
    /// `total_tests == 0` 时返回 1.0 —— 语义是「没有证据表明失败」，
    /// 而不是「已验证通过」。判断质量时请结合 [`Self::harness_available`]，
    /// 不要把这个值当作满分证据。
    pub fn success_rate(&self) -> f64 {
        if self.total_tests == 0 {
            return 1.0;
        }
        self.passed as f64 / self.total_tests as f64
    }

    /// 没有 harness 的空结果。
    fn without_harness(tool_id: &str, reason: String, duration_ms: u64) -> Self {
        Self {
            tool_id: tool_id.to_string(),
            harness_available: false,
            unit_tests_passed: false,
            total_tests: 0,
            passed: 0,
            failed: 0,
            duration_ms,
            failures: vec![reason],
        }
    }
}

/// Self Programming Manager.
pub struct SelfProgrammingManager {
    pub coder: ToolCoder,
    pub compiler: WasmCompiler,
    pub verifier: noema_intel::ToolVerifier,
    pub execution_manager: Arc<ExecutionManager>,
    pub knowledge_manager: Arc<noema_knowledge::AssetManager>,
    pub skill_store: Option<Arc<SkillStore>>,
    pub event_tx: parking_lot::Mutex<Option<mpsc::UnboundedSender<CognitiveEvent>>>,
}

/// 在 Drop 时解除 [`SelfProgrammingManager::bind_event_sender`] 绑定的守卫。
pub struct EventSenderBinding {
    manager: Arc<SelfProgrammingManager>,
    tx: mpsc::UnboundedSender<CognitiveEvent>,
}

impl Drop for EventSenderBinding {
    fn drop(&mut self) {
        let mut guard = self.manager.event_tx.lock();
        if guard.as_ref().is_some_and(|current| current.same_channel(&self.tx)) {
            *guard = None;
        }
    }
}

mod manager;

pub use noema_tool_spec::PresetToolTemplates;

// ---------------------------------------------------------------
// 测试
// ---------------------------------------------------------------

#[cfg(test)]
#[cfg(test)]
mod tests;
