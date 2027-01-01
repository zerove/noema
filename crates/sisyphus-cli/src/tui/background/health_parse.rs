use super::CognitiveStageMetricRow;

pub(crate) fn parse_cognitive_stage_metrics_response(
    raw: &serde_json::Value,
) -> Option<Vec<CognitiveStageMetricRow>> {
    serde_json::from_value::<Vec<CognitiveStageMetricRow>>(raw.get("stages")?.clone()).ok()
}

/// 解析 `/health/deep` JSON 响应到 `(all_ok, components, raw)`。
/// 该函数是纯函数，便于单元测试覆盖边界条件。
pub(crate) fn parse_health_deep_response(
    raw: &serde_json::Value,
) -> Option<(
    bool,
    serde_json::Map<String, serde_json::Value>,
    serde_json::Value,
)> {
    let components = raw.get("components").and_then(|v| v.as_object())?.clone();

    // The bridge reports the verdict as a top-level `status` of "ok" /
    // "degraded"; it has no `all_ok` member. Prefer that, and otherwise
    // derive it from the component statuses using the same rule the bridge
    // applies -- "absent" is not a degradation (a CLI-mode bridge has no
    // shared HTTP client by design).
    let all_ok = match raw.get("status").and_then(|v| v.as_str()) {
        Some("ok") => true,
        Some("degraded") => false,
        _ => components.values().all(|c| {
            matches!(
                c.get("status").and_then(|v| v.as_str()),
                Some("ok") | Some("absent")
            )
        }),
    };

    Some((all_ok, components, raw.clone()))
}
