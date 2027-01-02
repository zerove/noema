use super::super::*;

impl App {
    pub(crate) fn fetch_sop_trace(&mut self, sop_id: String) {
        let rest = self.rest_base.clone();
        let rx = crate::tui::background::spawn_fetch_sop_trace(rest, sop_id);
        self.pending_op = Some(rx);
    }

    /// 拉取认知决策链（可解释性）并打开追踪视图：
    /// 热缓冲（内存）或历史（SQL 持久化）取决于 cog_trace_history_mode。
    pub(crate) fn fetch_cognitive_trace(&mut self) {
        self.cog_trace_status = "connecting...".into();
        let rest = self.rest_base.clone();
        let rx = if self.cog_trace_history_mode {
            crate::tui::background::spawn_fetch_cognitive_trace_history(rest, None)
        } else {
            crate::tui::background::spawn_fetch_cognitive_trace(rest)
        };
        self.pending_op = Some(rx);
    }

    /// 切换认知追踪数据源（热缓冲 ⇄ SQL 历史）并重新拉取。
    pub(crate) fn toggle_cog_trace_history(&mut self) {
        self.cog_trace_history_mode = !self.cog_trace_history_mode;
        self.cog_trace = Vec::new();
        self.cog_trace_detail = None;
        self.fetch_cognitive_trace();
    }

    /// 拉取认知决策健康摘要（跨会话聚合）。
    pub(crate) fn fetch_cognitive_summary(&mut self) {
        self.cog_summary_status = "connecting...".into();
        let rest = self.rest_base.clone();
        let rx = crate::tui::background::spawn_fetch_cognitive_summary(rest, None);
        self.pending_op = Some(rx);
    }

    /// 拉取 bridge `/health/deep` 启动健康度（阶段 7.1）。
    pub(crate) fn fetch_health_deep(&mut self) {
        self.health_status = "connecting...".into();
        self.http_client_stats_status = "connecting...".into();
        let rest = self.rest_base.clone();
        let rx = crate::tui::background::spawn_fetch_health_deep(rest);
        self.pending_op = Some(rx);
    }

    /// 拉取仪表盘异常明细（REST `/api/anomaly`）。
    ///
    /// 使用独立槽位 `pending_dashboard_op`，不会挤掉正在进行的其他后台操作。
    pub(crate) fn fetch_dashboard_anomalies(&mut self) {
        self.dashboard_anomaly_status = "connecting...".into();
        let rest = self.rest_base.clone();
        let rx = crate::tui::background::spawn_fetch_anomaly_report(rest);
        self.pending_dashboard_op = Some(rx);
    }
}
