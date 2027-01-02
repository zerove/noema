//! 后台事件轮询与 `BgOp` 应用（以及各数据拉取入口）。

mod bg_ops;
mod fetch;

use crate::tui::dialog::Dialog;

use super::*;

impl App {
    pub(crate) fn process_events(&mut self) {
        let mut ops = Vec::new();
        if let Some(rx) = self.event_rx.as_mut() {
            while let Ok(op) = rx.try_recv() {
                ops.push(op);
            }
        }
        if let Some(rx) = self.team_event_rx.as_mut() {
            while let Ok(op) = rx.try_recv() {
                ops.push(op);
            }
        }
        if let Some(mut rx) = self.pending_op.take() {
            if let Ok(op) = rx.try_recv() {
                ops.push(op);
            } else {
                self.pending_op = Some(rx);
            }
        }
        if let Some(mut rx) = self.pending_dashboard_op.take() {
            if let Ok(op) = rx.try_recv() {
                ops.push(op);
            } else {
                self.pending_dashboard_op = Some(rx);
            }
        }
        if let Some(mut handle) = self.pending_dev.take() {
            while let Ok(op) = handle.asks.try_recv() {
                ops.push(op);
            }
            match handle.result.try_recv() {
                Ok(op) => {
                    // 该轮已结束：释放句柄。否则 dev 对话框再也无法启动下一次运行
                    // ——启动分支要求 `pending_dev` 为空。
                    ops.push(op);
                },
                Err(_) => {
                    self.pending_dev = Some(handle);
                },
            }
        }
        // 审批 broker（T2.2）：后台任务的工具审批请求 → 弹窗询问。
        let mut state_changed = !ops.is_empty();
        if self.pending_tool_approval.is_none() {
            if let Some(request) = crate::approval::take_pending() {
                self.pending_tool_approval = Some(request);
                self.dialog = Some(Dialog::ToolApproval);
                state_changed = true;
            }
        }
        for op in ops {
            self.apply_bg_op(op);
        }
        // #03 脏标记：本轮有后台状态变更则触发重绘。apply_bg_op 内部的
        // add_log/add_toast 已自行标脏，此处兜底覆盖只改字段未走日志的分支。
        if state_changed {
            self.mark_dirty();
        }
    }
}
