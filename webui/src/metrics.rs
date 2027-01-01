//! Prometheus 指标端点。

use axum::{
    extract::State,
    response::{IntoResponse, Response},
};
use std::sync::Arc;

use crate::state::AppState;

pub(crate) async fn metrics_endpoint(State(state): State<Arc<AppState>>) -> Response {
    let m = state.metrics.read().await;
    let body = format!(
        "# HELP noema_requests_total Total HTTP requests\n# TYPE noema_requests_total counter\nnoema_requests_total {}\n# HELP noema_sessions_created Total sessions created\n# TYPE noema_sessions_created counter\nnoema_sessions_created {}\n# HELP noema_sop_executions Total SOP executions\n# TYPE noema_sop_executions counter\nnoema_sop_executions {}\n# HELP noema_search_queries Total search queries\n# TYPE noema_search_queries counter\nnoema_search_queries {}\n# HELP noema_uptime_seconds Server uptime\n# TYPE noema_uptime_seconds gauge\nnoema_uptime_seconds {}\n",
        m.requests_total, m.sessions_created, m.sop_executions, m.search_queries, m.uptime_secs()
    );
    (
        [("Content-Type", "text/plain; version=0.0.4; charset=utf-8")],
        body,
    )
        .into_response()
}
