use axum::http::HeaderMap;

use super::super::SseEvent;

/// 解析维度过滤值：去空白，空串视为未提供
///
/// `?sop_id=`（空值）被归一化为 `None`（不过滤），而不是「只匹配空 ID」
/// 这种永不命中、客户端也无法与「无结果」区分的条件。
pub(crate) fn normalize_dimension(raw: Option<&String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// 解析断线重连游标：`Last-Event-ID` header 优先于 `?last_event_id=`。
///
/// 只接受发布侧分配的 u64 序号（高 32 位 boot epoch + 低 32 位进程内序号）：
/// - 旧版本客户端可能回传随机 UUID —— 解析失败按「未声明断点」处理，
///   连接从实时流开始（与旧行为一致，不会 400）；
/// - `0` 是合法游标（表示「补发缓冲内全部事件」），有效序号从 1 开始；
/// - 上一个进程的游标（epoch 更小）天然小于新进程全部事件 ID，可续传。
pub(crate) fn resolve_last_event_id(headers: &HeaderMap, query: Option<&String>) -> Option<u64> {
    let raw = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| query.map(|s| s.trim().to_string()))?;
    raw.parse::<u64>().ok()
}

/// 订阅方的过滤条件
///
/// 持有拥有所有权的 `String` 而非借用：过滤条件要被 `async_stream::stream!`
/// 生成的流捕获，而该流的生命周期长于本函数的局部变量。借用会导致
/// “captured variable cannot escape” 类错误。
#[derive(Debug, Clone, Default)]
pub(crate) struct SseFilters {
    /// 按事件类型过滤（逗号分隔）
    pub types: Option<Vec<String>>,
    /// 按 SOP ID 过滤
    pub sop_id: Option<String>,
    /// 按会话 ID 过滤
    pub session_id: Option<String>,
    /// 按项目 ID 过滤
    pub project_id: Option<String>,
    /// 按目标 ID 过滤
    pub goal_id: Option<String>,
}

/// 判断事件是否应推送给当前订阅者
///
/// 各维度为「与」（AND）关系，全部满足才推送：
/// - `types` 非空时，事件类型必须命中其中之一；
/// - 其余维度要求事件**携带**该维度且值相等（维度缺失即不匹配）。
///
/// 维度缺失即不匹配是刻意的：宁可少推，也不要把无归属的事件泄露给
/// 按项目/会话隔离的订阅者。
///
/// 抽为独立纯函数以便在不启动 HTTP 服务的情况下直接验证过滤语义。
///
/// `pub(crate)` 而非私有：`handlers.rs` 的转发器测试需要用同一套过滤语义
/// 验证「转发出来的事件确实能被 `?sop_id=` 识别」，避免测试里复制一份
/// 过滤逻辑导致验证失真。
pub(crate) fn matches_filters(event: &SseEvent, f: &SseFilters) -> bool {
    if let Some(filters) = &f.types {
        if !filters.iter().any(|t| t.as_str() == event.event_type()) {
            return false;
        }
    }
    if let Some(want) = &f.sop_id {
        if event.sop_id() != Some(want.as_str()) {
            return false;
        }
    }
    if let Some(want) = &f.session_id {
        if event.session_id() != Some(want.as_str()) {
            return false;
        }
    }
    if let Some(want) = &f.project_id {
        if event.project_id() != Some(want.as_str()) {
            return false;
        }
    }
    if let Some(want) = &f.goal_id {
        if event.goal_id() != Some(want.as_str()) {
            return false;
        }
    }
    true
}
