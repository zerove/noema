# unwrap/expect 生产路径基线（粗略）

- 生成时间: 2026-12-31
- 口径: 排除 `*/tests/*` `*/benches/*` `*/examples/*` `*_test*.rs`，并跳过 `#[cfg(test)]` 块（启发式）
- 注意: 仍可能包含少量非生产路径；用于排序优先级，不作为“零容忍”精确证明

## 总计: 44

## 按 crate 排序

- noema-visual: 20
- noema-bridge: 6
- noema-tests: 6
- noema-tools-audit: 3
- noema-metrics: 2
- noema-tools-llm-tools: 2
- noema-tools-system: 2
- noema-env-guard: 1
- noema-intel: 1
- noema-tools-http: 1

## 明细（前 200 条）

- `crates/noema-bridge/src/http_openapi.rs:284` let paths = doc.pointer("/paths").and_then(Value::as_object).expect("paths");
- `crates/noema-bridge/src/http_openapi.rs:391` .expect("composite 端点应声明 responses");
- `crates/noema-bridge/src/http_openapi.rs:405` .expect("500 响应应通过 $ref 指向一个具名 schema");
- `crates/noema-bridge/src/http_openapi.rs:411` .expect("CompositeExecuteErrorResponse 应有 properties");
- `crates/noema-bridge/src/http_openapi.rs:422` .expect("CompositeExecuteResponse 应有 properties");
- `crates/noema-bridge/src/http_openapi.rs:441` .expect("paths")
- `crates/noema-env-guard/src/lib.rs:50` //! 断言失败时，锁若因 panic 中毒（`.lock().unwrap()`），还会让后续所有
- `crates/noema-intel/src/tool_coder.rs:48` 7. Never use `unwrap()` or `expect()`; propagate errors with `?` or `map_err`.\n\
- `crates/noema-metrics/src/observability.rs:10` //!     init_tracing(TraceConfig::default()).unwrap();
- `crates/noema-metrics/src/observability.rs:24` //! init_tracing_with_otlp(config).unwrap();
- `crates/noema-tests/src/lib.rs:190` .expect("Failed to init MfsStore"),
- `crates/noema-tests/src/lib.rs:196` .expect("Failed to init NoemaStore");
- `crates/noema-tests/src/lib.rs:202` .expect("Failed to init VectorMemoryStore"),
- `crates/noema-tests/src/lib.rs:211` // through expect() rather than unwrap() so a malformed layout fails loudly
- `crates/noema-tests/src/lib.rs:216` .expect("crates/noema-tests must live two levels under the workspace root");
- `crates/noema-tests/src/lib.rs:220` .expect("Failed to init WasmToolExecutor"),
- `crates/noema-tools-audit/src/ignored.rs:323` let lit = concat!("x.", "expect(\"本用例已显式 #[ignore]，需网络\");");
- `crates/noema-tools-audit/src/todo_semantic.rs:28` ".expect(",
- `crates/noema-tools-audit/src/todo_semantic.rs:29` ".unwrap(",
- `crates/noema-tools-http/src/lib.rs:19` //! let client = SharedHttpClient::new(cfg).expect("build shared client");
- `crates/noema-tools-llm-tools/src/momus/code.rs:154` if (trimmed.contains(".unwrap()") || trimmed.contains(".expect("))
- `crates/noema-tools-llm-tools/src/momus/code.rs:162` message: "Found .unwrap() or .expect() in potentially production code.".into(),
- `crates/noema-tools-system/src/config_store.rs:19` /// let (store, config) = ConfigStore::load("config.toml").unwrap();
- `crates/noema-tools-system/src/config_store.rs:22` /// // 读当前配置：config.read().unwrap()
- `crates/noema-visual/src/lib.rs:755` .expect("离线 VLM fixture 必须是合法 JSON");
- `crates/noema-visual/src/lib.rs:758` .expect("fixture 缺少 message.content");
- `crates/noema-visual/src/lib.rs:764` expected["description"].as_str().expect("expected.description 缺失")
- `crates/noema-visual/src/lib.rs:767` expected["confidence"].as_f64().expect("expected.confidence 缺失") as f32;
- `crates/noema-visual/src/lib.rs:775` let expected_elements = expected["elements"].as_array().expect("expected.elements 缺失");
- `crates/noema-visual/src/lib.rs:780` expected_el["label"].as_str().expect("expected element.label 缺失")
- `crates/noema-visual/src/lib.rs:783` expected_el["bounding_box"].as_array().expect("expected element.bounding_box 缺失");
- `crates/noema-visual/src/lib.rs:786` .map(|v| v.as_f64().expect("bounding_box 坐标应为数字") as f32)
- `crates/noema-visual/src/lib.rs:790` expected_el["confidence"].as_f64().expect("expected element.confidence 缺失")
- `crates/noema-visual/src/lib.rs:797` let serialized = serde_json::to_value(&result).expect("结果应可序列化");
- `crates/noema-visual/src/lib.rs:800` .expect("display_contract.result_fields 缺失")
- `crates/noema-visual/src/lib.rs:802` .map(|v| v.as_str().expect("result_fields 应为字符串"))
- `crates/noema-visual/src/lib.rs:811` serialized["detected_elements"].as_array().expect("detected_elements 应为数组");
- `crates/noema-visual/src/lib.rs:814` .expect("display_contract.element_fields 缺失")
- `crates/noema-visual/src/lib.rs:816` .map(|v| v.as_str().expect("element_fields 应为字符串"))
- `crates/noema-visual/src/lib.rs:822` let bbox = element["bounding_box"].as_array().expect("bounding_box 应为数组");
- `crates/noema-visual/src/lib.rs:825` let value = coord.as_f64().expect("bounding_box 坐标应为数字");
- `crates/noema-visual/src/lib.rs:843` let provider = HttpVlmProvider::new(config).unwrap();
- `crates/noema-visual/src/lib.rs:851` let provider = provider_from_config(&cfg).expect("default config should build provider");
- `crates/noema-visual/src/lib.rs:855` .expect("simulated provider should analyze");
