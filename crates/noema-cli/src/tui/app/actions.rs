use super::*;

impl App {
    /// 标记需要重绘（#03）：状态变更后主循环下一帧将重新绘制。
    pub(crate) fn mark_dirty(&mut self) {
        self.needs_redraw = true;
    }

    /// 读取并清除脏标记：返回 true 表示本帧需要绘制。
    pub(crate) fn take_dirty(&mut self) -> bool {
        let was = self.needs_redraw;
        self.needs_redraw = false;
        was
    }

    pub(crate) fn add_log(&mut self, entry: LogEntry) {
        self.log.push(entry);
        if self.log.len() > MAX_LOG_ENTRIES {
            let excess = self.log.len() - MAX_LOG_ENTRIES;
            self.log.drain(..excess);
            self.scroll = self.scroll.saturating_sub(excess);
        }
        self.scroll = self.log.len().saturating_sub(1);
        self.mark_dirty();
    }

    /// 应答开发 Agent 的待审批工具调用（T2.1 MVP）。
    ///
    /// `approve = true` 放行，`false` 拒绝；应答后清除待审批状态。
    pub(crate) fn dev_answer(&mut self, approve: bool) {
        if let Some(handle) = self.pending_dev.as_ref() {
            let _ = handle.answer.send(approve);
        }
        self.dev_ask = None;
    }

    /// 中断开发 Agent 运行（T2.1 MVP）。    ///
    /// 置位中断标志（任务在步骤边界返回 `Cancelled` 并保留 checkpoint），
    /// UI 切到恢复入口（`Resume` 焦点 + `dev_resume`）。
    pub(crate) fn dev_interrupt(&mut self) {
        if let Some(handle) = self.pending_dev.as_ref() {
            handle.interrupt.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        // 释放句柄：被中断的那一轮会在下一个步骤边界自行返回 Cancelled，
        // 其结果通道随后无人接收；提前释放可让用户立即启动恢复运行。
        self.pending_dev = None;
        self.dev_ask = None;
        self.dev_status = "idle".into();
        self.dev_focus = DevFocus::Resume;
        self.dev_resume = true;
        self.add_log(LogEntry::Warn(
            "Dev agent interrupted (resume available)".into(),
        ));
    }

    /// 应答工具调用审批（T2.2）：放行 / 拒绝后关闭弹窗。
    pub(crate) fn answer_tool_approval(&mut self, approve: bool) {
        if let Some(request) = self.pending_tool_approval.take() {
            let tool = request.tool.clone();
            request.respond(approve);
            if approve {
                self.add_log(LogEntry::Success(format!("Approved tool call: {tool}")));
            } else {
                self.add_log(LogEntry::Warn(format!("Denied tool call: {tool}")));
            }
        }
        if matches!(self.dialog, Some(Dialog::ToolApproval)) {
            self.dialog = None;
        }
    }

    pub(crate) fn add_toast(&mut self, kind: ToastKind, message: impl Into<String>) {
        self.toasts.push(Toast::new(kind, message));
        if self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
        self.mark_dirty();
    }

    /// 过期通知清理：真正移除条目时才标脏（#03），无过期时不触发重绘。
    pub(crate) fn prune_expired_toasts(&mut self) {
        let before = self.toasts.len();
        self.toasts.retain(|t| t.created_at.elapsed() < TOAST_DURATION);
        if self.toasts.len() != before {
            self.mark_dirty();
        }
    }

    pub(crate) fn perform_search(&mut self) {
        let q = self.search_query.to_lowercase();
        self.search_results.clear();
        self.search_idx = 0;
        if q.is_empty() || self.search_query.is_empty() {
            return;
        }
        if let Some(ref session) = self.session_detail {
            for (i, msg) in session.messages.iter().enumerate() {
                if msg.content.to_lowercase().contains(&q) {
                    self.search_results.push(i);
                }
            }
        }
        self.scroll_to_search_match();
    }

    fn scroll_to_search_match(&mut self) {
        if self.search_results.is_empty() {
            return;
        }
        let idx =
            self.search_results[self.search_idx.min(self.search_results.len().saturating_sub(1))];
        self.selected_msg = Some(idx);
        if let Some(ref detail) = self.session_detail {
            let mut line = 0usize;
            for (i, msg) in detail.messages.iter().enumerate() {
                if i >= idx {
                    break;
                }
                line += 1; // header
                line += msg.content.lines().count().max(1); // content
                line += 1; // spacing
            }
            self.session_detail_scroll = line.saturating_sub(2);
        } else {
            self.session_detail_scroll = 0;
        }
    }

    pub(crate) fn next_search_match(&mut self) {
        if self.search_results.is_empty() {
            return;
        }
        self.search_idx = (self.search_idx + 1) % self.search_results.len();
        self.scroll_to_search_match();
    }

    pub(crate) fn prev_search_match(&mut self) {
        if self.search_results.is_empty() {
            return;
        }
        self.search_idx = if self.search_idx == 0 {
            self.search_results.len().saturating_sub(1)
        } else {
            self.search_idx - 1
        };
        self.scroll_to_search_match();
    }

    // ── 待办 ────────────────────────────────────
    pub(crate) fn refresh_todos(&mut self) {
        if !self.todo_dirty {
            return;
        }
        let db = self.data_dir.join("todos.json");
        self.todo_items = crate::tools::todo_list(&db, None).unwrap_or_default();
        self.todo_sel = self.todo_sel.min(self.todo_items.len().saturating_sub(1));
        self.todo_dirty = false;
    }

    /// 切换高亮 todo 项的状态（Pending → InProgress → Completed → Pending）。
    ///
    /// 这是状态切换的唯一实现：`dialog/handlers.rs` 的按键处理调用本方法，
    /// 不再另有一份重复的切换逻辑。
    pub(crate) fn toggle_todo_status(&mut self) {
        if self.todo_items.is_empty() {
            return;
        }
        let db = self.data_dir.join("todos.json");
        let item = &self.todo_items[self.todo_sel];
        let new_status = match item.status {
            crate::tools::TodoStatus::Pending => crate::tools::TodoStatus::InProgress,
            crate::tools::TodoStatus::InProgress => crate::tools::TodoStatus::Completed,
            crate::tools::TodoStatus::Completed => crate::tools::TodoStatus::Pending,
            crate::tools::TodoStatus::Cancelled => crate::tools::TodoStatus::Pending,
        };
        if crate::tools::todo_update(&db, &item.id, None, Some(new_status.clone()), None).is_ok() {
            self.todo_dirty = true;
            self.add_toast(ToastKind::Success, format!("Todo: {:?}", new_status));
        }
    }

    // ── 会话 ─────────────────────────────────
    pub(crate) fn refresh_sessions(&mut self) {
        if !self.session_dirty {
            return;
        }
        let db = self.data_dir.join("sessions.json");
        match crate::tools::session_list(&db) {
            Ok(sessions) => self.sessions = sessions,
            Err(e) => self.add_log(LogEntry::Error(format!("Failed to list sessions: {e}"))),
        }
        self.session_sel = self.session_sel.min(self.sessions.len().saturating_sub(1));
        self.session_dirty = false;
    }

    pub(crate) fn filtered_sessions(&self) -> Vec<usize> {
        if self.session_filter.is_empty() {
            return (0..self.sessions.len()).collect();
        }
        let q = self.session_filter.to_lowercase();
        self.sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| s.name.to_lowercase().contains(&q) || s.id.contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    pub(crate) fn select_session(&mut self) {
        if self.sessions.is_empty() {
            return;
        }
        let filtered = self.filtered_sessions();
        if filtered.is_empty() {
            return;
        }
        let idx = filtered[self.session_sel.min(filtered.len().saturating_sub(1))];
        let db = self.data_dir.join("sessions.json");
        let id = &self.sessions[idx].id;
        match crate::tools::session_get(&db, id) {
            Ok(session) => {
                self.set_session_detail(Some(session));
            },
            Err(e) => self.add_log(LogEntry::Error(format!("Failed to load session {id}: {e}"))),
        }
        self.session_detail_scroll = usize::MAX; // auto-scroll to latest messages
        self.boulder_dirty = true;
    }

    pub(crate) fn delete_session(&mut self) {
        let filtered = self.filtered_sessions();
        if filtered.is_empty() {
            return;
        }
        let idx = filtered[self.session_sel.min(filtered.len().saturating_sub(1))];
        let db = self.data_dir.join("sessions.json");
        let id = self.sessions[idx].id.clone();
        if self.confirm_delete.as_deref() == Some(&id) {
            match crate::tools::session_delete(&db, &id) {
                Ok(_) => {
                    self.add_log(LogEntry::Info(format!("Deleted session {id}")));
                    self.session_dirty = true;
                    self.session_sel = self.session_sel.saturating_sub(1);
                },
                Err(e) => self.add_log(LogEntry::Error(format!(
                    "Failed to delete session {id}: {e}"
                ))),
            }
            self.confirm_delete = None;
        } else {
            self.confirm_delete = Some(id);
            self.add_log(LogEntry::Warn("Press Delete again to confirm".into()));
        }
    }
}
