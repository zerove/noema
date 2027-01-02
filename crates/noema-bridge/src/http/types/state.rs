//! REST API 共享状态与 SSE 组件。

use std::path::PathBuf;
use std::sync::Arc;

use noema_config::JwtConfig;

use crate::http::sse_replay::SsePublisher;
use crate::MyNoemaBridge;

#[derive(Clone)]
/// Rest Api State.
pub struct RestApiState {
    pub bridge: Arc<MyNoemaBridge>,
    pub session_db: PathBuf,
    /// 可选的静态 Bearer token，保护所有 `/api/*` 路由。
    /// `None` = 无认证（开发模式）。
    pub auth_token: Option<String>,
    /// 基于 token 的 JWT 认证配置。
    /// 若设置了 `jwt.secret`，则为 REST API 启用 JWT 认证。
    pub jwt_config: Option<JwtConfig>,
    /// 全局 SSE 发布器：广播通道 + 断线重放缓冲（M1.3）。
    ///
    /// 发布必须走 [`SsePublisher::publish`]：它会先为事件分配全局序号
    /// 并写入重放缓冲，再广播给订阅者。绕过它直接 `channel().send(...)`
    /// 的事件没有可用 ID，断线重连时无法补发。
    pub sse_broadcaster: SsePublisher,
    /// SSE 并发连接数限制（默认 64）。
    pub sse_connection_limit: Arc<tokio::sync::Semaphore>,
    /// 共享 HTTP 客户端（来自 ProviderRegistry，暴露给 /api/metrics）。
    /// `None` = 桥接未启用 LLM（开发/CLI 模式）。
    /// Live counter reader for the shared outbound HTTP client, if any.
    pub http_stats: Option<Arc<dyn Fn() -> noema_http_stats::HttpClientStats + Send + Sync>>,
    /// 进程启动 unix 时间（秒），用于计算 uptime。首次构造时固化。
    pub metrics_started_at: Arc<tokio::sync::RwLock<u64>>,
}

/// SSE 事件广播器 channel 容量。
pub const SSE_CHANNEL_CAPACITY: usize = 1000;
/// SSE 并发连接数上限。
pub const SSE_MAX_CONNECTIONS: usize = 64;

impl RestApiState {
    fn new_sse_components() -> (SsePublisher, Arc<tokio::sync::Semaphore>) {
        (
            SsePublisher::new(
                SSE_CHANNEL_CAPACITY,
                crate::http::sse_replay::SSE_REPLAY_CAPACITY,
            ),
            Arc::new(tokio::sync::Semaphore::new(SSE_MAX_CONNECTIONS)),
        )
    }

    /// New.
    pub fn new(bridge: Arc<MyNoemaBridge>, data_dir: PathBuf) -> Self {
        let session_db = data_dir.join("sessions.json");
        let (sse_broadcaster, sse_connection_limit) = Self::new_sse_components();
        let started_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            bridge,
            session_db,
            auth_token: None,
            jwt_config: None,
            sse_broadcaster,
            sse_connection_limit,
            http_stats: None,
            metrics_started_at: Arc::new(tokio::sync::RwLock::new(started_at)),
        }
    }

    /// Create state with optional bearer-token authentication for the REST API.
    pub fn new_with_auth(
        bridge: Arc<MyNoemaBridge>,
        data_dir: PathBuf,
        auth_token: Option<String>,
    ) -> Self {
        let session_db = data_dir.join("sessions.json");
        let (sse_broadcaster, sse_connection_limit) = Self::new_sse_components();
        let started_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            bridge,
            session_db,
            auth_token,
            jwt_config: None,
            sse_broadcaster,
            sse_connection_limit,
            http_stats: None,
            metrics_started_at: Arc::new(tokio::sync::RwLock::new(started_at)),
        }
    }

    /// Create state with JWT configuration for token-based authentication.
    pub fn new_with_jwt(
        bridge: Arc<MyNoemaBridge>,
        data_dir: PathBuf,
        jwt_config: JwtConfig,
    ) -> Self {
        let session_db = data_dir.join("sessions.json");
        let (sse_broadcaster, sse_connection_limit) = Self::new_sse_components();
        let started_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            bridge,
            session_db,
            auth_token: None,
            jwt_config: Some(jwt_config),
            sse_broadcaster,
            sse_connection_limit,
            http_stats: None,
            metrics_started_at: Arc::new(tokio::sync::RwLock::new(started_at)),
        }
    }

    /// 注入共享 HTTP 客户端（让 `/api/metrics` 能读到 ProviderRegistry 的真实统计）。
    /// 通常在 main.rs 里 `bridge` 构造后、HTTP 服务器启动前调用。
    pub fn with_http_stats(
        mut self,
        provider: Arc<dyn Fn() -> noema_http_stats::HttpClientStats + Send + Sync>,
    ) -> Self {
        self.http_stats = Some(provider);
        self
    }

    /// 配置 SSE 断线重连重放窗口容量（条事件，`0` 归一化为 `1`）。
    ///
    /// 来源为 `Config.sse_replay_capacity` / `NOEMA_SSE_REPLAY_CAPACITY`。
    /// 必须在发布任何事件之前调用（main.rs 构造后立即调用）；重建
    /// `SsePublisher` 会丢弃已发布事件与现有订阅者，因此不提供运行时热更新。
    pub fn with_sse_replay_capacity(mut self, replay_capacity: usize) -> Self {
        // 保留当前 boot epoch：重放窗口调整不应改变既有 Last-Event-ID 的解析空间。
        let boot_epoch = self.sse_broadcaster.boot_epoch();
        self.sse_broadcaster =
            SsePublisher::with_boot_epoch(SSE_CHANNEL_CAPACITY, replay_capacity, boot_epoch);
        self
    }
}
