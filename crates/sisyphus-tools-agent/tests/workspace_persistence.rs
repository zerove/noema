//! 工作区注册表持久化与 project_id 唯一性回归。

use std::sync::Arc;

use sisyphus_config::CacheConfig;
use sisyphus_mem::MfsStore;
use sisyphus_sop_model::StateStore;
use sisyphus_tools_agent::workspace_manager::WorkspaceManager;

#[tokio::test]
async fn test_workspace_registry_persists_across_restart_and_isolates_state() {
    let dir = tempfile::tempdir().expect("创建临时目录失败");
    let db_url = format!("sqlite:{}", dir.path().join("workspaces.db").display());
    let cache = CacheConfig::default();

    let (ws_a_id, ws_b_id) = {
        let store = Arc::new(MfsStore::new(&db_url, &cache).await.expect("首次打开状态库失败"));
        let state: Arc<dyn StateStore> = store.clone();
        let manager = WorkspaceManager::new(state);
        manager.init().await.expect("首次初始化 WorkspaceManager 失败");

        let ws_a = manager
            .create_workspace("Alpha".into(), "proj_alpha".into(), "/tmp/alpha".into())
            .await
            .expect("创建工作区 Alpha 失败");
        let ws_b = manager
            .create_workspace("Beta".into(), "proj_beta".into(), "/tmp/beta".into())
            .await
            .expect("创建工作区 Beta 失败");
        manager.switch_workspace(&ws_b.id).await.expect("切换到 Beta 失败");

        store
            .set_state_json("proj_alpha", "session", serde_json::json!({"v": "a"}))
            .await
            .expect("写入 Alpha 状态失败");
        store
            .set_state_json("proj_beta", "session", serde_json::json!({"v": "b"}))
            .await
            .expect("写入 Beta 状态失败");
        store.flush().await.expect("flush 失败");

        (ws_a.id.clone(), ws_b.id.clone())
    };

    let store = Arc::new(MfsStore::new(&db_url, &cache).await.expect("重启后打开状态库失败"));
    let state: Arc<dyn StateStore> = store.clone();
    let manager = WorkspaceManager::new(state);
    manager.init().await.expect("重启后初始化 WorkspaceManager 失败");

    let workspaces = manager.list_workspaces().await;
    assert_eq!(
        workspaces.len(),
        2,
        "重启后应恢复两个工作区: {workspaces:?}"
    );
    assert!(workspaces.iter().any(|ws| ws.id == ws_a_id && ws.project_id == "proj_alpha"));

    let current = manager.get_current().await.expect("重启后未恢复当前工作区");
    assert_eq!(current.id, ws_b_id, "当前工作区应恢复到重启前切换的 Beta");

    assert_eq!(
        store.get_state_json("proj_alpha", "session").await.expect("读取 Alpha 状态失败"),
        Some(serde_json::json!({"v": "a"}))
    );
    assert_eq!(
        store.get_state_json("proj_beta", "session").await.expect("读取 Beta 状态失败"),
        Some(serde_json::json!({"v": "b"}))
    );
}

#[tokio::test]
async fn test_workspace_project_id_is_unique() {
    let store = Arc::new(
        MfsStore::new("sqlite::memory:", &CacheConfig::default()).await.expect("打开状态库失败"),
    );
    let state: Arc<dyn StateStore> = store;
    let manager = WorkspaceManager::new(state);
    manager.init().await.expect("初始化 WorkspaceManager 失败");

    manager
        .create_workspace("Alpha".into(), "proj_shared".into(), "/tmp/a".into())
        .await
        .expect("首次绑定 project_id 应成功");

    let err = manager
        .create_workspace("Duplicate".into(), "proj_shared".into(), "/tmp/b".into())
        .await
        .expect_err("重复绑定同一 project_id 必须被拒绝");
    assert!(
        err.to_string().contains("proj_shared"),
        "错误信息应指出冲突的 project_id: {err}"
    );
    assert_eq!(
        manager.list_workspaces().await.len(),
        1,
        "被拒绝的工作区不得写入注册表"
    );
}
