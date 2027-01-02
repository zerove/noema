//! 认知循环执行：预测（predict）→ 执行（execute）→ 反思（reflect）→ 演进（evolve）的循环。
//!
//! [`run_cognitive_loop`](StrategicManager::run_cognitive_loop) 编排整个循环；
//! 每个阶段被拆分为独立的辅助函数，使编排逻辑保持清晰，
//! 且每个阶段都可以独立演进。
//!
//! 模块拆分：
//! - `engine`：`CognitiveEngine` trait 与 `PreparedLogicalSimulation`；
//! - `run`：循环编排主体；
//! - `guards`：执行状态 / 阶段成本 Drop guard；
//! - `hooks`：迭代内副作用钩子（自编程、战略转移）；
//! - `phases`：predict / execute / reflect / evolve / hot_start 阶段实现；
//! - `support`：纯辅助函数。

#![allow(clippy::double_must_use)]

mod engine;
mod guards;
mod hooks;
mod phases;
mod run;
mod support;

pub use engine::{CognitiveEngine, PreparedLogicalSimulation};
pub use support::{effective_convergence_threshold, effective_max_iterations};

#[cfg(test)]
mod tests;
