//! Dynamic LLM client that retrieves configuration from a shared config store.
//!
//! Supports per-agent model overrides, circuit breaker, model router, and budget tracking.

use noema_config::Config;
use parking_lot::RwLock as ParkingRwLock;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

static LLM_CHAT_CALLS: AtomicU64 = AtomicU64::new(0);
static LLM_CHAT_REPEAT_CALLS: AtomicU64 = AtomicU64::new(0);
static LLM_CHAT_SEEN: OnceLock<parking_lot::Mutex<VecDeque<String>>> = OnceLock::new();
const LLM_CHAT_SEEN_CAP: usize = 256;

fn record_llm_chat_call(seen_key: &str) -> (u64, bool, u64) {
    let total = LLM_CHAT_CALLS.fetch_add(1, Ordering::Relaxed) + 1;
    let repeated = {
        let guard = LLM_CHAT_SEEN
            .get_or_init(|| parking_lot::Mutex::new(VecDeque::with_capacity(LLM_CHAT_SEEN_CAP)));
        let mut q = guard.lock();
        let is_repeat = q.iter().any(|k| k == seen_key);
        if !is_repeat {
            if q.len() == LLM_CHAT_SEEN_CAP {
                q.pop_front();
            }
            q.push_back(seen_key.to_owned());
        }
        is_repeat
    };
    let repeats = if repeated {
        LLM_CHAT_REPEAT_CALLS.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        LLM_CHAT_REPEAT_CALLS.load(Ordering::Relaxed)
    };
    (total, repeated, repeats)
}

use crate::model_router::ModelRouter;
use noema_circuit_breaker::CircuitBreaker;
use noema_tools_http::{RequestGuard, SharedHttpClient, SharedHttpClientConfig};
use noema_tools_llm_provider::registry::build_provider_registry_with;
use noema_tools_llm_provider::{ChatMessage, ChatRole, ProviderRegistry};

use crate::budget::RequestContext;
use noema_llm_traits::BudgetProvider;

/// A proxy client that retrieves LLM configuration dynamically from a shared config store.
///
/// Supports per-agent model overrides via `Config.llm.agents`.
///
/// Integrates a [`CircuitBreaker`] to prevent cascading failures and a [`ModelRouter`]
/// for cost tracking (model selection can be wired on top of the existing config-based resolution).
pub struct DynamicLlmClient {
    config: Arc<RwLock<Config>>,
    /// 一个共享 HTTP 客户端同时承载默认 `[llm]` 端点与 `[[llm.providers]]`
    /// 流量（连接池、统计、关闭生命周期只有一份）。
    http: Option<Arc<SharedHttpClient>>,
    /// 共享客户端构造失败原因（`new` 保持不 panic；`chat` 时显式返回该错误）。
    http_error: Option<String>,
    breaker: CircuitBreaker,
    router: Arc<ModelRouter>,
    budget_provider: Option<Arc<dyn BudgetProvider>>,
    pub(super) current_context: Arc<RwLock<Option<RequestContext>>>,
    current_category: Arc<RwLock<Option<String>>>,
    provider_registry: Option<ProviderRegistry>,
    /// Per-model fast-fail cooling: after a connection-level failure for a
    /// specific model, calls to that model are rejected immediately until the
    /// window expires. An unreachable model degrades quickly while others
    /// remain usable.
    fast_fail_until: Arc<ParkingRwLock<HashMap<String, std::time::Instant>>>,
    /// provider 上报的 token 用量（仅统计真实上报值，不混估算）。
    token_usage: Arc<TokenUsageCounters>,
    /// 检测到 provider **静默截断**了 prompt（上报的 prompt token 远小于我们
    /// 实际发出的量）。本地 provider（ollama 默认 num_ctx 较小）会保留尾部、
    /// 丢掉开头，且不报错 —— 模型因此可能在「没看到开头」的情况下作答。
    prompt_truncated: Arc<std::sync::atomic::AtomicBool>,
}

/// provider 上报的 token 计数（原子累加）。
#[derive(Debug, Default)]
struct TokenUsageCounters {
    prompt_tokens: std::sync::atomic::AtomicU64,
    completion_tokens: std::sync::atomic::AtomicU64,
    calls: std::sync::atomic::AtomicU64,
}

impl TokenUsageCounters {
    fn record(&self, prompt: Option<u64>, completion: Option<u64>) {
        use std::sync::atomic::Ordering;
        // 只有一个字段上报时也算一次有效上报：宁少不少，但不伪造。
        if prompt.is_none() && completion.is_none() {
            return;
        }
        if let Some(v) = prompt {
            self.prompt_tokens.fetch_add(v, Ordering::Relaxed);
        }
        if let Some(v) = completion {
            self.completion_tokens.fetch_add(v, Ordering::Relaxed);
        }
        self.calls.fetch_add(1, Ordering::Relaxed);

        // 同步写入当前执行作用域（若已激活），实现执行级归因。
        // 作用域本身由 `noema_llm_traits::usage_scope` 提供：执行编排层（core 的
        // DAG 执行器）也依赖它来跨 spawn 传播，因此两边必须是同一个 task-local。
        noema_llm_traits::usage_scope::record_current(prompt, completion);
    }

    fn snapshot(&self) -> noema_llm_traits::LlmTokenUsage {
        use std::sync::atomic::Ordering;
        noema_llm_traits::LlmTokenUsage {
            prompt_tokens: self.prompt_tokens.load(Ordering::Relaxed),
            completion_tokens: self.completion_tokens.load(Ordering::Relaxed),
            calls: self.calls.load(Ordering::Relaxed),
        }
    }
}

/// 默认端点单次请求超时：`llm.request_timeout_secs` 与共享 client 的传输层
/// 请求上限取较小者（显式的 HTTP 上限是硬天花板，避免默认端点绕过它）。
fn default_request_timeout(llm_request_timeout_secs: u64, shared_ceiling: Duration) -> Duration {
    Duration::from_secs(llm_request_timeout_secs).min(shared_ceiling)
}

/// 粗略估算一段文本的 token 数。
///
/// CJK 字符约 1 字 1 token，其余约 4 字符 1 token。只用于「provider 是不是
/// 截断了我们的 prompt」这一相对比较，不需要精确。
fn estimate_tokens(text: &str) -> u64 {
    let mut cjk = 0u64;
    let mut other = 0u64;
    for c in text.chars() {
        let is_cjk = matches!(c as u32,
            0x3000..=0x303F | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F);
        if is_cjk {
            cjk += 1;
        } else {
            other += 1;
        }
    }
    cjk + other / 4
}

impl DynamicLlmClient {
    /// 本次运行中，provider 是否**静默截断**过 prompt。
    ///
    /// 典型场景：本地 ollama 的 `num_ctx` 默认较小（实测 37KB 的 prompt 被裁到
    /// ~2050 token，保留尾部、丢掉开头，且不报错）。此时模型可能根本没看到
    /// 任务的开头部分，却仍会给出自信的答案。
    pub fn prompt_truncated(&self) -> bool {
        self.prompt_truncated.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// 比较「我们发出的 token 估算」与「provider 上报的 prompt token」，
    /// 差距过大即判定 provider 截断了 prompt。
    fn note_prompt_truncation(&self, sent_text: &str, reported_prompt_tokens: Option<u64>) {
        use std::sync::atomic::Ordering;
        let Some(reported) = reported_prompt_tokens else {
            return;
        };
        let estimate = estimate_tokens(sent_text);
        // 容忍 30% 的估算误差；低于 70% 视为被裁剪。
        if estimate > 512 && reported * 10 < estimate * 7 {
            self.prompt_truncated.store(true, Ordering::Relaxed);
            tracing::warn!(
                target: "llm",
                sent_estimate = estimate,
                reported_prompt_tokens = reported,
                "provider 截断了 prompt：模型可能没有看到上下文开头"
            );
        }
    }

    /// 为共享池解析传输层配置。
    ///
    /// - 连接池 / TLS / 重定向 / 重试 / 请求超时默认值来自 `NOEMA_HTTP_*`。
    /// - 显式 `NOEMA_HTTP_CONNECT_TIMEOUT_SECS` 始终优先。
    /// - 未显式设置时：若配置了启用的 `[[llm.providers]]`，保留共享传输默认
    ///   connect timeout（10s），避免被 `[llm]` 默认 2s 钳制云端 provider；
    ///   否则共享池只服务默认端点，沿用 `llm.connect_timeout_secs`。
    fn shared_http_config(cfg: &Config) -> SharedHttpClientConfig {
        let has_enabled_provider = cfg.llm.providers.iter().any(|p| p.enabled);
        let default_connect_timeout = if has_enabled_provider {
            SharedHttpClientConfig::default().connect_timeout
        } else {
            Duration::from_secs(cfg.llm.connect_timeout_secs.max(1))
        };
        SharedHttpClientConfig::from_env_with_connect_timeout_default(default_connect_timeout)
    }

    fn from_http_result(
        config: Arc<RwLock<Config>>,
        http: Result<Arc<SharedHttpClient>, String>,
    ) -> Self {
        let (http, http_error, provider_registry) = match http {
            Ok(shared) => {
                let provider_registry = {
                    let cfg = config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
                    build_provider_registry_with(&cfg.llm.providers, shared.clone()).ok()
                };
                (Some(shared), None, provider_registry)
            },
            Err(e) => (None, Some(e), None),
        };
        Self {
            config,
            http,
            http_error,
            breaker: CircuitBreaker::default(),
            router: Arc::new(ModelRouter::new(0.0)),
            budget_provider: None,
            current_context: Arc::new(RwLock::new(None)),
            current_category: Arc::new(RwLock::new(None)),
            provider_registry,
            fast_fail_until: Arc::new(ParkingRwLock::new(HashMap::new())),
            token_usage: Arc::new(TokenUsageCounters::default()),
            prompt_truncated: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn new(config: Arc<RwLock<Config>>) -> Self {
        // 默认端点与 [[llm.providers]] 必须共享同一 SharedHttpClient：
        // 一个连接池、一份统计、一次 shutdown 覆盖全部流量。
        //
        // 请求超时仍由每次调用按 `llm.request_timeout_secs` 下发（见 chat），
        // 因此不会被共享 client 的默认 300s 或 client 级硬编码钳制。
        let shared_cfg = {
            let cfg = config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            Self::shared_http_config(&cfg)
        };
        let http = SharedHttpClient::new(shared_cfg).map(Arc::new);
        Self::from_http_result(config, http)
    }

    /// Record a connection-level failure for a specific model and open the
    /// fast-fail cooling window so subsequent calls to that model are rejected
    /// without touching the network.
    fn trip_fast_fail(&self, model: &str) {
        let cooling_secs = {
            let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            cfg.llm.fast_fail_cooling_secs
        };
        self.fast_fail_until.write().insert(
            model.to_string(),
            std::time::Instant::now() + Duration::from_secs(cooling_secs),
        );
    }

    /// Clear the cooling window for a specific model after a successful call.
    fn clear_fast_fail(&self, model: &str) {
        self.fast_fail_until.write().remove(model);
    }

    /// True when the fast-fail cooling window for a model is active.
    fn fast_fail_active(&self, model: &str) -> bool {
        let cooling_secs = {
            let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            cfg.llm.fast_fail_cooling_secs
        };
        if cooling_secs == 0 {
            return false;
        }
        let until = self.fast_fail_until.read().get(model).copied();
        matches!(until, Some(t) if t > std::time::Instant::now())
    }

    /// Get the current default-endpoint request deadline from config, capped by
    /// the shared HTTP client's transport-level total-request ceiling.
    fn default_request_timeout(&self, shared_ceiling: Duration) -> Duration {
        let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        default_request_timeout(cfg.llm.request_timeout_secs, shared_ceiling)
    }

    /// 暴露默认端点与 `ProviderRegistry` 共用的共享 HTTP 客户端。
    ///
    /// 供桥接把 embedding 等其他 LLM 相关流量接入同一连接池 / 统计 / shutdown；
    /// 构造期共享客户端失败时返回 `None`。
    pub fn shared_http(&self) -> Option<Arc<SharedHttpClient>> {
        self.http.clone()
    }

    /// With provider registry.
    pub fn with_provider_registry(mut self, registry: ProviderRegistry) -> Self {
        // 注入的 registry 若携带共享客户端，默认端点也切到同一实例，
        // 避免调用方构造出两套连接池。
        if let Some(shared) = registry.shared_http() {
            self.http = Some(shared);
            self.http_error = None;
        }
        self.provider_registry = Some(registry);
        self
    }

    /// With budget provider.
    pub fn with_budget_provider(mut self, provider: Arc<dyn BudgetProvider>) -> Self {
        self.budget_provider = Some(provider);
        self
    }

    /// Set context.
    pub fn set_context(&self, project_id: &str, goal_id: &str) {
        let mut ctx =
            self.current_context.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        *ctx = Some(RequestContext {
            project_id: project_id.to_string(),
            goal_id: goal_id.to_string(),
        });
    }

    /// Clear context.
    pub fn clear_context(&self) {
        let mut ctx =
            self.current_context.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        *ctx = None;
    }

    /// Set category.
    pub fn set_category(&self, category: &str) {
        let mut cat =
            self.current_category.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        *cat = Some(category.to_string());
    }

    /// Clear category.
    pub fn clear_category(&self) {
        let mut cat =
            self.current_category.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        *cat = None;
    }

    /// With breaker.
    pub fn with_breaker(mut self, breaker: CircuitBreaker) -> Self {
        self.breaker = breaker;
        self
    }

    /// With router.
    pub fn with_router(mut self, router: Arc<ModelRouter>) -> Self {
        self.router = router;
        self
    }

    /// Breaker.
    pub fn breaker(&self) -> &CircuitBreaker {
        &self.breaker
    }

    /// Router.
    pub fn router(&self) -> &Arc<ModelRouter> {
        &self.router
    }

    fn resolve_api_key(cfg_api_key: &str) -> String {
        std::env::var("GOOGLE_GENERATIVE_AI_API_KEY").unwrap_or_else(|_| cfg_api_key.to_string())
    }

    /// Get base (default) LLM parameters.
    pub(super) fn get_current_params(&self) -> (String, String, String) {
        let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        let api_key = Self::resolve_api_key(&cfg.llm.api_key);
        (api_key, cfg.llm.endpoint.clone(), cfg.llm.model.clone())
    }

    /// Get LLM parameters for a specific agent.
    ///
    /// If the agent has a model override in `Config.llm.agents`, its
    /// endpoint / model / api_key take precedence.  Fallback fields
    /// come from the base config.
    /// Get LLM parameters for a specific category.
    ///
    /// If the category has an override in `Config.llm.categories`, its
    /// endpoint / model / api_key take precedence. Fallback fields
    /// come from the base config.
    pub fn get_params_for_category(&self, category: &str) -> (String, String, String) {
        let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        let override_fields = cfg.llm.categories.get(category).map(|override_| {
            (
                override_.endpoint.clone(),
                override_.api_key.clone(),
                override_.model.clone(),
            )
        });
        Self::params_with_override(&cfg, override_fields)
    }

    fn params_with_override(
        cfg: &Config,
        override_fields: Option<(Option<String>, Option<String>, String)>,
    ) -> (String, String, String) {
        if let Some((endpoint_override, api_key_override, model_override)) = override_fields {
            let endpoint = endpoint_override.as_deref().unwrap_or(&cfg.llm.endpoint).to_string();
            let api_key = match &api_key_override {
                Some(k) => Self::resolve_api_key(k),
                None => Self::resolve_api_key(&cfg.llm.api_key),
            };
            (api_key, endpoint, model_override)
        } else {
            let api_key = Self::resolve_api_key(&cfg.llm.api_key);
            (api_key, cfg.llm.endpoint.clone(), cfg.llm.model.clone())
        }
    }

    /// 在“执行级 token 作用域”内运行 future，并返回作用域内累计的 provider 上报 usage。
    ///
    /// - `TokenUsageCounters::record` 会在更新全局累计的同时写入当前作用域（若存在），
    ///   因而在作用域覆盖到所有相关 LLM 调用时可实现确定性归因（不依赖全局差值/租约）。
    /// - `tokio::spawn` 的子任务不会自动继承 task-local；若执行在子任务中发起 LLM 调用，
    ///   需在相应边界显式传播/包裹作用域，否则该部分 usage 无法归因到本作用域（返回 `None`
    ///   或部分计数，按实际可见调用而定；调用方不得臆造）。
    /// - 作用域内从未收到 provider 上报 usage 时返回 `None`（未知 ≠ 0）。
    ///
    /// 实现委托给 [`noema_llm_traits::usage_scope::with_scope`]：执行编排层
    /// （`noema-core`）需要同一个 task-local 才能在 `JoinSet::spawn` 等边界
    /// 传播作用域，因此作用域不再由本 crate 私有持有。
    pub async fn scope_usage<Fut, T>(fut: Fut) -> (T, Option<noema_llm_traits::LlmTokenUsage>)
    where
        Fut: std::future::Future<Output = T>,
    {
        noema_llm_traits::usage_scope::with_scope(fut).await
    }

    /// 返回当前执行作用域的累计 usage 快照（若处于 `scope_usage` 作用域内且有上报）。
    /// 不在作用域内或无上报时返回 `None`。
    pub fn current_scope_usage_snapshot() -> Option<noema_llm_traits::LlmTokenUsage> {
        noema_llm_traits::usage_scope::current_snapshot()
    }
}

mod llm_impl;

#[cfg(test)]
mod tests;
