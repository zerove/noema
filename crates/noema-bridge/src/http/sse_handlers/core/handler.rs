use std::convert::Infallible;
use std::time::Duration;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response, Sse},
    Json,
};
use serde::Deserialize;
use serde_json::json;

use crate::http::RestApiState;

use super::super::SseEvent;
use super::filter::{matches_filters, normalize_dimension, resolve_last_event_id, SseFilters};

/// SSE 连接查询参数
///
/// 所有字段均已生效：`events` / `sop_id` / `session_id` / `project_id` /
/// `goal_id` 参与事件过滤；`last_event_id` 与 `Last-Event-ID` header 一起
/// 用于断线重连的事件重放（header 优先）；`heartbeat` 控制心跳间隔。
#[derive(Debug, Deserialize)]
pub struct SseQuery {
    /// 按事件类型过滤（逗号分隔）。**已生效**
    pub events: Option<String>,
    /// 按项目 ID 过滤。**已生效**（匹配 payload 携带 `project_id` 的 Custom 事件
    /// —— `POST /api/events/broadcast` 会把请求顶层的 `project_id` 注入事件）
    pub project_id: Option<String>,
    /// 按目标 ID 过滤。**已生效**（匹配认知迭代/SOP 执行事件，以及 payload 携带
    /// `goal_id` 的 Custom 事件 —— 含 team 执行转发器注入的事件）
    pub goal_id: Option<String>,
    /// 按 SOP ID 过滤。**已生效**（匹配节点/SOP 执行类事件，以及 payload 携带
    /// `sop_id` 的 Custom 事件 —— 含广播端点与执行转发器注入的事件）
    pub sop_id: Option<String>,
    /// 按会话 ID 过滤。**已生效**（`session_message_added` 事件，或 payload 携带
    /// `session_id` 的 Custom 事件）
    pub session_id: Option<String>,
    /// 断点续传的最后事件 ID。**已生效**（与 `Last-Event-ID` header 等价，
    /// header 优先）。值必须是发布侧分配的数字序号；历史客户端传来的 UUID
    /// 解析失败按「未声明断点」处理（只接收实时事件）。
    pub last_event_id: Option<String>,
    /// 心跳间隔（秒，0 表示禁用）。**已生效**
    pub heartbeat: Option<u64>,
}

/// SSE 并发连接数限制失败时的 HTTP 状态码
pub(crate) const SSE_LIMIT_REACHED: StatusCode = StatusCode::TOO_MANY_REQUESTS;

/// 把 `{ id, event }` 渲染为 SSE 帧：`id:` 字段供客户端断线重连时回传。
pub(crate) fn render_sse_event(id: u64, event: &SseEvent) -> axum::response::sse::Event {
    axum::response::sse::Event::default()
        .event(event.event_type())
        .data(serde_json::to_string(event).unwrap_or_default())
        .id(id.to_string())
}

/// SSE 流处理器
///
/// 断线重连：客户端把最后收到的 `id:` 通过 `Last-Event-ID` header（或
/// `?last_event_id=`）带回，服务端先补发重放缓冲中该 ID 之后的事件，再
/// 接续实时流。补发与实时流在边界处可能重叠（订阅先于快照），通过
/// `replayed_through` 游标去重，保证每个 ID 只发送一次。
pub async fn sse_handler(
    State(state): State<RestApiState>,
    headers: HeaderMap,
    Query(query): Query<SseQuery>,
) -> Response {
    // 并发连接数限制：超过上限直接返回 429，避免无限连接耗尽资源
    let permit = match state.sse_connection_limit.clone().try_acquire_owned() {
        Ok(permit) => permit,
        Err(_) => {
            return (
                SSE_LIMIT_REACHED,
                Json(json!({"error": "Too many SSE connections"})),
            )
                .into_response();
        },
    };

    // 订阅全局广播器（所有客户端共享同一 channel）
    let receiver = state.sse_broadcaster.subscribe();

    // 断线重连游标：先订阅、后取重放快照。两者之间的窗口会同时出现在
    // 重放列表与实时流里，由流内的 replayed_through 游标去重。
    let requested_last_id = resolve_last_event_id(&headers, query.last_event_id.as_ref());
    // ID = (boot epoch << 32) | 进程内序号：服务重启后 epoch 增大，旧进程游标
    // 必然小于新进程事件 ID，因此跨重启仍可续传。只有游标大于当前最新 ID
    // （同一秒内重启且序号更大，或未来 ID/时钟回拨）才回退实时流，避免把
    // 新事件永久跳过。
    let resume_from =
        requested_last_id.filter(|last_id| *last_id <= state.sse_broadcaster.latest_id());
    let replayed = state.sse_broadcaster.replay_since(resume_from);

    // 解析事件过滤器
    let event_filters: Option<Vec<String>> =
        query.events.as_ref().map(|s| s.split(',').map(|s| s.trim().to_string()).collect());

    // 按维度过滤：事件必须携带该维度且值匹配才推送。
    // 维度缺失的事件（如 skill_installed 没有 sop_id）在此维度下被排除。
    let sop_filter: Option<String> = normalize_dimension(query.sop_id.as_ref());
    let session_filter: Option<String> = normalize_dimension(query.session_id.as_ref());
    let project_filter: Option<String> = normalize_dimension(query.project_id.as_ref());
    let goal_filter: Option<String> = normalize_dimension(query.goal_id.as_ref());
    let filters = SseFilters {
        types: event_filters,
        sop_id: sop_filter,
        session_id: session_filter,
        project_id: project_filter,
        goal_id: goal_filter,
    };

    let heartbeat_interval = query.heartbeat.unwrap_or(30);

    // 从广播接收器创建事件流
    let stream = async_stream::stream! {
        // P0 ⑥：permit 随流生命周期持有——作为 handler 局部变量时会在返回
        // Response 后即释放，连接上限形同虚设；移入流内直至连接关闭才归还。
        let _permit = permit;
        let mut receiver = receiver;
        let mut last_heartbeat = std::time::Instant::now();

        // ── 断线重连补发 ─────────────────────────────────────────────
        // 先补发快照，再接续实时流；replayed_through 记录已发送的最大 ID，
        // 实时侧跳过 <= 它的重复事件（订阅与快照之间发布的事件会同时出现在
        // 两个来源）。
        let mut replayed_through = resume_from.unwrap_or(0);
        for published in replayed {
            replayed_through = replayed_through.max(published.id);
            if !matches_filters(&published.event, &filters) {
                continue;
            }
            yield Ok::<axum::response::sse::Event, Infallible>(
                render_sse_event(published.id, &published.event),
            );
        }

        loop {
            // 检查是否该发送心跳
            let now = std::time::Instant::now();
            if heartbeat_interval > 0 && now.duration_since(last_heartbeat) >= Duration::from_secs(heartbeat_interval) {
                last_heartbeat = now;
                yield Ok::<axum::response::sse::Event, Infallible>(
                    axum::response::sse::Event::default()
                        .event("heartbeat")
                        // Wire format 说明：字段类型为 `jiff::Timestamp`，serde 经 Display
                        // 序列化为 RFC 3339 UTC（`...Z`）。与迁移前 chrono `AutoSi` 的
                        // Display 不同，**不会**保留尾零（如 `.780` → `.78`），但仍是合法
                        // RFC 3339 —— 下游 SSE consumer 用标准解析器即可兼容。
                        .data(json!({"timestamp": jiff::Timestamp::now().to_string()}).to_string()),
                );
            }

            // 尝试接收事件（带超时）
            match tokio::time::timeout(
                Duration::from_millis(100),
                receiver.recv()
            ).await {
                Ok(Ok(published)) => {
                    // 边界去重：重放快照已发送过的 ID 不再重复推送。
                    if published.id <= replayed_through {
                        continue;
                    }
                    replayed_through = published.id;

                    // 应用过滤器（类型 / sop_id / session_id / project_id / goal_id 取交集）
                    if !matches_filters(&published.event, &filters) {
                        continue;
                    }

                    yield Ok::<axum::response::sse::Event, Infallible>(
                        render_sse_event(published.id, &published.event),
                    );
                }
                Ok(Err(_)) => break,
                Err(_) => {
                    // 超时 - 继续循环以发送心跳
                    continue;
                }
            }
        }
    };

    Sse::new(Box::pin(stream))
        .keep_alive(
            axum::response::sse::KeepAlive::new()
                .interval(Duration::from_secs(heartbeat_interval))
                .text("keep-alive"),
        )
        .into_response()
}
