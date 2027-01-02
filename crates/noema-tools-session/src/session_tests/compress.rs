use super::*;

#[test]
fn test_session_compress() {
    let (_d, path) = fresh_db();
    let s = session_create(&path, "compress").unwrap();
    let s = session_add_message(&path, &s.id, "assistant", "msg 1").unwrap();
    let s = session_add_message(&path, &s.id, "user", "msg 2").unwrap();

    // Compress with low threshold to force compression
    let s = session_compress(&path, &s.id, &CompressStrategy::Threshold(0)).unwrap();

    assert_eq!(s.messages.len(), 1);
    assert!(s.messages[0].is_compressed);
    assert_eq!(s.messages[0].role, "system");
    assert!(s.metadata.contains_key("compressed_0"));
    assert!(s.metadata.contains_key("compressed_1"));
}
