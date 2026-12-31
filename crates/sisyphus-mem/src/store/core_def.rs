// 类型与构造：MfsStore 定义、公开枚举、state 键辅助与内部构造。
use anyhow::Result;
use lru::LruCache;
use parking_lot::Mutex;
use sqlx::{SqlitePool, sqlite::SqlitePoolOptions};
use std::num::NonZeroUsize;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::error::{MemError, MemResult};
use crate::types::WriteOp;

pub struct MfsStore {
    pub(crate) l1: Arc<Mutex<LruCache<String, serde_json::Value>>>,
    pub(crate) l2: SqlitePool,
    pub(crate) write_tx: mpsc::UnboundedSender<WriteOp>,
}

/// 将 `project_id` 编码为 state key 的命名空间段。
///
/// state key 布局为 `{namespace}:{key}`：冒号是命名空间分隔符，`LIKE` 查询里
/// `%` / `_` 是通配符。若 `project_id` 原样拼入，项目 `a` 的 key `b:c` 与项目
/// `a:b` 的 key `c` 会落到同一个存储键（跨工作区串数据），含 `%` / `_` 的 id
/// 也会让前缀查询越界。这里把 `%` 与 `:` 以 percent-encoding 形态转义；
/// 不含这两个字符的旧 id 编码结果保持不变，既有落库数据无需迁移。
pub(crate) fn encode_project_namespace(project_id: &str) -> String {
    let mut out = String::with_capacity(project_id.len());
    for ch in project_id.chars() {
        match ch {
            '%' => out.push_str("%25"),
            ':' => out.push_str("%3A"),
            _ => out.push(ch),
        }
    }
    out
}

/// 构造完整的 state key：`{encoded_project_id}:{key}`。
pub(crate) fn state_key(project_id: &str, key: &str) -> String {
    format!("{}:{}", encode_project_namespace(project_id), key)
}

/// 转义 SQL `LIKE` 元字符（`\` / `%` / `_`），配合 `ESCAPE '\'` 使用，
/// 让调用方传入的 project_id 前缀按字面量匹配而不是通配符。
fn escape_like_literal(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// state 键列表的 LIKE 模式与项目前缀剥离，两处存储实现共用。
fn state_key_like_pattern(project_id: Option<&str>, prefix: &str) -> String {
    match project_id {
        Some(pid) => format!(
            "{}:{}%",
            escape_like_literal(&encode_project_namespace(pid)),
            escape_like_literal(prefix)
        ),
        None => format!("%{}%", escape_like_literal(prefix)),
    }
}

fn strip_state_key_project(key: String, project_id: Option<&str>) -> String {
    match project_id {
        Some(pid) => {
            let namespace = format!("{}:", encode_project_namespace(pid));
            key.strip_prefix(&namespace).unwrap_or(&key).to_string()
        },
        None => key,
    }
}

/// 按连接池执行器执行的 state 键列表查询（具体池与多数据库池共用）。
pub(crate) async fn list_state_keys_with_prefix<'e, E, DB>(
    executor: E,
    project_id: Option<&str>,
    prefix: &str,
) -> Result<Vec<String>>
where
    DB: sqlx::Database,
    DB::Arguments<'e>: sqlx::IntoArguments<'e, DB>,
    E: sqlx::Executor<'e, Database = DB>,
    String: sqlx::Type<DB> + sqlx::Encode<'e, DB> + sqlx::Decode<'e, DB>,
    usize: sqlx::ColumnIndex<DB::Row>,
    (String,): for<'r> sqlx::FromRow<'r, DB::Row>,
{
    let rows: Vec<(String,)> =
        sqlx::query_as::<DB, _>(r"SELECT key FROM state WHERE key LIKE ? ESCAPE '\' ORDER BY key")
            .bind(state_key_like_pattern(project_id, prefix))
            .fetch_all(executor)
            .await?;
    Ok(rows.into_iter().map(|(k,)| strip_state_key_project(k, project_id)).collect())
}

/// CRDT (TODO 8.3.2) `apply_remote_experience` 的返回结果。
///
/// 与 `sisyphus_types::experience::MergeDecision` 1:1 对应，但用
/// 业务语义命名（Applied / Kept / Equal），便于调用方分支处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyResult {
    /// remote 胜出，已写入本地
    Applied,
    /// 本地版本严格新，保留本地
    Kept,
    /// 完全等价，无需操作
    Equal,
}

/// 内部 `new` 返回 [`MemError`]，对外 API 仍保留 `anyhow::Result` 以兼容 30+ 调用点。
pub(crate) async fn new_internal(
    db_url: &str,
    config: &sisyphus_config::CacheConfig,
) -> MemResult<MfsStore> {
    let capacity = NonZeroUsize::new(config.l1_capacity)
        .ok_or_else(|| MemError::InvalidL1Capacity(format!("got {}", config.l1_capacity)))?;

    let pool = if db_url == "sqlite::memory:" || db_url == "sqlite::memory" {
        SqlitePoolOptions::new().max_connections(5).connect(db_url).await.map_err(|e| {
            MemError::Sqlx {
                context: "connect in-memory pool",
                source: e,
            }
        })?
    } else {
        let path = db_url.strip_prefix("sqlite:").unwrap_or(db_url);
        if path != ":memory:"
            && let Some(parent) = std::path::Path::new(path).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| MemError::CreateDbParent {
                path: parent.display().to_string(),
                source: e,
            })?;
        }

        let opts = crate::sqlite_config::sqlite_options(db_url).map_err(|e| {
            MemError::InvalidSqliteUrl {
                url: db_url.to_string(),
                source: e,
            }
        })?;

        SqlitePoolOptions::new().max_connections(5).connect_with(opts).await.map_err(|e| {
            MemError::Sqlx {
                context: "connect file-backed pool",
                source: e,
            }
        })?
    };

    MfsStore::with_pool_internal(pool, capacity, config.batch_size, config.flush_interval_ms).await
}
