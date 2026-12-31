//! 多工作区 state 隔离回归：
//! - project_id 含分隔符/通配符时不得与另一个工作区的 key 撞键或越界列出；
//! - 失败节点统计（trace）支持按 project_id 作用域过滤；
//! - 文件库重启后各工作区数据仍相互隔离。

use serde_json::json;
use sisyphus_config::CacheConfig;
use sisyphus_mem::MfsStore;
use sisyphus_sop_model::StateStore;

#[tokio::test]
async fn test_colon_project_id_does_not_collide_with_key() {
    let store = MfsStore::new("sqlite::memory:", &CacheConfig::default())
        .await
        .expect("初始化内存状态库失败");

    // 旧实现直接拼 `project_id:key`：`team` + `alpha:secret` 与
    // `team:alpha` + `secret` 都落到 `team:alpha:secret`，跨工作区串数据。
    store.set_state_json("team", "alpha:secret", json!("from-team")).await.expect("写入 team 失败");
    store
        .set_state_json("team:alpha", "secret", json!("from-team-alpha"))
        .await
        .expect("写入 team:alpha 失败");
    store.flush().await.expect("flush 失败");

    assert_eq!(
        store.get_state_json("team", "alpha:secret").await.expect("读取 team 失败"),
        Some(json!("from-team")),
        "含冒号的 project_id 不得覆盖/读取另一个工作区的值"
    );
    assert_eq!(
        store.get_state_json("team:alpha", "secret").await.expect("读取 team:alpha 失败"),
        Some(json!("from-team-alpha"))
    );

    assert_eq!(
        store.list_keys_with_prefix(Some("team"), "").await.expect("列出 team 失败"),
        vec!["alpha:secret".to_string()]
    );
    assert_eq!(
        store.list_keys_with_prefix(Some("team:alpha"), "").await.expect("列出 team:alpha 失败"),
        vec!["secret".to_string()]
    );

    // 删除一个工作区的键不得影响另一个工作区。
    store.delete_state("team", "alpha:secret").await.expect("删除失败");
    store.flush().await.expect("flush 删除失败");
    assert_eq!(
        store.get_state_json("team", "alpha:secret").await.expect("读取已删键失败"),
        None
    );
    assert_eq!(
        store.get_state_json("team:alpha", "secret").await.expect("读取另一工作区失败"),
        Some(json!("from-team-alpha"))
    );
}

#[tokio::test]
async fn test_list_keys_escapes_like_wildcards() {
    let store = MfsStore::new("sqlite::memory:", &CacheConfig::default())
        .await
        .expect("初始化内存状态库失败");

    store.set_state_json("proj_a", "k", json!(1)).await.expect("写入失败");
    store.set_state_json("proj_a", "literal%key", json!(2)).await.expect("写入失败");
    store.set_state_json("proj_a", "literalXkey", json!(3)).await.expect("写入失败");
    // project_id `projXa` 在旧 LIKE 模式下会被 `proj_a` 的 `_` 通配符命中。
    store.set_state_json("projXa", "foreign", json!(4)).await.expect("写入失败");
    store.flush().await.expect("flush 失败");

    let all = store.list_keys_with_prefix(Some("proj_a"), "").await.expect("列出失败");
    assert_eq!(
        all,
        vec![
            "k".to_string(),
            "literal%key".to_string(),
            "literalXkey".to_string()
        ],
        "project_id 中的 `_` 不得当成通配符匹配到 projXa"
    );

    let pct =
        store.list_keys_with_prefix(Some("proj_a"), "literal%key").await.expect("按前缀列出失败");
    assert_eq!(
        pct,
        vec!["literal%key".to_string()],
        "prefix 中的 `%` 必须按字面量匹配，不能命中 literalXkey"
    );
}

#[tokio::test]
async fn test_failed_node_stats_are_project_scoped() {
    let store = MfsStore::new("sqlite::memory:", &CacheConfig::default())
        .await
        .expect("初始化内存状态库失败");

    for _ in 0..2 {
        store
            .record_trace_event("proj-a", "sop-1", "node-alpha", "error", None, 1, 1)
            .await
            .expect("记录 proj-a trace 失败");
    }
    for _ in 0..3 {
        store
            .record_trace_event("proj-b", "sop-2", "node-beta", "error", None, 1, 1)
            .await
            .expect("记录 proj-b trace 失败");
    }

    let a = store.get_most_failed_nodes_for_project("proj-a", 1).await.expect("查询 proj-a 失败");
    assert_eq!(a, vec![("node-alpha".to_string(), 2)]);

    let b = store.get_most_failed_nodes_for_project("proj-b", 1).await.expect("查询 proj-b 失败");
    assert_eq!(b, vec![("node-beta".to_string(), 3)]);

    let empty =
        store.get_most_failed_nodes_for_project("proj-c", 1).await.expect("查询 proj-c 失败");
    assert!(
        empty.is_empty(),
        "无 trace 的工作区不得看到其他项目的失败节点: {empty:?}"
    );
}

#[tokio::test]
async fn test_workspace_state_persists_and_stays_isolated_across_restart() {
    let dir = tempfile::tempdir().expect("创建临时目录失败");
    let db_url = format!(
        "sqlite:{}",
        dir.path().join("workspace_isolation.db").display()
    );
    let config = CacheConfig::default();

    {
        let store = MfsStore::new(&db_url, &config).await.expect("首次打开文件库失败");
        store
            .set_state_json("workspace-a", "session", json!({"owner": "a"}))
            .await
            .expect("写入 workspace-a 失败");
        store
            .set_state_json("workspace-b", "session", json!({"owner": "b"}))
            .await
            .expect("写入 workspace-b 失败");
        store.set_state_json("workspace-a", "only_a", json!(true)).await.expect("写入 only_a 失败");
        store.flush().await.expect("flush 失败");
    }

    {
        let store = MfsStore::new(&db_url, &config).await.expect("重启后打开文件库失败");
        assert_eq!(
            store.get_state_json("workspace-a", "session").await.expect("读取 workspace-a 失败"),
            Some(json!({"owner": "a"}))
        );
        assert_eq!(
            store.get_state_json("workspace-b", "session").await.expect("读取 workspace-b 失败"),
            Some(json!({"owner": "b"}))
        );
        assert_eq!(
            store.get_state_json("workspace-b", "only_a").await.expect("读取 only_a 失败"),
            None,
            "workspace-b 不得读到 workspace-a 的键"
        );

        let a_keys = store
            .list_keys_with_prefix(Some("workspace-a"), "")
            .await
            .expect("列出 workspace-a 失败");
        assert_eq!(a_keys, vec!["only_a".to_string(), "session".to_string()]);
    }
}
