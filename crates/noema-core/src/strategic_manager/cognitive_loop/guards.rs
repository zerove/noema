//! 认知循环的执行守卫（Drop guard）与阶段成本观测。

use std::sync::Arc;
use std::time::Instant;

use crate::ExecutionStatus;

/// 执行结束后从 `active_executions` 移除条目。
///
/// 放在 `run_cognitive_loop` 栈上，靠 Drop 覆盖成功、`?` 提前返回和
/// panic 三类退出路径——手写在每个返回点必然漏掉其中之一。
pub(super) struct ActiveExecutionGuard {
    pub(super) map: Arc<dashmap::DashMap<String, ExecutionStatus>>,
    pub(super) key: String,
}

impl Drop for ActiveExecutionGuard {
    fn drop(&mut self) {
        self.map.remove(&self.key);
    }
}

/// 单个认知阶段的成本观测 guard：drop 时上报阶段耗时。
///
/// **作用域必须只覆盖一个阶段**。不能在同一个块里用同名 `let` 反复遮蔽
/// （`let _stage_guard = ...` 写四次）：Rust 的遮蔽不会提前 drop 旧值，
/// 四个 guard 会一起活到迭代结束，量到的都变成「阶段开始 → 迭代结束」。
/// 调用点因此用 `{ ... }` 块把每个 guard 夹在对应阶段内。
pub(super) struct CognitiveStageGuard<'a> {
    sop_id: &'a str,
    iteration: usize,
    stage: &'static str,
    started: Instant,
}

impl Drop for CognitiveStageGuard<'_> {
    fn drop(&mut self) {
        let elapsed = self.started.elapsed();
        noema_metrics::record_cognitive_stage(self.sop_id, self.stage, elapsed.as_secs_f64());
        tracing::debug!(
            sop_id = self.sop_id,
            iteration = self.iteration,
            stage = self.stage,
            duration_ms = elapsed.as_millis() as u64,
            "cognitive stage completed"
        );
    }
}

/// 开始观测一个认知阶段的耗时（guard 离开作用域时记录）。
pub(super) fn stage_cost_guard<'a>(
    sop_id: &'a str,
    iteration: usize,
    stage: &'static str,
) -> CognitiveStageGuard<'a> {
    CognitiveStageGuard {
        sop_id,
        iteration,
        stage,
        started: Instant::now(),
    }
}
