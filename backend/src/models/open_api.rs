use crate::database::Pool;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct OpenApiKey {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub token_prefix: String,
    // Used for lookup at the SQL layer; never returned by the HTTP views.
    #[allow(dead_code)]
    pub token_hash: String,
    pub enabled: bool,
    pub last_used_at: Option<String>,
    pub generated_at: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Clone, Debug)]
pub struct OpenApiScope {
    pub kind: String,
    pub app_id: Option<String>,
    pub method: String,
}

pub struct OpenApiKeyModel {
    pool: Pool,
}

impl OpenApiKeyModel {
    pub fn new(pool: &Pool) -> Self {
        OpenApiKeyModel { pool: pool.clone() }
    }

    pub fn create(
        &self,
        user_id: &str,
        name: &str,
        token_hash: &str,
        token_prefix: &str,
        scopes: &[OpenApiScope],
    ) -> Result<String, String> {
        let mut conn = self.pool.get().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO open_api_keys (id, user_id, name, token_prefix, token_hash, enabled, generated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, CURRENT_TIMESTAMP)",
            params![id, user_id, name, token_prefix, token_hash],
        )
        .map_err(|e| e.to_string())?;
        for scope in scopes {
            tx.execute(
                "INSERT INTO open_api_scopes (id, key_id, kind, app_id, method) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    id,
                    scope.kind,
                    scope.app_id,
                    scope.method
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn list(&self, user_id: &str) -> Result<Vec<(OpenApiKey, Vec<OpenApiScope>)>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, name, token_prefix, token_hash, enabled, last_used_at, generated_at, created_at
                 FROM open_api_keys WHERE user_id = ?1 ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], Self::map_key)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let key = row.map_err(|e| e.to_string())?;
            let scopes = self.list_scopes(&key.id)?;
            out.push((key, scopes));
        }
        Ok(out)
    }

    pub fn get(&self, id: &str, user_id: &str) -> Result<Option<OpenApiKey>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, name, token_prefix, token_hash, enabled, last_used_at, generated_at, created_at
                 FROM open_api_keys WHERE id = ?1 AND user_id = ?2",
            )
            .map_err(|e| e.to_string())?;
        stmt.query_row(params![id, user_id], Self::map_key)
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn get_by_token_hash(&self, token_hash: &str) -> Result<Option<OpenApiKey>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, name, token_prefix, token_hash, enabled, last_used_at, generated_at, created_at
                 FROM open_api_keys WHERE token_hash = ?1",
            )
            .map_err(|e| e.to_string())?;
        stmt.query_row(params![token_hash], Self::map_key)
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn list_scopes(&self, key_id: &str) -> Result<Vec<OpenApiScope>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT kind, app_id, method FROM open_api_scopes WHERE key_id = ?1 ORDER BY kind, app_id, method")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![key_id], |row| {
                Ok(OpenApiScope {
                    kind: row.get(0)?,
                    app_id: row.get(1)?,
                    method: row.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn scope_allowed(&self, key_id: &str, kind: &str, app_id: Option<&str>, method: &str) -> Result<bool, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM open_api_scopes
                 WHERE key_id = ?1 AND kind = ?2
                   AND COALESCE(app_id, '') = COALESCE(?3, '') AND method = ?4",
                params![key_id, kind, app_id, method],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count > 0)
    }

    pub fn replace_scopes(&self, key_id: &str, user_id: &str, scopes: &[OpenApiScope]) -> Result<(), String> {
        let mut conn = self.pool.get().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let owned: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM open_api_keys WHERE id = ?1 AND user_id = ?2",
                params![key_id, user_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if owned == 0 {
            return Err("OPEN_API_KEY_NOT_FOUND".to_string());
        }
        tx.execute("DELETE FROM open_api_scopes WHERE key_id = ?1", params![key_id])
            .map_err(|e| e.to_string())?;
        for scope in scopes {
            tx.execute(
                "INSERT INTO open_api_scopes (id, key_id, kind, app_id, method) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    key_id,
                    scope.kind,
                    scope.app_id,
                    scope.method
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_name(&self, key_id: &str, user_id: &str, name: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "UPDATE open_api_keys SET name = ?1 WHERE id = ?2 AND user_id = ?3",
                params![name, key_id, user_id],
            )
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Err("OPEN_API_KEY_NOT_FOUND".to_string());
        }
        Ok(())
    }

    pub fn set_enabled(&self, key_id: &str, user_id: &str, enabled: bool) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "UPDATE open_api_keys SET enabled = ?1 WHERE id = ?2 AND user_id = ?3",
                params![if enabled { 1 } else { 0 }, key_id, user_id],
            )
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Err("OPEN_API_KEY_NOT_FOUND".to_string());
        }
        Ok(())
    }

    pub fn rotate(&self, key_id: &str, user_id: &str, token_hash: &str, token_prefix: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "UPDATE open_api_keys
                 SET token_hash = ?1, token_prefix = ?2, generated_at = CURRENT_TIMESTAMP
                 WHERE id = ?3 AND user_id = ?4",
                params![token_hash, token_prefix, key_id, user_id],
            )
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Err("OPEN_API_KEY_NOT_FOUND".to_string());
        }
        Ok(())
    }

    pub fn touch(&self, key_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE open_api_keys SET last_used_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![key_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete(&self, key_id: &str, user_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "DELETE FROM open_api_keys WHERE id = ?1 AND user_id = ?2",
                params![key_id, user_id],
            )
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Err("OPEN_API_KEY_NOT_FOUND".to_string());
        }
        Ok(())
    }

    /// 应用清单变化后，删除已经不存在的应用接口授权，避免旧 key 在接口重新出现时自动复活。
    pub fn prune_invalid_scopes(&self, valid: &std::collections::HashSet<String>) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, kind, COALESCE(app_id, ''), method FROM open_api_scopes")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut stale = Vec::new();
        for row in rows {
            let (id, kind, app_id, method) = row.map_err(|e| e.to_string())?;
            let key = format!("{}:{}:{}", kind, app_id, method);
            if !valid.contains(&key) {
                stale.push(id);
            }
        }
        for id in &stale {
            conn.execute("DELETE FROM open_api_scopes WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
        Ok(stale.len())
    }

    fn map_key(row: &rusqlite::Row<'_>) -> rusqlite::Result<OpenApiKey> {
        Ok(OpenApiKey {
            id: row.get(0)?,
            user_id: row.get(1)?,
            name: row.get(2)?,
            token_prefix: row.get(3)?,
            token_hash: row.get(4)?,
            enabled: row.get::<_, i64>(5)? != 0,
            last_used_at: row.get(6)?,
            generated_at: row.get(7)?,
            created_at: row.get(8)?,
        })
    }
}
