use noema_llm_traits::LlmClient;

use super::*;
use crate::test_support::ENV_LOCK;
use noema_config::{ProviderConfig, ProviderKind};
use noema_env_guard::EnvVarGuard;
use std::sync::Arc;
use std::time::Duration;

fn openai_provider_cfg() -> ProviderConfig {
    ProviderConfig {
        name: "test-provider".into(),
        kind: ProviderKind::OpenAi,
        endpoint: "http://127.0.0.1:1/v1/chat/completions".into(),
        api_key: "test-key".into(),
        model: "gpt-4o-mini".into(),
        base_url: None,
        priority: 10,
        enabled: true,
        max_tokens: None,
        temperature: None,
        headers: HashMap::new(),
    }
}

fn openai_provider_cfg_at(endpoint: &str) -> ProviderConfig {
    ProviderConfig {
        endpoint: endpoint.into(),
        ..openai_provider_cfg()
    }
}

fn client() -> DynamicLlmClient {
    let config = Arc::new(RwLock::new(Config::default()));
    DynamicLlmClient::new(config)
}

#[test]
fn fast_fail_cooling_blocks_after_trip() {
    let c = client();
    assert!(
        !c.fast_fail_active("test-model"),
        "cooling should start inactive"
    );
    c.trip_fast_fail("test-model");
    assert!(
        c.fast_fail_active("test-model"),
        "cooling should activate after trip"
    );
    c.clear_fast_fail("test-model");
    assert!(
        !c.fast_fail_active("test-model"),
        "cooling should clear on success"
    );
    // Other models unaffected
    assert!(
        !c.fast_fail_active("other-model"),
        "other model should not be cooled"
    );
}

#[test]
fn fast_fail_cooling_expires() {
    let c = client();
    c.trip_fast_fail("test-model");
    // Manually rewind the expiry so we don't sleep 30s in the test.
    c.fast_fail_until.write().insert(
        "test-model".to_string(),
        std::time::Instant::now() - Duration::from_secs(1),
    );
    assert!(
        !c.fast_fail_active("test-model"),
        "cooling should expire after window"
    );
}

#[tokio::test]
async fn chat_rejected_during_cooling_without_network() {
    let c = client();
    c.trip_fast_fail("gpt-4o");
    let err = c.chat("sys", "user", false).await.unwrap_err();
    assert!(
        err.to_string().contains("fast-fail cooling"),
        "expected fast-fail error, got: {err}"
    );
}
/// 回归：`request_timeout_secs` 必须真正生效，不能被 client 级硬编码超时钳制。
///
/// 旧实现把 `.timeout(5s)` 钉在 reqwest client 上，本用例的慢响应（6s）必然
/// 超时；修好后按配置 10s 放行。响应延迟 6s 是刻意越过 5s 的旧硬编码。
#[tokio::test]
async fn request_timeout_secs_is_not_clamped() {
    use std::io::{Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let addr = listener.local_addr().expect("读取本地地址");
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            std::thread::sleep(Duration::from_secs(6));
            let body = r#"{"choices":[{"message":{"content":"PONG"}}]}"#;
            let resp = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            let _ = stream.write_all(resp.as_bytes());
            // 写完后短暂持有 socket 再退出：立即 drop 会让 FIN 与客户端
            // 读取 body 竞争，偶发「空 body → error decoding response body」
            // 的假失败（与本用例想验证的超时钳制无关）。
            std::thread::sleep(Duration::from_millis(200));
        }
    });

    let mut cfg = Config::default();
    cfg.llm.endpoint = format!("http://{addr}/v1/chat/completions");
    cfg.llm.request_timeout_secs = 10;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    let out = client.chat("", "hi", false).await.expect("6s 慢响应应在 10s 超时内成功");
    assert_eq!(out, "PONG");
}

/// 起一个只回一次响应的本地 mock server，返回给定 body。
fn mock_server_once(body: &'static str) -> String {
    mock_server_once_with_status("200 OK", body)
}

fn mock_server_once_with_status(status: &'static str, body: &'static str) -> String {
    format!(
        "{}/v1/chat/completions",
        crate::test_support::mock_server_once(status, body)
    )
}

#[test]
fn default_request_timeout_respects_shared_ceiling() {
    assert_eq!(
        super::default_request_timeout(10, Duration::from_secs(300)),
        Duration::from_secs(10),
        "默认端点按 llm.request_timeout_secs 生效"
    );
    assert_eq!(
        super::default_request_timeout(10, Duration::from_secs(2)),
        Duration::from_secs(2),
        "共享传输层的请求超时上限必须约束默认端点"
    );
}

#[tokio::test]
async fn default_endpoint_traffic_counts_on_shared_http_client() {
    let endpoint = mock_server_once(r#"{"model":"m","choices":[{"message":{"content":"ok"}}]}"#);
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    let before = client.http_stats().expect("默认端点必须有共享 HTTP 客户端");
    assert_eq!(before.requests_total, 0);

    client.chat("", "hi", false).await.expect("mock 响应应成功");

    let stats = client.http_stats().expect("统计应来自共享客户端");
    assert_eq!(stats.requests_total, 1, "默认端点请求必须计入共享 client");
    assert_eq!(stats.errors_total, 0);
    assert_eq!(stats.in_flight, 0);
}

#[tokio::test]
async fn default_endpoint_errors_counted_on_shared_http_client() {
    let endpoint = mock_server_once_with_status(
        "500 Internal Server Error",
        r#"{"error":{"message":"boom"}}"#,
    );
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    let err = client.chat("", "hi", false).await.expect_err("500 应返回错误");
    assert!(err.to_string().contains("LLM API error (500)"), "err={err}");

    let stats = client.http_stats().expect("统计应来自共享客户端");
    assert_eq!(stats.requests_total, 1);
    assert_eq!(
        stats.errors_total, 1,
        "错误响应必须回收 in-flight 并计入错误"
    );
    assert_eq!(stats.in_flight, 0);
}

/// 回归：传输层失败（连接被拒绝/不可达）必须恰好计一次 request + 一次 error，
/// 并触发该模型的 fast-fail 冷却；冷却期间的后续调用不再发起网络请求，
/// 因此不会继续累加 requests_total / errors_total。
///
/// 对应真实观测：矩阵样本每个 goal 只出现 `requests_total +1 / errors_total +1`
/// （goal 起点的 IntentGate LLM 调用失败后，其余 LLM 调用全部被 fast-fail 本地拒绝）。
#[tokio::test]
async fn transport_failure_counts_one_request_one_error_and_trips_fast_fail() {
    // 绑定后立即释放端口，保证连接被拒绝（而非等待 connect 超时）。
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let addr = listener.local_addr().expect("读取本地地址");
    drop(listener);

    let mut cfg = Config::default();
    cfg.llm.endpoint = format!("http://{addr}/v1/chat/completions");
    cfg.llm.model = "transport-fail-model".into();
    cfg.llm.fast_fail_cooling_secs = 30;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    let err = client.chat("", "hi", false).await.expect_err("不可达端点必须失败");
    assert!(err.to_string().contains("HTTP request failed"), "err={err}");

    let stats = client.http_stats().expect("默认端点必须有共享 HTTP 客户端");
    assert_eq!(stats.requests_total, 1, "一次实际尝试只计一次 request");
    assert_eq!(stats.errors_total, 1, "一次传输失败只计一次 error");
    assert_eq!(stats.in_flight, 0);
    assert!(
        client.fast_fail_active("transport-fail-model"),
        "传输失败后必须进入 fast-fail 冷却"
    );

    // 冷却期内再次调用：本地拒绝，不触网、不增加任何计数。
    let err2 = client.chat("", "hi", false).await.expect_err("冷却期内必须被拒绝");
    assert!(err2.to_string().contains("fast-fail cooling"), "err={err2}");
    let stats2 = client.http_stats().expect("stats");
    assert_eq!(stats2.requests_total, 1, "fast-fail 本地拒绝不应计 request");
    assert_eq!(stats2.errors_total, 1, "fast-fail 本地拒绝不应计 error");
    assert_eq!(stats2.in_flight, 0);
}

#[tokio::test]
async fn shutdown_closes_shared_client_for_default_endpoint() {
    let mut cfg = Config::default();
    cfg.llm.endpoint = "http://127.0.0.1:1/v1/chat/completions".into();
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    client.shutdown(Duration::from_millis(50)).await.expect("shutdown");
    assert_eq!(
        client.http_stats().expect("stats").shutdowns_total,
        1,
        "shutdown 必须作用于默认端点共用的共享客户端"
    );

    let err = client.chat("", "hi", false).await.expect_err("关闭后必须快速失败");
    assert!(err.to_string().contains("closed"), "err={err}");

    let stats = client.http_stats().expect("stats");
    assert_eq!(stats.requests_total, 0, "已关闭客户端不应再发起请求");
    assert_eq!(stats.errors_total, 0);
}

#[tokio::test]
async fn provider_failure_falls_back_to_default_endpoint_on_same_shared_client() {
    let provider_endpoint =
        mock_server_once_with_status("401 Unauthorized", r#"{"error":{"message":"invalid key"}}"#);
    let fallback_endpoint =
        mock_server_once(r#"{"model":"m","choices":[{"message":{"content":"fallback ok"}}]}"#);
    let mut cfg = Config::default();
    cfg.llm.endpoint = fallback_endpoint;
    cfg.llm.api_key = "default-key".into();
    cfg.llm.model = "default-model".into();
    cfg.llm.providers.push(openai_provider_cfg_at(&provider_endpoint));

    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));
    let out = client.chat("", "hi", false).await.expect("应回退到默认端点");
    assert_eq!(out, "fallback ok");

    let stats = client.http_stats().expect("stats");
    assert_eq!(
        stats.requests_total, 2,
        "provider 401 + 默认端点回退都应计入同一共享 client"
    );
    assert_eq!(stats.errors_total, 1, "provider 401 应只记一次错误");
    assert_eq!(stats.in_flight, 0);

    let shared = client.http.as_ref().expect("shared");
    let registry_shared =
        client.provider_registry.as_ref().and_then(|r| r.shared_http()).expect("registry shared");
    assert!(
        Arc::ptr_eq(shared, &registry_shared),
        "回退两跳必须使用同一共享 HTTP 客户端"
    );
}

#[test]
fn shared_http_env_and_connect_timeout_precedence() {
    let _guard = ENV_LOCK.lock().unwrap();
    // 1) 未显式设置 NOEMA_HTTP_CONNECT_TIMEOUT_SECS 且无 provider：
    //    共享池只服务默认端点，沿用 llm.connect_timeout_secs。
    let unset_connect = unsafe { EnvVarGuard::unset("NOEMA_HTTP_CONNECT_TIMEOUT_SECS") };
    let _unset_req = unsafe { EnvVarGuard::unset("NOEMA_HTTP_REQUEST_TIMEOUT_SECS") };
    let mut cfg = Config::default();
    cfg.llm.connect_timeout_secs = 7;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));
    let shared = client.http.as_ref().expect("shared http");
    assert_eq!(
        shared.config().connect_timeout,
        Duration::from_secs(7),
        "默认端点独享池应保留 llm.connect_timeout_secs"
    );
    drop(client);
    drop(unset_connect);

    // 2) 启用 provider：不得被 [llm] 默认 2s 钳制，共享池与 registry 是同一实例。
    let mut cfg = Config::default();
    cfg.llm.providers.push(openai_provider_cfg());
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));
    let shared = client.http.as_ref().expect("shared http");
    let exposed = client.shared_http().expect("shared_http() 应暴露同一实例");
    assert!(Arc::ptr_eq(shared, &exposed));
    assert_eq!(
        shared.config().connect_timeout,
        Duration::from_secs(10),
        "启用 provider 时应保留共享传输默认 connect timeout"
    );
    let registry_shared = client
        .provider_registry
        .as_ref()
        .and_then(|r| r.shared_http())
        .expect("registry 必须使用同一共享客户端");
    assert!(
        Arc::ptr_eq(shared, &registry_shared),
        "默认端点与 ProviderRegistry 必须共享同一 Arc<SharedHttpClient>"
    );
    drop(client);

    // 3) 显式 HTTP 环境变量始终优先。
    let _env_connect = unsafe { EnvVarGuard::set("NOEMA_HTTP_CONNECT_TIMEOUT_SECS", "5") };
    let _env_req = unsafe { EnvVarGuard::set("NOEMA_HTTP_REQUEST_TIMEOUT_SECS", "60") };
    let cfg = Config::default();
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));
    let shared = client.http.as_ref().expect("shared http");
    assert_eq!(shared.config().connect_timeout, Duration::from_secs(5));
    assert_eq!(shared.config().request_timeout, Duration::from_secs(60));
    drop(client);
    // 显式 env 守卫先恢复为 unset，再由最早的外层守卫恢复宿主原值。
    drop(_env_req);
    drop(_env_connect);
}

#[tokio::test]
async fn token_usage_records_provider_reported_tokens() {
    let endpoint = mock_server_once(
        r#"{"model":"m","choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":120,"completion_tokens":34}}"#,
    );
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    client.chat("", "hi", false).await.expect("mock 响应应成功");

    let usage = client.token_usage().expect("provider 上报了 usage");
    assert_eq!(usage.prompt_tokens, 120);
    assert_eq!(usage.completion_tokens, 34);
    assert_eq!(usage.calls, 1);
    assert_eq!(usage.total_tokens(), 154);
}

#[tokio::test]
async fn prompt_truncation_is_detected_when_provider_reports_fewer_tokens() {
    // provider 静默裁剪 prompt（本地 ollama 的 num_ctx 较小时会保留尾部、
    // 丢掉开头且不报错）→ 引擎必须能察觉并提示。
    let endpoint = mock_server_once(
        r#"{"model":"m","choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":20,"completion_tokens":5}}"#,
    );
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    let long_prompt = "x".repeat(8000);
    client.chat("sys", &long_prompt, false).await.expect("mock 响应应成功");

    assert!(
        client.prompt_truncated(),
        "上报 token 远小于实际发送量时应判定为截断"
    );
}

#[tokio::test]
async fn prompt_truncation_not_flagged_when_tokens_match() {
    let endpoint = mock_server_once(
        r#"{"model":"m","choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":20,"completion_tokens":5}}"#,
    );
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    client.chat("sys", "hi", false).await.expect("mock 响应应成功");

    assert!(!client.prompt_truncated(), "正常长度不应判定为截断");
}

#[test]
fn estimate_tokens_counts_cjk_and_ascii_differently() {
    // 100 个汉字 ≈ 100 token；400 个 ASCII ≈ 100 token。
    let cjk = "字".repeat(100);
    let ascii = "a".repeat(400);
    assert_eq!(estimate_tokens(&cjk), 100);
    assert_eq!(estimate_tokens(&ascii), 100);
}

#[tokio::test]
async fn token_usage_is_unknown_when_provider_omits_usage() {
    // 没有 usage 字段时必须报「未知」（None），而不是补 0 ——
    // 补 0 会把「未上报」混进成本均值里。
    let endpoint = mock_server_once(r#"{"model":"m","choices":[{"message":{"content":"ok"}}]}"#);
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = DynamicLlmClient::new(Arc::new(RwLock::new(cfg)));

    client.chat("", "hi", false).await.expect("mock 响应应成功");

    assert!(client.token_usage().is_none(), "未上报 usage 时应为 None");
}

#[tokio::test]
async fn scope_usage_captures_reported_tokens_deterministically() {
    let endpoint = mock_server_once(
        r#"{"model":"m","choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":11,"completion_tokens":7}}"#,
    );
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = Arc::new(DynamicLlmClient::new(Arc::new(RwLock::new(cfg))));
    let c = client.clone();

    let (res, usage) =
        DynamicLlmClient::scope_usage(async move { c.chat("", "hi", false).await }).await;
    res.expect("mock 响应应成功");
    let usage = usage.expect("作用域内应捕获上报 usage");
    assert_eq!(usage.prompt_tokens, 11);
    assert_eq!(usage.completion_tokens, 7);
    assert_eq!(usage.calls, 1);
    // 全局累计仍应可见
    let global = client.token_usage().expect("全局也应有 usage");
    assert_eq!(global.prompt_tokens, 11);
    assert_eq!(global.completion_tokens, 7);
}

#[tokio::test]
async fn scope_usage_is_unknown_when_provider_omits_usage() {
    let endpoint = mock_server_once(r#"{"model":"m","choices":[{"message":{"content":"ok"}}]}"#);
    let mut cfg = Config::default();
    cfg.llm.endpoint = endpoint;
    let client = Arc::new(DynamicLlmClient::new(Arc::new(RwLock::new(cfg))));
    let c = client.clone();

    let (res, usage) =
        DynamicLlmClient::scope_usage(async move { c.chat("", "hi", false).await }).await;
    res.expect("mock 响应应成功");
    assert!(
        usage.is_none(),
        "未上报 usage 时作用域应为 None（未知 ≠ 0）"
    );
    assert!(DynamicLlmClient::current_scope_usage_snapshot().is_none());
}

#[tokio::test]
async fn scope_usage_isolates_concurrent_scopes() {
    let ep1 = mock_server_once(
        r#"{"model":"m","choices":[{"message":{"content":"a"}}],"usage":{"prompt_tokens":10,"completion_tokens":1}}"#,
    );
    let ep2 = mock_server_once(
        r#"{"model":"m","choices":[{"message":{"content":"b"}}],"usage":{"prompt_tokens":20,"completion_tokens":2}}"#,
    );
    let mut cfg1 = Config::default();
    cfg1.llm.endpoint = ep1;
    let mut cfg2 = Config::default();
    cfg2.llm.endpoint = ep2;
    let c1 = Arc::new(DynamicLlmClient::new(Arc::new(RwLock::new(cfg1))));
    let c2 = Arc::new(DynamicLlmClient::new(Arc::new(RwLock::new(cfg2))));
    let c1a = c1.clone();
    let c2a = c2.clone();

    let f1 = DynamicLlmClient::scope_usage(async move { c1a.chat("", "hi", false).await });
    let f2 = DynamicLlmClient::scope_usage(async move { c2a.chat("", "hi", false).await });
    let ((r1, u1), (r2, u2)) = tokio::join!(f1, f2);
    r1.expect("mock1 ok");
    r2.expect("mock2 ok");

    let u1 = u1.expect("scope1 usage");
    let u2 = u2.expect("scope2 usage");
    assert_eq!(u1.prompt_tokens, 10);
    assert_eq!(u1.completion_tokens, 1);
    assert_eq!(u2.prompt_tokens, 20);
    assert_eq!(u2.completion_tokens, 2);

    // 各自全局累计仅反映自身调用（独立 client 实例）
    let g1 = c1.token_usage().expect("g1");
    let g2 = c2.token_usage().expect("g2");
    assert_eq!(g1.prompt_tokens, 10);
    assert_eq!(g2.prompt_tokens, 20);
}
