use async_trait::async_trait;
use noema_llm_traits::LlmClient;
use serde_json::{json, Value};

use crate::model_router::ModelConfig;

use super::{record_llm_chat_call, ChatMessage, ChatRole, DynamicLlmClient, RequestGuard};

#[async_trait]
impl LlmClient for DynamicLlmClient {
    async fn generate(&self, prompt: &str) -> Result<String, noema_types::TypesError> {
        self.chat("", prompt, false).await
    }

    async fn chat(
        &self,
        system: &str,
        user: &str,
        json_mode: bool,
    ) -> Result<String, noema_types::TypesError> {
        let start_time = std::time::Instant::now();

        // We'll need the model name for per-model fast-fail. Resolve early.
        let (api_key, endpoint, model) = {
            let category = self
                .current_category
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            if let Some(cat_name) = category {
                let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(cat_cfg) = cfg.llm.categories.get(&cat_name) {
                    if let Some(strategy) = &cat_cfg.strategy {
                        if let Ok(selected) = self.router.select(user, strategy) {
                            let (resolved_api, _, _) = self.get_params_for_category(&cat_name);
                            (resolved_api, selected.endpoint, selected.name)
                        } else {
                            self.get_params_for_category(&cat_name)
                        }
                    } else {
                        self.get_params_for_category(&cat_name)
                    }
                } else {
                    self.get_params_for_category(&cat_name)
                }
            } else {
                self.get_current_params()
            }
        };

        let prompt_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            system.hash(&mut h);
            "\n".hash(&mut h);
            user.hash(&mut h);
            format!("{:x}", h.finish())
        };
        let llm_key = format!("{}|{}|{}|{}", model, endpoint, json_mode, prompt_hash);
        let (llm_calls, repeated, llm_repeat_calls) = record_llm_chat_call(&llm_key);
        tracing::debug!(
            model = %model,
            json_mode,
            llm_calls,
            repeated,
            llm_repeat_calls,
            "llm.chat shadow (observe-only)"
        );

        // ── Per-model fast-fail cooling ───────────────────────────────
        // If a recent connection-level failure was recorded for this model,
        // reject the call immediately (no network attempt) so an unreachable
        // model degrades the cognitive loop in ~ms instead of stalling.
        if self.fast_fail_active(&model) {
            return Err(noema_types::TypesError::InternalError(format!(
                "Model {model} unavailable (fast-fail cooling, previous call failed)"
            )));
        }

        // ── Try provider registry fallback chain first ─────────────
        if let Some(ref registry) = self.provider_registry {
            if !registry.fallback_order().is_empty() {
                let chat_messages = vec![ChatMessage {
                    role: ChatRole::User,
                    content: user.to_string(),
                }];
                match registry.chat_with_fallback(system, &chat_messages, json_mode).await {
                    Ok(response) => {
                        // Record cost via router
                        let token_estimate = (response.content.len() / 4).max(1) as u64;
                        self.router.record_usage(&response.model, 0.0, token_estimate);
                        self.token_usage.record(response.input_tokens, response.output_tokens);
                        self.note_prompt_truncation(
                            &format!("{system}\n{user}"),
                            response.input_tokens,
                        );
                        self.clear_fast_fail(&model);
                        return Ok(response.content);
                    },
                    Err(e) => {
                        // All providers failed — log warning and fall through to default endpoint
                        tracing::warn!(target: "llm", "All providers failed, falling back to default endpoint: {e}");
                    },
                }
            }
        }

        // 1. Budget Pre-check
        let context =
            self.current_context.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        if let (Some(provider), Some(ctx)) = (&self.budget_provider, context.clone()) {
            let estimated_cost = 0.01;
            if let Err(e) =
                provider.check_budget(&ctx.project_id, &ctx.goal_id, estimated_cost).await
            {
                let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
                if cfg.llm.budget_mode == noema_config::BudgetMode::Strict {
                    return Err(noema_types::TypesError::InternalError(format!(
                        "Budget exceeded (Strict Mode): {e}"
                    )));
                }
                tracing::warn!(target: "llm", "Budget warning for {}: {}", ctx.goal_id, e);
            }
        }

        // Auto-register the current model with the router for cost tracking
        self.router.register_model(ModelConfig {
            name: model.clone(),
            cost_per_1k_tokens: 0.01,
            provider: "default".into(),
            max_tokens: 128_000,
            endpoint: endpoint.clone(),
            complexity_ceiling: 100,
        });

        // Check circuit breaker before making the call
        self.breaker.check_state(&model).map_err(|e| {
            noema_types::TypesError::InternalError(format!(
                "LLM call blocked by circuit breaker ({model}): {e}"
            ))
        })?;

        // 共享客户端在构造期失败时（极少数：TLS/分配器），显式返回原因而非 panic。
        let http = match self.http.as_ref() {
            Some(http) => http,
            None => {
                return Err(noema_types::TypesError::InternalError(format!(
                    "shared HTTP client unavailable: {}",
                    self.http_error.as_deref().unwrap_or("unknown error")
                )));
            },
        };

        let messages = vec![
            json!({ "role": "system", "content": system }),
            json!({ "role": "user", "content": user }),
        ];

        let mut body = json!({
            "model": model,
            "messages": messages,
            "temperature": 0.1,
        });

        if json_mode {
            body["response_format"] = json!({ "type": "json_object" });
        }

        let request_timeout = self.default_request_timeout(http.config().request_timeout);

        if !http.on_request_start() {
            return Err(noema_types::TypesError::InternalError(format!(
                "shared HTTP client is closed; refusing LLM request for {model}"
            )));
        }
        // 从发送到响应体解析完成都持有 guard，任何错误/early-return 都会收尾计数。
        let mut req_guard = RequestGuard::new(http.clone());

        let res = match tokio::time::timeout(
            request_timeout,
            http.http()
                .post(&endpoint)
                // 每次调用按当前配置下发请求超时（请求级 timeout 覆盖共享 client
                // 的传输上限，并已与共享上限取 min）。
                .timeout(request_timeout)
                .header("Authorization", format!("Bearer {api_key}"))
                .json(&body)
                .send(),
        )
        .await
        {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                req_guard.mark_errored();
                self.breaker.on_failure(&model);
                self.trip_fast_fail(&model);
                // 连接/请求超时与「连不上」是两类不同问题，混在 "HTTP request failed"
                // 里用户无法判断该改超时还是改端点 —— 这里显式区分。
                if e.is_timeout() {
                    // 连接阶段与「已连上但响应慢」是两类问题：前者是端点不可达，
                    // 调大超时毫无用处；后者才是慢模型/慢网关。混为一谈会把用户
                    // 引向错误的修复方向。
                    return Err(noema_types::TypesError::InternalError(if e.is_connect() {
                        format!(
                            "LLM connect failed for {model} at {endpoint} (endpoint unreachable or port not listening)"
                        )
                    } else {
                        format!(
                            "LLM request timed out after {}s for {model} (raise `request_timeout_secs` for slow/local providers)",
                            request_timeout.as_secs()
                        )
                    }));
                }
                return Err(noema_types::TypesError::InternalError(format!(
                    "HTTP request failed: {e}"
                )));
            },
            Err(_) => {
                req_guard.mark_errored();
                self.breaker.on_failure(&model);
                self.trip_fast_fail(&model);
                return Err(noema_types::TypesError::InternalError(format!(
                    "HTTP request timed out for {model}"
                )));
            },
        };

        let status = res.status();
        let response_json: Value = match res.json().await {
            Ok(j) => j,
            Err(e) => {
                req_guard.mark_errored();
                self.breaker.on_failure(&model);
                return Err(noema_types::TypesError::InternalError(format!(
                    "Failed to parse response JSON: {e}"
                )));
            },
        };

        if !status.is_success() {
            req_guard.mark_errored();
            self.breaker.on_failure(&model);
            let error_obj = if response_json.is_array() {
                &response_json[0]["error"]
            } else {
                &response_json["error"]
            };
            let error_msg = error_obj["message"].as_str().unwrap_or("unknown error");
            return Err(noema_types::TypesError::InternalError(format!(
                "LLM API error ({}): {}",
                status.as_u16(),
                error_msg
            )));
        }

        let content = response_json["choices"][0]["message"]["content"]
            .as_str()
            .map(std::string::ToString::to_string);

        let duration_secs = start_time.elapsed().as_secs_f64();

        if let Some(text) = content {
            // HTTP 交互已完成，后续预算记录不应再计入 HTTP in-flight。
            drop(req_guard);
            self.breaker.on_success(&model);
            self.clear_fast_fail(&model);
            // provider 上报的 usage 才是真实值；缺失时保持「未知」而不是补 0。
            self.token_usage.record(
                response_json["usage"]["prompt_tokens"].as_u64(),
                response_json["usage"]["completion_tokens"].as_u64(),
            );
            self.note_prompt_truncation(
                &format!("{system}\n{user}"),
                response_json["usage"]["prompt_tokens"].as_u64(),
            );
            let token_estimate = (text.len() / 4).max(1) as u64;
            let actual_cost = (token_estimate as f64 / 1000.0) * 0.01;
            self.router.record_usage(&model, 0.0, token_estimate);

            if let (Some(provider), Some(ctx)) = (&self.budget_provider, context) {
                let _ = provider
                    .record_actual_cost(&ctx.project_id, &ctx.goal_id, actual_cost, duration_secs)
                    .await;
            }

            tracing::debug!(
                model = %model,
                json_mode,
                duration_ms = (duration_secs * 1000.0) as u64,
                response_chars = text.len(),
                prompt_tokens = response_json["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
                completion_tokens = response_json["usage"]["completion_tokens"].as_u64().unwrap_or(0),
                "llm.chat completed"
            );
            Ok(text)
        } else {
            req_guard.mark_errored();
            self.breaker.on_failure(&model);
            Err(noema_types::TypesError::InternalError(
                "LLM response missing content field".into(),
            ))
        }
    }

    fn get_params_for(&self, agent_id: &str) -> (String, String, String) {
        let cfg = self.config.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        let override_fields = cfg.llm.agents.get(agent_id).map(|override_| {
            (
                override_.endpoint.clone(),
                override_.api_key.clone(),
                override_.model.clone(),
            )
        });
        Self::params_with_override(&cfg, override_fields)
    }

    fn breaker(&self) -> noema_circuit_breaker::CircuitBreaker {
        self.breaker.clone()
    }

    async fn shutdown(&self, wait: std::time::Duration) -> Result<(), String> {
        // 默认端点与 provider 共用同一 SharedHttpClient：一次 shutdown 覆盖全部流量。
        // None 表示构造期失败（无资源可关）→ Ok。
        match self.http.as_ref() {
            Some(shared) => shared.shutdown(wait).await,
            None => Ok(()),
        }
    }

    /// 暴露底层 shared_http（用于 /api/metrics 等指标端点）。
    /// 默认端点与 provider 流量都计入同一份计数。
    fn http_stats(&self) -> Option<noema_http_stats::HttpClientStats> {
        self.http.as_ref().map(|c| c.stats())
    }

    /// provider 上报的 token 用量；从未上报过则返回 `None`（未知 ≠ 0）。
    fn token_usage(&self) -> Option<noema_llm_traits::LlmTokenUsage> {
        let snapshot = self.token_usage.snapshot();
        (snapshot.calls > 0).then_some(snapshot)
    }
}
