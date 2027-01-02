//! `StateStore` trait 实现。

use anyhow::Result;
use async_trait::async_trait;
use noema_sop_model::StateStore;
use serde_json::Value;

use super::SqlStore;

impl StateStore for SqlStore {
    async fn get_state_json(
        &self,
        project_id: &str,
        key: &str,
    ) -> Result<Option<Value>, TypesError> {
        // Check L1 cache first
        let cache_key = format!("{project_id}:{key}");
        {
            let mut cache = self.l1.lock();
            if let Some(entry) = cache.get(&cache_key) {
                return Ok(Some(entry.value.clone()));
            }
        }

        // Check L2 (database)
        let row = sqlx::query("SELECT value FROM state WHERE project_id = ? AND key = ?")
            .bind(project_id)
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

        if let Some(row) = row {
            let value_str: String = row.get("value");
            let value: Value = serde_json::from_str(&value_str)
                .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

            // Update L1 cache
            self.l1.lock().put(
                cache_key,
                CacheEntry {
                    value: value.clone(),
                },
            );

            Ok(Some(value))
        } else {
            Ok(None)
        }
    }

    async fn set_state_json(
        &self,
        project_id: &str,
        key: &str,
        value: Value,
    ) -> Result<(), TypesError> {
        // Update L1 cache
        let cache_key = format!("{project_id}:{key}");
        self.l1.lock().put(
            cache_key,
            CacheEntry {
                value: value.clone(),
            },
        );

        // Send to write buffer
        let full_key = format!("{project_id}:{key}");
        self.write_tx
            .send(WriteOp::Set {
                key: full_key,
                value,
            })
            .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

        Ok(())
    }

    async fn get(&self, project_id: &str, key: &str) -> Result<Option<Vec<u8>>, TypesError> {
        let cache_key = format!("{project_id}:{key}");
        {
            let mut cache = self.l1.lock();
            if let Some(entry) = cache.get(&cache_key) {
                let bytes = serde_json::to_vec(&entry.value)
                    .map_err(|e| TypesError::StateStoreError(e.to_string()))?;
                return Ok(Some(bytes));
            }
        }

        let row = sqlx::query("SELECT value FROM state WHERE project_id = ? AND key = ?")
            .bind(project_id)
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

        if let Some(row) = row {
            let value_str: String = row.get("value");
            let value: Value = serde_json::from_str(&value_str)
                .map_err(|e| TypesError::StateStoreError(e.to_string()))?;
            let bytes = serde_json::to_vec(&value)
                .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

            self.l1.lock().put(cache_key, CacheEntry { value });

            Ok(Some(bytes))
        } else {
            Ok(None)
        }
    }

    async fn set(&self, project_id: &str, key: &str, value: &[u8]) -> Result<(), TypesError> {
        let json_value: Value = serde_json::from_slice(value)
            .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

        let cache_key = format!("{project_id}:{key}");
        self.l1.lock().put(
            cache_key.clone(),
            CacheEntry {
                value: json_value.clone(),
            },
        );

        let full_key = format!("{project_id}:{key}");
        self.write_tx
            .send(WriteOp::Set {
                key: full_key,
                value: json_value,
            })
            .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

        Ok(())
    }

    async fn get_traces_for_sop(
        &self,
        project_id: &str,
        sop_id: &str,
    ) -> Result<Vec<(String, String, String, i64, i64)>, TypesError> {
        let rows = sqlx::query_as::<_, (String, String, String, i64, i64)>(
            "SELECT node_id, status, output, fuel_consumed, duration_ms 
             FROM execution_traces 
             WHERE project_id = ? AND sop_id = ? 
             ORDER BY timestamp",
        )
        .bind(project_id)
        .bind(sop_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| TypesError::StateStoreError(e.to_string()))?;

        Ok(rows)
    }
}

// Migration from MfsStore
