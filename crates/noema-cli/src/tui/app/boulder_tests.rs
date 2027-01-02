use super::*;

fn boulder_app(data_dir: &std::path::Path) -> App {
    let mut app = App::new(
        data_dir.to_path_buf(),
        "127.0.0.1:1".into(),
        "http://[::1]:8080".into(),
    );
    app.boulder_dirty = true;
    app
}

#[tokio::test]
async fn save_boulder_roundtrip_and_overwrite_without_tmp_residue() {
    let dir = tempfile::tempdir().expect("创建临时目录");
    let mut app = boulder_app(dir.path());
    app.session_filter = "filter-one".into();
    app.save_boulder();
    assert!(!app.boulder_dirty, "保存成功后 dirty 应清零");
    let content = std::fs::read_to_string(&app.boulder_path).expect("boulder 应存在");
    let state: BoulderState = serde_json::from_str(&content).expect("boulder 内容应可反序列化往返");
    assert_eq!(state.session_filter, "filter-one");

    // 第二次保存覆盖：改字段、重置 dirty 后再保存。
    app.session_filter = "filter-two".into();
    app.boulder_dirty = true;
    app.save_boulder();
    assert!(!app.boulder_dirty);
    let content2 = std::fs::read_to_string(&app.boulder_path).expect("boulder 应存在");
    let state2: BoulderState = serde_json::from_str(&content2).expect("覆盖后应可往返");
    assert_eq!(state2.session_filter, "filter-two");

    // 无临时残留：父目录只剩目标文件。
    let parent = app.boulder_path.parent().expect("应有父目录").to_path_buf();
    let names: Vec<String> = std::fs::read_dir(&parent)
        .expect("应能读父目录")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert_eq!(names, vec!["boulder.json".to_string()]);
}

#[tokio::test]
async fn save_boulder_failure_keeps_dirty() {
    let dir = tempfile::tempdir().expect("创建临时目录");
    // 父路径位置放一个普通文件，使 create_dir_all 必然失败。
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, "not a dir").expect("应能写 blocker 文件");
    let mut app = boulder_app(dir.path());
    app.boulder_path = blocker.join(".omo").join("boulder.json");
    app.boulder_dirty = true;
    app.save_boulder();
    assert!(app.boulder_dirty, "失败时 dirty 应仍为真");
    assert!(
        app.log.iter().any(|e| matches!(e, LogEntry::Error(_))),
        "失败应走 add_log(LogEntry::Error)"
    );
    assert!(!app.boulder_path.exists(), "失败不应产出目标文件");
}
