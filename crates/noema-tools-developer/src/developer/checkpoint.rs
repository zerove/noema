//! 检查点原子读写与清理。

use std::path::Path;

use crate::types::{DevCheckpoint, StepResult};
use crate::Developer;

impl Developer {
    /// Save a checkpoint after each completed step.
    ///
    /// 原子写：同目录临时文件写满并 sync 后 rename 到目标路径，避免读到半截 JSON。
    /// 失败不改签名（多处 best-effort 调用点），改用 `tracing::warn!` 带 dir 与
    /// error 让失败可见，但不把检查点故障升级为开发流程失败。
    pub(crate) async fn save_checkpoint(
        &self,
        goal: &str,
        project_context: &str,
        completed_ids: &[usize],
        results: &[StepResult],
        artifacts: &[String],
    ) {
        let Some(dir) = self.checkpoint_dir.clone() else {
            return;
        };
        let cp = DevCheckpoint {
            goal: goal.to_string(),
            project_context: project_context.to_string(),
            completed_step_ids: completed_ids.to_vec(),
            step_results: results.to_vec(),
            artifacts: artifacts.to_vec(),
        };
        let json = match serde_json::to_string_pretty(&cp) {
            Ok(json) => json,
            Err(e) => {
                tracing::warn!(
                    target: "dev",
                    dir = %dir.display(),
                    error = %e,
                    "checkpoint 序列化失败，跳过本次保存"
                );
                return;
            },
        };
        let dir_for_log = dir.clone();
        let write =
            // usage-scope: no-llm:checkpoint file IO offload, no LLM usage
            tokio::task::spawn_blocking(move || Self::write_checkpoint_atomic(&dir, &json)).await;
        match write {
            Ok(Ok(())) => {},
            Ok(Err(e)) => tracing::warn!(
                target: "dev",
                dir = %dir_for_log.display(),
                error = %e,
                "checkpoint 保存失败"
            ),
            Err(e) => tracing::warn!(
                target: "dev",
                dir = %dir_for_log.display(),
                error = %e,
                "checkpoint 保存任务失败"
            ),
        }
    }

    /// 同目录临时文件（进程 id + 纳秒时间戳）写满后 rename；失败清理临时文件并把
    /// 错误交给调用方记 warn。保留原有 `create_dir_all` 建目录行为，之外无新增行为。
    fn write_checkpoint_atomic(dir: &Path, json: &str) -> Result<(), std::io::Error> {
        use std::io::Write as _;
        std::fs::create_dir_all(dir)?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_path = dir.join(format!(
            ".dev_checkpoint.json.tmp-{}-{nanos}",
            std::process::id()
        ));
        let target_path = dir.join("dev_checkpoint.json");
        let write_result = (|| -> Result<(), std::io::Error> {
            let mut tmp = std::fs::File::create(&tmp_path)?;
            tmp.write_all(json.as_bytes())?;
            tmp.sync_all()?;
            drop(tmp);
            std::fs::rename(&tmp_path, &target_path)
        })();
        if write_result.is_err() {
            let _ = std::fs::remove_file(&tmp_path);
        }
        write_result
    }

    /// Load a checkpoint if one exists.
    ///
    /// 文件不存在仍静默返回 `None`；文件存在但读失败或 JSON 解析失败时
    /// `tracing::warn!` 带完整 path 与 error 后回 `None`（恢复路径将整轮重计划）。
    pub async fn load_checkpoint(&self) -> Option<DevCheckpoint> {
        let path = self.checkpoint_dir.as_ref()?.join("dev_checkpoint.json");
        let path_for_io = path.clone();
        // usage-scope: no-llm:checkpoint file IO offload, no LLM usage
        let read = tokio::task::spawn_blocking(move || {
            if !path_for_io.exists() {
                return Ok::<Option<String>, std::io::Error>(None);
            }
            match std::fs::read_to_string(&path_for_io) {
                Ok(content) => Ok(Some(content)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            }
        })
        .await;
        let content = match read {
            Ok(Ok(Some(content))) => content,
            Ok(Ok(None)) => return None,
            Ok(Err(e)) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %e,
                    "failed to read developer checkpoint; falling back to fresh plan"
                );
                return None;
            },
            Err(e) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %e,
                    "checkpoint read task failed; falling back to fresh plan"
                );
                return None;
            },
        };
        match serde_json::from_str(&content) {
            Ok(checkpoint) => Some(checkpoint),
            Err(e) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %e,
                    "failed to parse developer checkpoint; falling back to fresh plan"
                );
                None
            },
        }
    }

    /// Clear checkpoint (call after successful completion).
    ///
    /// `NotFound` 静默；其它删除错误同样 `tracing::warn!` 带完整 path 与 error。
    pub async fn clear_checkpoint(&self) {
        let Some(dir) = self.checkpoint_dir.clone() else {
            return;
        };
        let path = dir.join("dev_checkpoint.json");
        let path_for_log = path.clone();
        // usage-scope: no-llm:checkpoint file IO offload, no LLM usage
        let res = tokio::task::spawn_blocking(move || std::fs::remove_file(&path)).await;
        match res {
            Ok(Ok(())) => {},
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {},
            Ok(Err(e)) => {
                tracing::warn!(
                    path = %path_for_log.display(),
                    error = %e,
                    "failed to clear developer checkpoint"
                );
            },
            Err(e) => {
                tracing::warn!(
                    path = %path_for_log.display(),
                    error = %e,
                    "checkpoint clear task failed"
                );
            },
        }
    }
}

/// 检查点原子写与加载/清理的直测（与既有 `developer_tests.rs` 并存）。
#[cfg(test)]
mod checkpoint_atomic_tests {
    use super::*;
    use crate::types::StepStatus;
    use noema_tools_llm_contract::DummyLlmClient;
    use std::sync::Arc;

    fn assert_no_tmp_residue(dir: &Path) {
        fn walk(path: &Path) -> bool {
            let Ok(read) = std::fs::read_dir(path) else {
                return false;
            };
            read.flatten().any(|entry| {
                let p = entry.path();
                let is_tmp = entry.file_name().to_string_lossy().contains(".tmp-");
                is_tmp || (p.is_dir() && walk(&p))
            })
        }
        assert!(!walk(dir), "不应有 .tmp- 残留于 {}", dir.display());
    }

    fn assert_checkpoint_eq(actual: &DevCheckpoint, expected: &DevCheckpoint) {
        assert_eq!(actual.goal, expected.goal);
        assert_eq!(actual.project_context, expected.project_context);
        assert_eq!(actual.completed_step_ids, expected.completed_step_ids);
        assert_eq!(actual.artifacts, expected.artifacts);
        assert_eq!(actual.step_results.len(), expected.step_results.len());
        for (a, e) in actual.step_results.iter().zip(expected.step_results.iter()) {
            assert_eq!(a.step_id, e.step_id);
            assert_eq!(a.status, e.status);
            assert_eq!(a.output, e.output);
            assert_eq!(a.verification_output, e.verification_output);
        }
    }

    #[tokio::test]
    async fn checkpoint_atomic_roundtrip_overwrite_no_tmp_residue() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        // checkpoint_dir 指向尚不存在的 nested 子目录，验证保留 create_dir_all 行为。
        let checkpoint_dir = dir.path().join("nested");
        let dev = Developer::new(Arc::new(DummyLlmClient)).with_checkpoint(&checkpoint_dir);
        let results = vec![StepResult {
            step_id: 1,
            status: StepStatus::Success,
            output: "ok".to_string(),
            verification_output: Some("verified".to_string()),
        }];
        dev.save_checkpoint("goal-1", "ctx-1", &[1], &results, &["a.txt".to_string()]).await;
        let loaded = dev.load_checkpoint().await.expect("往返应能 load 回检查点");
        assert_checkpoint_eq(
            &loaded,
            &DevCheckpoint {
                goal: "goal-1".to_string(),
                project_context: "ctx-1".to_string(),
                completed_step_ids: vec![1],
                step_results: results.clone(),
                artifacts: vec!["a.txt".to_string()],
            },
        );
        assert_no_tmp_residue(&checkpoint_dir);

        // 覆盖：第二次 save 应整文件替换，load 回读到新内容且无残留。
        dev.save_checkpoint("goal-2", "ctx-2", &[1, 2], &results, &["b.txt".to_string()]).await;
        let loaded2 = dev.load_checkpoint().await.expect("覆盖后应能 load 回检查点");
        assert_eq!(loaded2.goal, "goal-2");
        assert_eq!(loaded2.project_context, "ctx-2");
        assert_eq!(loaded2.completed_step_ids, vec![1, 2]);
        assert_eq!(loaded2.artifacts, vec!["b.txt".to_string()]);
        assert_no_tmp_residue(&checkpoint_dir);
        let files: Vec<_> =
            std::fs::read_dir(&checkpoint_dir).expect("检查点目录应可读").flatten().collect();
        assert_eq!(files.len(), 1, "目录下只应有 dev_checkpoint.json 一个文件");
        assert_eq!(
            files[0].file_name().to_string_lossy(),
            "dev_checkpoint.json"
        );
    }

    #[tokio::test]
    async fn checkpoint_atomic_parent_is_file_no_panic_no_residue() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "not-a-dir").expect("写阻挡普通文件");
        // 父路径（checkpoint_dir 本身）是普通文件：底层原子写应返回 Err
        // （上层转 warn 可见），而非 panic。
        assert!(
            Developer::write_checkpoint_atomic(&blocker, "{}").is_err(),
            "父路径为普通文件时原子写应失败"
        );
        let dev = Developer::new(Arc::new(DummyLlmClient)).with_checkpoint(&blocker);
        // 不 panic：save_checkpoint 内部 warn 后返回。
        dev.save_checkpoint("goal", "ctx", &[1], &[], &[]).await;
        assert!(dev.load_checkpoint().await.is_none());
        assert_eq!(
            std::fs::read_to_string(&blocker).expect("阻挡文件应原样保留"),
            "not-a-dir"
        );
        assert_no_tmp_residue(dir.path());
    }

    #[tokio::test]
    async fn checkpoint_load_missing_file_returns_none() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        let dev = Developer::new(Arc::new(DummyLlmClient)).with_checkpoint(dir.path());
        assert!(dev.load_checkpoint().await.is_none(), "缺失文件应回 None");
        // 清理缺失文件为 NotFound 静默分支：不 panic、不新建文件。
        dev.clear_checkpoint().await;
        assert!(!dir.path().join("dev_checkpoint.json").exists());
    }

    #[tokio::test]
    async fn checkpoint_load_corrupt_json_returns_none_and_preserves_file() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        let path = dir.path().join("dev_checkpoint.json");
        std::fs::write(&path, "{ this is not json").expect("写损坏检查点");
        let dev = Developer::new(Arc::new(DummyLlmClient)).with_checkpoint(dir.path());
        assert!(dev.load_checkpoint().await.is_none(), "损坏 JSON 应回 None");
        assert_eq!(
            std::fs::read_to_string(&path).expect("损坏文件应仍可读"),
            "{ this is not json",
            "load 不应覆盖/删除损坏文件"
        );
    }

    #[tokio::test]
    async fn checkpoint_load_directory_path_returns_none_no_panic() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        // dev_checkpoint.json 本身是目录：存在但 read_to_string 读失败（IsADirectory）。
        std::fs::create_dir(dir.path().join("dev_checkpoint.json")).expect("建目录占位");
        let dev = Developer::new(Arc::new(DummyLlmClient)).with_checkpoint(dir.path());
        assert!(
            dev.load_checkpoint().await.is_none(),
            "目录路径读失败应回 None 且不 panic"
        );
    }

    #[tokio::test]
    async fn checkpoint_clear_removes_existing_file() {
        let dir = tempfile::tempdir().expect("创建唯一临时目录");
        let path = dir.path().join("dev_checkpoint.json");
        std::fs::write(&path, "{}").expect("写检查点占位");
        let dev = Developer::new(Arc::new(DummyLlmClient)).with_checkpoint(dir.path());
        dev.clear_checkpoint().await;
        assert!(!path.exists(), "clear 应删除已有检查点文件");
    }
    // 注：clear_checkpoint 的非 NotFound 删除错误分支（warn）难以直测：
    // 需以目录占位 dev_checkpoint.json 使 remove_file 在 Unix 上实际会失败
    // （EISDIR/EPERM），但该行为跨平台不一致且会把空目录删除语义混入断言；
    // 不用权限位假绿（root/代理环境下权限位常失效）。该分支仅经代码审查覆盖，
    // 链路缺口登记于本次回报。
}
