//! Integration tests for sisyphus-visual
//! Tests the VisualPerceptionProvider trait implementations and VisualPerceptionManager

use std::sync::Arc;

use sisyphus_tools_llm_contract::DummyLlmClient;
use sisyphus_visual::{
    helpers::{base64_encode, is_png, PNG_MAGIC},
    simulated_visual_state, DetectedElement, HttpVlmProvider, SisyphusVisualProvider,
    VisualAnalysisResult, VisualError, VisualPerceptionManager, VisualPerceptionProvider,
    VlmProviderConfig,
};

#[test]
fn test_visual_error_display() {
    let err = VisualError::ProviderError("test error".into());
    assert!(err.to_string().contains("test error"));

    let err = VisualError::ProcessingError("processing failed".into());
    assert!(err.to_string().contains("processing failed"));

    let err = VisualError::InvalidRequest("invalid".into());
    assert!(err.to_string().contains("invalid"));

    let err = VisualError::HttpError("connection failed".into());
    assert!(err.to_string().contains("connection failed"));

    let err = VisualError::Timeout("timeout".into());
    assert!(err.to_string().contains("timeout"));
}

#[test]
fn test_visual_analysis_result_serialization() {
    let result = VisualAnalysisResult {
        description: "test description".into(),
        detected_elements: vec![
            DetectedElement {
                label: "button".into(),
                bounding_box: [10.0, 20.0, 100.0, 50.0],
                confidence: 0.95,
            },
            DetectedElement {
                label: "input".into(),
                bounding_box: [200.0, 300.0, 150.0, 30.0],
                confidence: 0.85,
            },
        ],
        confidence: 0.9,
    };
    let json = serde_json::to_string(&result).unwrap();
    let deserialized: VisualAnalysisResult = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized.description, "test description");
    assert_eq!(deserialized.detected_elements.len(), 2);
    assert_eq!(deserialized.detected_elements[0].label, "button");
    assert_eq!(deserialized.detected_elements[1].label, "input");
}

#[test]
fn test_vlm_provider_config_default() {
    let config = VlmProviderConfig::default();
    assert_eq!(config.model, "gpt-4o");
    assert_eq!(config.max_retries, 3);
    assert_eq!(config.timeout_secs, 30);
    assert_eq!(
        config.endpoint,
        "https://api.openai.com/v1/chat/completions"
    );
}

#[test]
fn test_base64_encode() {
    assert_eq!(base64_encode(b""), "");
    assert_eq!(base64_encode(b"f"), "Zg==");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert_eq!(base64_encode(b"foo"), "Zm9v");
    assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64_encode(b"hello world"), "aGVsbG8gd29ybGQ=");
}

#[test]
fn test_simulated_visual_state_is_deterministic_png() {
    let a = simulated_visual_state("fetch and process");
    let b = simulated_visual_state("fetch and process");
    let c = simulated_visual_state("different goal");

    assert_eq!(a.len(), 1024);
    assert_eq!(a, b); // Same seed = same output
    assert_ne!(a, c); // Different seed = different output
    assert!(is_png(&a)); // Must be valid PNG
}

#[test]
fn test_is_png_validates_correctly() {
    let valid_png = simulated_visual_state("test");
    assert!(is_png(&valid_png));

    let invalid_data = b"not a png";
    assert!(!is_png(invalid_data));

    let too_short = &PNG_MAGIC[..4];
    assert!(!is_png(too_short));

    let mut corrupted = PNG_MAGIC.to_vec();
    corrupted[0] = 0x00;
    assert!(!is_png(&corrupted));
}

#[tokio::test]
async fn test_mock_provider_analyze() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm));

    let result = provider.analyze_image(b"test image data", "describe this image").await.unwrap();

    assert!(result.description.contains("Simulated"));
    assert!(result.description.contains("describe this image"));
    assert_eq!(result.confidence, 0.9);
    assert!(result.detected_elements.is_empty());
}

#[tokio::test]
async fn test_mock_provider_analyze_visual_action() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm));

    // Test with different image data
    let result = provider.analyze_image(b"different image", "find button").await.unwrap();

    assert!(result.description.contains("Simulated"));
    assert!(result.description.contains("find button"));
    assert_eq!(result.confidence, 0.9);
}

#[tokio::test]
async fn test_mock_provider_embedding() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm));

    let embedding = provider.get_embedding(b"test image").await.unwrap();
    assert_eq!(embedding.len(), 512);
    assert!(embedding.iter().all(|&v| v == 0.1));
}

#[tokio::test]
async fn test_mock_provider_embedding_consistent() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm));

    let emb1 = provider.get_embedding(b"image1").await.unwrap();
    let emb2 = provider.get_embedding(b"image2").await.unwrap();

    // Mock always returns same vector
    assert_eq!(emb1, emb2);
    assert_eq!(emb1.len(), 512);
}

#[test]
fn test_http_provider_creation() {
    let config = VlmProviderConfig {
        api_key: "test-key".into(),
        endpoint: "https://api.example.com/v1/vision".into(),
        model: "test-model".into(),
        ..Default::default()
    };
    let provider = HttpVlmProvider::new(config).unwrap();
    // Just verify it doesn't panic
    assert!(format!("{:?}", provider).contains("HttpVlmProvider"));
}

#[tokio::test]
async fn test_http_provider_rejects_placeholder_bytes() {
    let config = VlmProviderConfig {
        api_key: "test-key".into(),
        endpoint: "https://api.example.com/v1/vision".into(),
        model: "test-model".into(),
        ..Default::default()
    };
    let provider = HttpVlmProvider::new(config).unwrap();

    // Non-PNG placeholder bytes must short-circuit without any HTTP call
    let embedding = provider.get_embedding(&[0u8; 64]).await.unwrap();
    assert_eq!(embedding.len(), 512);
    assert!(embedding.iter().all(|&v| v == 0.1));

    let analysis = provider.analyze_image(&[0u8; 64], "describe").await.unwrap();
    assert!(analysis.description.contains("Simulated"));
    assert_eq!(analysis.confidence, 0.9);
}

#[tokio::test]
async fn test_http_provider_accepts_valid_png() {
    let config = VlmProviderConfig {
        api_key: "test-key".into(),
        endpoint: "https://api.example.com/v1/vision".into(),
        model: "test-model".into(),
        ..Default::default()
    };
    let provider = HttpVlmProvider::new(config).unwrap();

    // Valid PNG should attempt HTTP call (will fail without real endpoint, but we test the path)
    let valid_png = simulated_visual_state("test goal");
    assert!(is_png(&valid_png));

    // This will fail because there's no real endpoint, but we can verify the path
    // by checking it doesn't return the simulated response
    let embedding_result = provider.get_embedding(&valid_png).await;
    // Should fail with HTTP error, not return mock vector
    assert!(embedding_result.is_err());
    if let Err(VisualError::HttpError(_)) = embedding_result {
        // Expected - no real server
    } else if let Err(VisualError::ProviderError(_)) = embedding_result {
        // Also acceptable - could be provider error
    } else {
        panic!("Expected HTTP or Provider error for valid PNG");
    }
}

#[tokio::test]
async fn test_http_provider_offline_fixture_display_contract() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/vlm_structured_response.json"))
            .expect("离线 VLM fixture 必须是合法 JSON");
    let response_body =
        serde_json::to_string(&fixture["response_body"]).expect("fixture response_body 应可序列化");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("绑定回环端口");
    let addr = listener.local_addr().expect("读取本地地址");
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let mut request = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = sock.read(&mut buf).await.expect("读取请求");
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
            if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&request[..pos]);
                let content_length = head
                    .lines()
                    .find_map(|line| {
                        let lower = line.to_ascii_lowercase();
                        lower
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                if request.len() >= pos + 4 + content_length {
                    break;
                }
            }
        }
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            response_body.len(),
            response_body
        );
        sock.write_all(response.as_bytes()).await.expect("写响应");
        sock.flush().await.expect("flush");
    });

    let provider = HttpVlmProvider::new(VlmProviderConfig {
        api_key: "offline-fixture-key".into(),
        endpoint: format!("http://{addr}/v1/chat/completions"),
        model: "fixture-vlm".into(),
        timeout_secs: 10,
        ..Default::default()
    })
    .expect("创建 HttpVlmProvider 失败");
    let llm = Arc::new(DummyLlmClient);
    let manager = VisualPerceptionManager::new(Arc::new(provider), llm);
    let png = simulated_visual_state("offline-vlm-fixture");

    let output = manager
        .process_visual_node(
            &sisyphus_sop_model::graph::NodeKind::VisualAnalysis {
                prompt: "描述这个界面".into(),
                image_source: "screenshot".into(),
            },
            &png,
        )
        .await
        .expect("离线 fixture 响应应被解析并序列化");
    server.await.expect("mock server task 失败");

    let parsed: VisualAnalysisResult =
        serde_json::from_str(&output).expect("节点输出应为 VisualAnalysisResult JSON");
    let expected = &fixture["expected"];
    assert_eq!(
        parsed.description,
        expected["description"].as_str().expect("expected.description 缺失")
    );
    let expected_elements = expected["elements"].as_array().expect("expected.elements 缺失");
    assert_eq!(parsed.detected_elements.len(), expected_elements.len());
    for (actual, expected_el) in parsed.detected_elements.iter().zip(expected_elements) {
        assert_eq!(
            actual.label,
            expected_el["label"].as_str().expect("expected element.label 缺失")
        );
    }

    // 消费方展示合约：输出是带稳定字段名的 JSON，bbox 为 4 个归一化坐标。
    let value: serde_json::Value = serde_json::from_str(&output).expect("节点输出应可解析为 JSON");
    for field in fixture["display_contract"]["result_fields"]
        .as_array()
        .expect("display_contract.result_fields 缺失")
    {
        let field = field.as_str().expect("result_fields 应为字符串");
        assert!(value.get(field).is_some(), "展示消费方缺少字段 {field}");
    }
    let elements = value["detected_elements"].as_array().expect("detected_elements 应为数组");
    for element in elements {
        for field in fixture["display_contract"]["element_fields"]
            .as_array()
            .expect("display_contract.element_fields 缺失")
        {
            let field = field.as_str().expect("element_fields 应为字符串");
            assert!(
                element.get(field).is_some(),
                "展示消费方元素缺少字段 {field}"
            );
        }
        let bbox = element["bounding_box"].as_array().expect("bounding_box 应为数组");
        assert_eq!(bbox.len(), 4);
    }
}

#[tokio::test]
async fn test_visual_perception_manager_visual_analysis() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm.clone()));
    let manager = VisualPerceptionManager::new(provider, llm);

    let result = manager
        .process_visual_node(
            &sisyphus_sop_model::graph::NodeKind::VisualAnalysis {
                prompt: "describe the UI".into(),
                image_source: "screen".into(),
            },
            b"test image",
        )
        .await
        .unwrap();

    // Result should be serialized JSON
    assert!(result.contains("Simulated"));
    assert!(result.contains("describe the UI"));
}

#[tokio::test]
async fn test_visual_perception_manager_visual_action() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm.clone()));
    let manager = VisualPerceptionManager::new(provider, llm);

    let result = manager
        .process_visual_node(
            &sisyphus_sop_model::graph::NodeKind::VisualAction {
                action_type: "click".into(),
                target_selector: "button#submit".into(),
                params: "{}".into(),
            },
            b"test image",
        )
        .await
        .unwrap();

    assert!(result.contains("Simulated"));
    assert!(result.contains("button#submit"));
    assert!(result.contains("click"));
}

#[tokio::test]
async fn test_visual_perception_manager_invalid_node() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm.clone()));
    let manager = VisualPerceptionManager::new(provider, llm);

    let result = manager
        .process_visual_node(
            &sisyphus_sop_model::graph::NodeKind::Test {
                command: "echo test".into(),
                workdir: None,
            },
            b"test image",
        )
        .await;

    assert!(result.is_err());
    if let Err(VisualError::InvalidRequest(msg)) = result {
        assert!(msg.contains("not a visual node"));
    } else {
        panic!("Expected InvalidRequest error");
    }
}

#[tokio::test]
async fn test_visual_perception_manager_embedding() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm.clone()));
    let manager = VisualPerceptionManager::new(provider, llm);

    let embedding = manager.get_embedding(b"test image").await.unwrap();
    assert_eq!(embedding.len(), 512);
    assert!(embedding.iter().all(|&v| v == 0.1));
}

#[tokio::test]
async fn test_mock_provider_multiple_analyses() {
    let llm = Arc::new(DummyLlmClient);
    let provider = Arc::new(SisyphusVisualProvider::new(llm));

    // Test multiple prompts
    let prompts = vec![
        "describe the screen",
        "find the login button",
        "what text is visible",
        "locate the menu",
    ];

    for prompt in prompts {
        let result = provider.analyze_image(b"test", prompt).await.unwrap();
        assert!(result.description.contains("Simulated"));
        assert!(result.description.contains(prompt));
    }
}

#[test]
fn test_detected_element_serialization() {
    let elem = DetectedElement {
        label: "test".into(),
        bounding_box: [1.0, 2.0, 3.0, 4.0],
        confidence: 0.5,
    };

    let json = serde_json::to_string(&elem).unwrap();
    let deserialized: DetectedElement = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized.label, "test");
    assert_eq!(deserialized.bounding_box, [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(deserialized.confidence, 0.5);
}

#[test]
fn test_vlm_config_with_custom_values() {
    let config = VlmProviderConfig {
        api_key: "custom-key".into(),
        endpoint: "https://custom.api.com/v1".into(),
        model: "custom-model".into(),
        max_retries: 5,
        timeout_secs: 60,
    };

    assert_eq!(config.api_key, "custom-key");
    assert_eq!(config.endpoint, "https://custom.api.com/v1");
    assert_eq!(config.model, "custom-model");
    assert_eq!(config.max_retries, 5);
    assert_eq!(config.timeout_secs, 60);
}

#[tokio::test]
async fn test_manager_with_http_provider_placeholder() {
    let config = VlmProviderConfig {
        api_key: "test-key".into(),
        endpoint: "https://api.example.com/v1/vision".into(),
        model: "test-model".into(),
        ..Default::default()
    };
    let http_provider = Arc::new(HttpVlmProvider::new(config).unwrap());
    let llm = Arc::new(DummyLlmClient);
    let manager = VisualPerceptionManager::new(http_provider, llm);

    // Test with placeholder bytes - should return simulated response
    let result = manager
        .process_visual_node(
            &sisyphus_sop_model::graph::NodeKind::VisualAnalysis {
                prompt: "test".into(),
                image_source: "screen".into(),
            },
            &[0u8; 64], // placeholder
        )
        .await
        .unwrap();

    assert!(result.contains("Simulated"));
}

#[tokio::test]
async fn test_manager_with_http_provider_png() {
    let config = VlmProviderConfig {
        api_key: "test-key".into(),
        endpoint: "https://api.example.com/v1/vision".into(),
        model: "test-model".into(),
        ..Default::default()
    };
    let http_provider = Arc::new(HttpVlmProvider::new(config).unwrap());
    let llm = Arc::new(DummyLlmClient);
    let manager = VisualPerceptionManager::new(http_provider, llm);

    // Test with valid PNG - should attempt HTTP call
    let valid_png = simulated_visual_state("test goal");
    let result = manager
        .process_visual_node(
            &sisyphus_sop_model::graph::NodeKind::VisualAnalysis {
                prompt: "test".into(),
                image_source: "screen".into(),
            },
            &valid_png,
        )
        .await;

    // Should fail with HTTP error since no real endpoint
    assert!(result.is_err());
    if let Err(VisualError::HttpError(_)) = result {
        // Expected
    } else if let Err(VisualError::ProviderError(_)) = result {
        // Also acceptable
    } else {
        panic!("Expected HTTP/Provider error, got: {:?}", result);
    }
}
