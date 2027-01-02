use super::parse_metadata;

#[test]
fn parse_metadata_合法_json() {
    let value = parse_metadata(r#"{"source":"test","n":1}"#).expect("合法 JSON 应解析成功");
    assert_eq!(value, serde_json::json!({"source": "test", "n": 1}));
}

#[test]
fn parse_metadata_坏_json_返回错误() {
    let result = parse_metadata("{不是合法 JSON");
    assert!(
        result.is_err(),
        "坏 JSON 应返回 Err 供调用方 warn，实际: {result:?}"
    );
}

#[test]
fn parse_metadata_空字符串_返回错误() {
    let result = parse_metadata("");
    assert!(
        result.is_err(),
        "空字符串应返回 Err 供调用方 warn，实际: {result:?}"
    );
}
