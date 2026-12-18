use crate::database::Pool;
use rusqlite::params;
use std::collections::HashMap;
use uuid::Uuid;

pub struct AiConnection {
    pub id: String,
    pub user_id: String,
    pub client_name: String,
    #[allow(dead_code)]
    pub token_hash: Option<String>,
    pub status: String,
    pub expires_at: Option<String>,
    pub last_seen_at: Option<String>,
    pub created_at: Option<String>,
    #[allow(dead_code)]
    pub expired_at: Option<String>,
}

pub struct AiConnectionModel {
    pool: Pool,
}

impl AiConnectionModel {
    pub fn new(pool: &Pool) -> Self {
        AiConnectionModel { pool: pool.clone() }
    }

    pub fn insert_pending(&self, user_id: &str, client_name: &str, expires_at: Option<&str>) -> Result<String, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO ai_connections (id, user_id, client_name, expires_at, status) VALUES (?1, ?2, ?3, ?4, 'pending')",
            params![id, user_id, client_name, expires_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn activate(&self, id: &str, token_hash: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE ai_connections SET token_hash = ?1, status = 'active', last_seen_at = CURRENT_TIMESTAMP WHERE id = ?2",
            params![token_hash, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_by_id(&self, id: &str) -> Result<Option<AiConnection>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, client_name, token_hash, status, expires_at, last_seen_at, created_at, expired_at FROM ai_connections WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?;
        let result = stmt.query_row(params![id], Self::map_row);
        match result {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn get_by_token_hash(&self, token_hash: &str) -> Result<Option<AiConnection>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, client_name, token_hash, status, expires_at, last_seen_at, created_at, expired_at FROM ai_connections WHERE token_hash = ?1",
            )
            .map_err(|e| e.to_string())?;
        let result = stmt.query_row(params![token_hash], Self::map_row);
        match result {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn list_by_user(&self, user_id: &str) -> Result<Vec<AiConnection>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, user_id, client_name, token_hash, status, expires_at, last_seen_at, created_at, expired_at FROM ai_connections WHERE user_id = ?1 ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![user_id], Self::map_row).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn update_expires_at(&self, id: &str, user_id: &str, expires_at: Option<&str>) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "UPDATE ai_connections SET expires_at = ?1, status = CASE WHEN ?1 IS NOT NULL AND ?1 < datetime('now') THEN 'expired' ELSE 'active' END WHERE id = ?2 AND user_id = ?3",
                params![expires_at, id, user_id],
            )
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Err("CONNECTION_NOT_FOUND".to_string());
        }
        Ok(())
    }

    pub fn touch(&self, id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE ai_connections SET last_seen_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// 删除连接即删行：`ai_activities` 由外键 `ON DELETE CASCADE` 一并清理。
    pub fn delete(&self, id: &str, user_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM ai_connections WHERE id = ?1 AND user_id = ?2", params![id, user_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_stale_pending(&self) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let n = conn
            .execute(
                "DELETE FROM ai_connections WHERE status = 'pending' AND created_at < datetime('now','-10 minutes')",
                [],
            )
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    pub fn mark_expired(&self) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let n = conn
            .execute(
                "UPDATE ai_connections SET status = 'expired', expired_at = CURRENT_TIMESTAMP WHERE status = 'active' AND expires_at IS NOT NULL AND expires_at < datetime('now')",
                [],
            )
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AiConnection> {
        Ok(AiConnection {
            id: row.get(0)?,
            user_id: row.get(1)?,
            client_name: row.get(2)?,
            token_hash: row.get(3)?,
            status: row.get(4)?,
            expires_at: row.get(5)?,
            last_seen_at: row.get(6)?,
            created_at: row.get(7)?,
            expired_at: row.get(8)?,
        })
    }
}

#[derive(Clone)]
pub struct AiUserDir {
    pub path: String,
    pub permission: String,
}

pub struct AiUserDirModel {
    pool: Pool,
}

impl AiUserDirModel {
    pub fn new(pool: &Pool) -> Self {
        AiUserDirModel { pool: pool.clone() }
    }

    pub fn list(&self, user_id: &str) -> Result<Vec<AiUserDir>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT path, permission FROM ai_user_dirs WHERE user_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |row| {
                Ok(AiUserDir {
                    path: row.get(0)?,
                    permission: row.get(1)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn replace_all(&self, user_id: &str, dirs: &[AiUserDir]) -> Result<(), String> {
        let mut conn = self.pool.get().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM ai_user_dirs WHERE user_id = ?1", params![user_id])
            .map_err(|e| e.to_string())?;
        for dir in dirs {
            tx.execute(
                "INSERT INTO ai_user_dirs (id, user_id, path, permission) VALUES (?1, ?2, ?3, ?4)",
                params![Uuid::new_v4().to_string(), user_id, dir.path, dir.permission],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub struct AiUserConfigModel {
    pool: Pool,
}

impl AiUserConfigModel {
    pub fn new(pool: &Pool) -> Self {
        AiUserConfigModel { pool: pool.clone() }
    }

    pub fn get_memory_dir(&self, user_id: &str) -> Result<Option<String>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let result: Result<Option<String>, _> = conn.query_row(
            "SELECT memory_dir FROM ai_user_config WHERE user_id = ?1",
            params![user_id],
            |row| row.get(0),
        );
        match result {
            Ok(v) => Ok(v.filter(|s| !s.trim().is_empty())),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set_memory_dir(&self, user_id: &str, memory_dir: Option<&str>) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO ai_user_config (user_id, memory_dir, updated_at) VALUES (?1, ?2, CURRENT_TIMESTAMP)
             ON CONFLICT(user_id) DO UPDATE SET memory_dir = excluded.memory_dir, updated_at = CURRENT_TIMESTAMP",
            params![user_id, memory_dir],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub struct Notification {
    pub id: String,
    pub source_kind: String,
    pub source_name: String,
    pub level: String,
    pub title: String,
    pub body: String,
    pub link: Option<String>,
    pub read_at: Option<String>,
    pub created_at: Option<String>,
}

pub struct NotificationModel {
    pool: Pool,
}

impl NotificationModel {
    pub fn new(pool: &Pool) -> Self {
        NotificationModel { pool: pool.clone() }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert(
        &self,
        user_id: &str,
        source_kind: &str,
        source_id: Option<&str>,
        source_name: &str,
        level: &str,
        title: &str,
        body: &str,
        link: Option<&str>,
    ) -> Result<String, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO notifications (id, user_id, source_kind, source_id, source_name, level, title, body, link)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id, user_id, source_kind, source_id, source_name, level, title, body, link],
        )
        .map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn list(&self, user_id: &str, unread_only: bool, limit: i64, offset: i64) -> Result<Vec<Notification>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, source_kind, source_name, level, title, body, link, read_at, created_at
                 FROM notifications
                 WHERE user_id = ?1 AND (?2 = 0 OR read_at IS NULL)
                 ORDER BY created_at DESC, id DESC LIMIT ?3 OFFSET ?4",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id, if unread_only { 1 } else { 0 }, limit, offset], |row| {
                Ok(Notification {
                    id: row.get(0)?,
                    source_kind: row.get(1)?,
                    source_name: row.get(2)?,
                    level: row.get(3)?,
                    title: row.get(4)?,
                    body: row.get(5)?,
                    link: row.get(6)?,
                    read_at: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn count(&self, user_id: &str, unread_only: bool) -> Result<i64, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT COUNT(*) FROM notifications WHERE user_id = ?1 AND (?2 = 0 OR read_at IS NULL)",
            params![user_id, if unread_only { 1 } else { 0 }],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())
    }

    pub fn mark_read(&self, id: &str, user_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE notifications SET read_at = CURRENT_TIMESTAMP WHERE id = ?1 AND user_id = ?2 AND read_at IS NULL",
            params![id, user_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_all_read(&self, user_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE notifications SET read_at = CURRENT_TIMESTAMP WHERE user_id = ?1 AND read_at IS NULL",
            params![user_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete(&self, id: &str, user_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM notifications WHERE id = ?1 AND user_id = ?2", params![id, user_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn cleanup_batch(&self, days: i64, limit: i64) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let n = conn
            .execute(
                "DELETE FROM notifications WHERE id IN (
                    SELECT id FROM notifications WHERE created_at < datetime('now', '-' || ?1 || ' days') LIMIT ?2
                )",
                params![days, limit],
            )
            .map_err(|e| e.to_string())?;
        Ok(n)
    }
}

pub struct AiActivity {
    pub id: String,
    pub client_name: Option<String>,
    pub app_id: Option<String>,
    pub action: String,
    pub path: Option<String>,
    pub result: String,
    pub reason: Option<String>,
    pub created_at: Option<String>,
}

pub struct AiActivityModel {
    pool: Pool,
}

impl AiActivityModel {
    pub fn new(pool: &Pool) -> Self {
        AiActivityModel { pool: pool.clone() }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert(
        &self,
        user_id: &str,
        connection_id: Option<&str>,
        app_id: Option<&str>,
        action: &str,
        path: Option<&str>,
        result: &str,
        reason: Option<&str>,
    ) {
        let conn = match self.pool.get() {
            Ok(c) => c,
            Err(e) => {
                crate::error_logger::log_error("AI_ACTIVITY", &format!("pool error: {}", e));
                return;
            }
        };
        let _ = conn.execute(
            "INSERT INTO ai_activities (id, user_id, connection_id, app_id, action, path, result, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![Uuid::new_v4().to_string(), user_id, connection_id, app_id, action, path, result, reason],
        );
    }

    pub fn list(
        &self,
        user_id: &str,
        client_name: Option<&str>,
        action: Option<&str>,
        path_like: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AiActivity>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let client = client_name.unwrap_or("");
        let act = action.unwrap_or("");
        let path_pattern = format!("%{}%", path_like.unwrap_or(""));
        let mut stmt = conn
            .prepare(
                "SELECT a.id, c.client_name, a.app_id, a.action, a.path, a.result, a.reason, a.created_at
                 FROM ai_activities a
                 LEFT JOIN ai_connections c ON c.id = a.connection_id
                 WHERE a.user_id = ?1
                   AND (?2 = '' OR c.client_name = ?2)
                   AND (?3 = '' OR a.action = ?3)
                   AND (?4 = '%%' OR COALESCE(a.path, '') LIKE ?5)
                 ORDER BY a.created_at DESC, a.id DESC LIMIT ?6 OFFSET ?7",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(
                params![user_id, client, act, path_pattern, path_pattern, limit, offset],
                |row| {
                    Ok(AiActivity {
                        id: row.get(0)?,
                        client_name: row.get(1)?,
                        app_id: row.get(2)?,
                        action: row.get(3)?,
                        path: row.get(4)?,
                        result: row.get(5)?,
                        reason: row.get(6)?,
                        created_at: row.get(7)?,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn count(&self, user_id: &str, client_name: Option<&str>, action: Option<&str>, path_like: Option<&str>) -> Result<i64, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let client = client_name.unwrap_or("");
        let act = action.unwrap_or("");
        let path_pattern = format!("%{}%", path_like.unwrap_or(""));
        conn.query_row(
            "SELECT COUNT(*) FROM ai_activities a LEFT JOIN ai_connections c ON c.id = a.connection_id
             WHERE a.user_id = ?1
               AND (?2 = '' OR c.client_name = ?2)
               AND (?3 = '' OR a.action = ?3)
               AND (?4 = '%%' OR COALESCE(a.path, '') LIKE ?5)",
            params![user_id, client, act, path_pattern, path_pattern],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())
    }

    pub fn client_names(&self, user_id: &str) -> Result<Vec<String>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT c.client_name FROM ai_activities a
                 JOIN ai_connections c ON c.id = a.connection_id
                 WHERE a.user_id = ?1 AND c.client_name IS NOT NULL ORDER BY c.client_name",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![user_id], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn cleanup_batch(&self, days: i64, limit: i64) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let n = conn
            .execute(
                "DELETE FROM ai_activities WHERE id IN (
                    SELECT id FROM ai_activities WHERE created_at < datetime('now', '-' || ?1 || ' days') LIMIT ?2
                )",
                params![days, limit],
            )
            .map_err(|e| e.to_string())?;
        Ok(n)
    }
}

pub struct AppStateModel {
    pool: Pool,
}

impl AppStateModel {
    pub fn new(pool: &Pool) -> Self {
        AppStateModel { pool: pool.clone() }
    }

    pub fn all(&self) -> Result<Vec<(String, String)>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT app_id, status FROM app_states")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert(&self, app_id: &str, status: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let time_column = if status == "active" { "published_at" } else { "offline_at" };
        conn.execute(
            &format!(
                "INSERT INTO app_states (app_id, status, {time_column}, updated_at) VALUES (?1, ?2, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                 ON CONFLICT(app_id) DO UPDATE SET status = excluded.status, {time_column} = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP"
            ),
            params![app_id, status],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_states WHERE app_id = ?1", params![app_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_orphans(&self, alive: &[String]) -> Result<usize, String> {
        if alive.is_empty() {
            return Ok(0);
        }
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut removed = 0usize;
        let existing: Vec<String> = {
            let mut stmt = conn.prepare("SELECT app_id FROM app_states").map_err(|e| e.to_string())?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };
        for app_id in existing {
            if !alive.iter().any(|a| a == &app_id) {
                conn.execute("DELETE FROM app_states WHERE app_id = ?1", params![app_id])
                    .map_err(|e| e.to_string())?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

pub struct AppBinding {
    pub dir_key: String,
    pub path: String,
}

pub struct AppProgramBinding {
    pub program_key: String,
    pub path: String,
}

pub struct AppProgramBindingModel {
    pool: Pool,
}

impl AppProgramBindingModel {
    pub fn new(pool: &Pool) -> Self {
        AppProgramBindingModel { pool: pool.clone() }
    }

    pub fn list(&self, user_id: &str, app_id: &str) -> Result<Vec<AppProgramBinding>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT program_key, path FROM app_program_bindings WHERE user_id = ?1 AND app_id = ?2")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id, app_id], |row| {
                Ok(AppProgramBinding {
                    program_key: row.get(0)?,
                    path: row.get(1)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert(&self, user_id: &str, app_id: &str, program_key: &str, path: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_program_bindings (id, user_id, app_id, program_key, path) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(user_id, app_id, program_key) DO UPDATE SET path = excluded.path, updated_at = CURRENT_TIMESTAMP",
            params![Uuid::new_v4().to_string(), user_id, app_id, program_key, path],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete(&self, user_id: &str, app_id: &str, program_key: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM app_program_bindings WHERE user_id = ?1 AND app_id = ?2 AND program_key = ?3",
            params![user_id, app_id, program_key],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_by_app(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_program_bindings WHERE app_id = ?1", params![app_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_keys_not_in(&self, user_id: &str, app_id: &str, keys: &[String]) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT program_key FROM app_program_bindings WHERE user_id = ?1 AND app_id = ?2")
            .map_err(|e| e.to_string())?;
        let existing = stmt
            .query_map(params![user_id, app_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for key in existing {
            if !keys.iter().any(|k| k == &key) {
                conn.execute(
                    "DELETE FROM app_program_bindings WHERE user_id = ?1 AND app_id = ?2 AND program_key = ?3",
                    params![user_id, app_id, key],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}

pub struct AppBindingModel {
    pool: Pool,
}

impl AppBindingModel {
    pub fn new(pool: &Pool) -> Self {
        AppBindingModel { pool: pool.clone() }
    }

    pub fn list(&self, user_id: &str, app_id: &str) -> Result<Vec<AppBinding>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT dir_key, path FROM app_bindings WHERE user_id = ?1 AND app_id = ?2")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id, app_id], |row| {
                Ok(AppBinding {
                    dir_key: row.get(0)?,
                    path: row.get(1)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert(&self, user_id: &str, app_id: &str, dir_key: &str, path: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_bindings (id, user_id, app_id, dir_key, path) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(user_id, app_id, dir_key) DO UPDATE SET path = excluded.path, updated_at = CURRENT_TIMESTAMP",
            params![Uuid::new_v4().to_string(), user_id, app_id, dir_key, path],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_by_app(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_bindings WHERE app_id = ?1", params![app_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_keys_not_in(&self, user_id: &str, app_id: &str, keys: &[String]) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT DISTINCT dir_key FROM app_bindings WHERE user_id = ?1 AND app_id = ?2")
            .map_err(|e| e.to_string())?;
        let existing = stmt
            .query_map(params![user_id, app_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for key in existing {
            if !keys.iter().any(|k| k == &key) {
                conn.execute(
                    "DELETE FROM app_bindings WHERE user_id = ?1 AND app_id = ?2 AND dir_key = ?3",
                    params![user_id, app_id, key],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct AppDevSession {
    pub app_id: String,
    pub owner_user_id: String,
    pub target: String,
    pub revision: String,
    pub ttl_minutes: i64,
    pub running: bool,
    pub last_access_at: String,
}

pub struct AppDevSessionModel {
    pool: Pool,
}

impl AppDevSessionModel {
    pub fn new(pool: &Pool) -> Self {
        AppDevSessionModel { pool: pool.clone() }
    }

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AppDevSession> {
        Ok(AppDevSession {
            app_id: row.get(0)?,
            owner_user_id: row.get(1)?,
            target: row.get(2)?,
            revision: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            ttl_minutes: row.get(4)?,
            running: row.get::<_, i64>(5)? != 0,
            last_access_at: row.get(6)?,
        })
    }

    pub fn get(&self, app_id: &str) -> Result<Option<AppDevSession>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT app_id, owner_user_id, target, revision, ttl_minutes, running, last_access_at FROM app_dev_sessions WHERE app_id = ?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt.query_map(params![app_id], Self::row).map_err(|e| e.to_string())?;
        match rows.next() {
            Some(Ok(row)) => Ok(Some(row)),
            Some(Err(e)) => Err(e.to_string()),
            None => Ok(None),
        }
    }

    pub fn list(&self) -> Result<Vec<AppDevSession>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT app_id, owner_user_id, target, revision, ttl_minutes, running, last_access_at FROM app_dev_sessions ORDER BY updated_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], Self::row).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert(&self, app_id: &str, owner_user_id: &str, connection_id: Option<&str>, target: &str, revision: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_dev_sessions (app_id, owner_user_id, connection_id, target, revision, ttl_minutes, running, last_access_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 10, 1, CURRENT_TIMESTAMP)
             ON CONFLICT(app_id) DO UPDATE SET
               owner_user_id = excluded.owner_user_id,
               connection_id = excluded.connection_id,
               target = excluded.target,
               revision = excluded.revision,
               running = 1,
               last_access_at = CURRENT_TIMESTAMP,
               updated_at = CURRENT_TIMESTAMP",
            params![app_id, owner_user_id, connection_id, target, revision],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn touch(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE app_dev_sessions SET running = 1, last_access_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE app_id = ?1",
            params![app_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_running(&self, app_id: &str, running: bool) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE app_dev_sessions SET running = ?2, updated_at = CURRENT_TIMESTAMP WHERE app_id = ?1",
            params![app_id, if running { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_ttl(&self, app_id: &str, minutes: i64) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE app_dev_sessions SET ttl_minutes = ?2, last_access_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE app_id = ?1",
            params![app_id, minutes],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn expired(&self) -> Result<Vec<AppDevSession>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT app_id, owner_user_id, target, revision, ttl_minutes, running, last_access_at
                 FROM app_dev_sessions
                 WHERE running = 1 AND datetime(last_access_at, '+' || ttl_minutes || ' minutes') <= datetime('now')",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], Self::row).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn is_available(&self, app_id: &str) -> Result<bool, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_dev_sessions
                 WHERE app_id = ?1 AND running = 1
                   AND datetime(last_access_at, '+' || ttl_minutes || ' minutes') > datetime('now')",
                params![app_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count > 0)
    }

    pub fn delete(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_dev_sessions WHERE app_id = ?1", params![app_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub struct AppDevDataModel {
    pool: Pool,
}

impl AppDevDataModel {
    pub fn new(pool: &Pool) -> Self {
        AppDevDataModel { pool: pool.clone() }
    }

    pub fn touch(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_dev_data (app_id, last_used_at) VALUES (?1, CURRENT_TIMESTAMP)
             ON CONFLICT(app_id) DO UPDATE SET last_used_at = CURRENT_TIMESTAMP",
            params![app_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn touch_if_missing(&self, app_id: &str, last_used_at: Option<&str>) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO app_dev_data (app_id, last_used_at) VALUES (?1, COALESCE(?2, CURRENT_TIMESTAMP))",
            params![app_id, last_used_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn stale(&self, days: i64) -> Result<Vec<String>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let modifier = format!("-{} days", days);
        let mut stmt = conn
            .prepare("SELECT app_id FROM app_dev_data WHERE datetime(last_used_at) <= datetime('now', ?1)")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![modifier], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn delete(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_dev_data WHERE app_id = ?1", params![app_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub struct AppUserPref {
    pub app_id: String,
    pub enabled: bool,
    pub sort_order: i64,
}

pub struct AppUserPrefModel {
    pool: Pool,
}

impl AppUserPrefModel {
    pub fn new(pool: &Pool) -> Self {
        AppUserPrefModel { pool: pool.clone() }
    }

    pub fn list(&self, user_id: &str) -> Result<Vec<AppUserPref>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT app_id, enabled, sort_order FROM app_user_prefs WHERE user_id = ?1 ORDER BY sort_order")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |row| {
                Ok(AppUserPref {
                    app_id: row.get(0)?,
                    enabled: row.get::<_, i64>(1)? != 0,
                    sort_order: row.get(2)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn set_enabled(&self, user_id: &str, app_id: &str, enabled: bool) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let next_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), -10) + 10 FROM app_user_prefs WHERE user_id = ?1",
                params![user_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_user_prefs (id, user_id, app_id, enabled, sort_order, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, CURRENT_TIMESTAMP)
             ON CONFLICT(user_id, app_id) DO UPDATE SET enabled = excluded.enabled, updated_at = CURRENT_TIMESTAMP",
            params![Uuid::new_v4().to_string(), user_id, app_id, if enabled { 1 } else { 0 }, next_order],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_order(&self, user_id: &str, app_id: &str, sort_order: i64) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let next_order = sort_order;
        conn.execute(
            "INSERT INTO app_user_prefs (id, user_id, app_id, enabled, sort_order, updated_at) VALUES (?1, ?2, ?3, 0, ?4, CURRENT_TIMESTAMP)
             ON CONFLICT(user_id, app_id) DO UPDATE SET sort_order = excluded.sort_order, updated_at = CURRENT_TIMESTAMP",
            params![Uuid::new_v4().to_string(), user_id, app_id, next_order],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_by_app(&self, app_id: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM app_user_prefs WHERE app_id = ?1", params![app_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_by_app_users(&self, app_id: &str) -> Result<Vec<String>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT user_id FROM app_user_prefs WHERE app_id = ?1 AND enabled = 1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![app_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }
}

pub struct AppLauncherModel {
    pool: Pool,
}

impl AppLauncherModel {
    pub fn new(pool: &Pool) -> Self {
        AppLauncherModel { pool: pool.clone() }
    }

    fn platform_column(platform: &str) -> Result<&'static str, String> {
        match platform {
            "pc" => Ok("pc_layout"),
            "mobile" => Ok("mobile_layout"),
            _ => Err("INVALID_PLATFORM".to_string()),
        }
    }

    pub fn get(&self, user_id: &str, platform: &str) -> Result<Option<String>, String> {
        let column = Self::platform_column(platform)?;
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let sql = format!("SELECT {} FROM app_launcher_layouts WHERE user_id = ?1", column);
        let result = conn.query_row(&sql, params![user_id], |row| row.get::<_, String>(0));
        match result {
            Ok(layout) => Ok(Some(layout)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save(&self, user_id: &str, platform: &str, layout: &str) -> Result<(), String> {
        let column = Self::platform_column(platform)?;
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let sql = format!(
            "INSERT INTO app_launcher_layouts (user_id, {column}, open_mode, updated_at) VALUES (?1, ?2, 'single', CURRENT_TIMESTAMP)
             ON CONFLICT(user_id) DO UPDATE SET {column} = excluded.{column}, updated_at = CURRENT_TIMESTAMP"
        );
        conn.execute(&sql, params![user_id, layout])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn load_background_images(conn: &rusqlite::Connection) -> Result<Vec<String>, String> {
        let mut stmt = conn
            .prepare("SELECT image FROM app_launcher_backgrounds ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn background_exists(&self, image: &str) -> Result<bool, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_launcher_backgrounds WHERE image = ?1",
                params![image],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count > 0)
    }

    pub fn get_background(&self, user_id: &str) -> Result<(String, Vec<String>), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let images = Self::load_background_images(&conn)?;
        let selected = conn.query_row(
            "SELECT background_image FROM app_launcher_layouts WHERE user_id = ?1",
            params![user_id],
            |row| row.get::<_, String>(0),
        );
        let mut selected = match selected {
            Ok(image) => image,
            Err(rusqlite::Error::QueryReturnedNoRows) => String::new(),
            Err(e) => return Err(e.to_string()),
        };
        if !selected.is_empty() && !images.iter().any(|item| item == &selected) {
            selected.clear();
            conn.execute(
                "UPDATE app_launcher_layouts SET background_image = '', updated_at = CURRENT_TIMESTAMP WHERE user_id = ?1",
                params![user_id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok((selected, images))
    }

    pub fn add_background(&self, image: &str) -> Result<Vec<String>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO app_launcher_backgrounds (image) VALUES (?1)",
            params![image],
        )
        .map_err(|e| e.to_string())?;
        Self::load_background_images(&conn)
    }

    pub fn remove_background(&self, user_id: &str, image: &str) -> Result<(String, Vec<String>), String> {
        let mut conn = self.pool.get().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM app_launcher_backgrounds WHERE image = ?1",
            params![image],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE app_launcher_layouts SET background_image = '', updated_at = CURRENT_TIMESTAMP WHERE background_image = ?1",
            params![image],
        )
        .map_err(|e| e.to_string())?;
        let images = Self::load_background_images(&tx)?;
        let selected = tx
            .query_row(
                "SELECT background_image FROM app_launcher_layouts WHERE user_id = ?1",
                params![user_id],
                |row| row.get::<_, String>(0),
            )
            .unwrap_or_default();
        tx.commit().map_err(|e| e.to_string())?;
        Ok((selected, images))
    }

    pub fn save_background(&self, user_id: &str, image: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_launcher_layouts (user_id, background_image, open_mode, updated_at) VALUES (?1, ?2, 'single', CURRENT_TIMESTAMP)
             ON CONFLICT(user_id) DO UPDATE SET background_image = excluded.background_image, updated_at = CURRENT_TIMESTAMP",
            params![user_id, image],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_desktop_settings(&self, user_id: &str) -> Result<(String, String), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let result = conn.query_row(
            "SELECT open_mode, appearance FROM app_launcher_layouts WHERE user_id = ?1",
            params![user_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        );
        match result {
            Ok((open_mode, appearance)) => Ok((open_mode, appearance)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(("single".to_string(), "windows".to_string())),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save_desktop_settings(&self, user_id: &str, open_mode: &str, appearance: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_launcher_layouts (user_id, open_mode, appearance, updated_at) VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)
             ON CONFLICT(user_id) DO UPDATE SET open_mode = excluded.open_mode, appearance = excluded.appearance, updated_at = CURRENT_TIMESTAMP",
            params![user_id, open_mode, appearance],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn load_icons(conn: &rusqlite::Connection) -> Result<Vec<String>, String> {
        let mut stmt = conn
            .prepare("SELECT icon FROM app_launcher_icons ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    fn load_icon_overrides(conn: &rusqlite::Connection, user_id: &str) -> Result<HashMap<String, String>, String> {
        let mut stmt = conn
            .prepare("SELECT app_key, icon FROM app_launcher_icon_overrides WHERE user_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![user_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut overrides = HashMap::new();
        for row in rows {
            let (key, icon) = row.map_err(|e| e.to_string())?;
            overrides.insert(key, icon);
        }
        Ok(overrides)
    }

    fn prune_stale_icon_overrides(
        conn: &rusqlite::Connection,
        user_id: &str,
        icons: &[String],
        overrides: &mut HashMap<String, String>,
    ) -> Result<(), String> {
        let stale: Vec<String> = overrides
            .iter()
            .filter(|(_, icon)| !icons.iter().any(|item| item == *icon))
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            overrides.remove(&key);
            conn.execute(
                "DELETE FROM app_launcher_icon_overrides WHERE user_id = ?1 AND app_key = ?2",
                params![user_id, key],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn icon_exists(&self, icon: &str) -> Result<bool, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_launcher_icons WHERE icon = ?1",
                params![icon],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count > 0)
    }

    pub fn get_icons(&self, user_id: &str) -> Result<(Vec<String>, HashMap<String, String>), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let icons = Self::load_icons(&conn)?;
        let mut overrides = Self::load_icon_overrides(&conn, user_id)?;
        Self::prune_stale_icon_overrides(&conn, user_id, &icons, &mut overrides)?;
        Ok((icons, overrides))
    }

    pub fn add_icon(&self, icon: &str) -> Result<Vec<String>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO app_launcher_icons (icon) VALUES (?1)",
            params![icon],
        )
        .map_err(|e| e.to_string())?;
        Self::load_icons(&conn)
    }

    pub fn remove_icon(&self, user_id: &str, icon: &str) -> Result<(Vec<String>, HashMap<String, String>), String> {
        let mut conn = self.pool.get().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM app_launcher_icons WHERE icon = ?1", params![icon])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM app_launcher_icon_overrides WHERE icon = ?1",
            params![icon],
        )
        .map_err(|e| e.to_string())?;
        let icons = Self::load_icons(&tx)?;
        let mut overrides = Self::load_icon_overrides(&tx, user_id)?;
        Self::prune_stale_icon_overrides(&tx, user_id, &icons, &mut overrides)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok((icons, overrides))
    }

    pub fn save_icon(&self, user_id: &str, app_key: &str, icon: &str) -> Result<(), String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        if icon.is_empty() {
            conn.execute(
                "DELETE FROM app_launcher_icon_overrides WHERE user_id = ?1 AND app_key = ?2",
                params![user_id, app_key],
            )
            .map_err(|e| e.to_string())?;
            return Ok(());
        }
        conn.execute(
            "INSERT INTO app_launcher_icon_overrides (user_id, app_key, icon, updated_at) VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)
             ON CONFLICT(user_id, app_key) DO UPDATE SET icon = excluded.icon, updated_at = CURRENT_TIMESTAMP",
            params![user_id, app_key, icon],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub struct AppLog {
    pub id: String,
    pub source: String,
    pub source_name: Option<String>,
    pub level: String,
    pub message: String,
    pub duration_ms: Option<i64>,
    pub detail: Option<String>,
    pub created_at: Option<String>,
}

pub struct AppLogModel {
    pool: Pool,
}

impl AppLogModel {
    pub fn new(pool: &Pool) -> Self {
        AppLogModel { pool: pool.clone() }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert(
        &self,
        app_id: &str,
        user_id: &str,
        source: &str,
        source_name: Option<&str>,
        level: &str,
        message: &str,
        duration_ms: Option<i64>,
        detail: Option<&str>,
    ) {
        if !matches!(level, "debug" | "warn" | "error") {
            return;
        }
        let conn = match self.pool.get() {
            Ok(c) => c,
            Err(e) => {
                crate::error_logger::log_error("APP_LOG", &format!("pool error: {}", e));
                return;
            }
        };
        let _ = conn.execute(
            "INSERT INTO app_logs (id, app_id, user_id, source, source_name, level, message, duration_ms, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                Uuid::new_v4().to_string(),
                app_id,
                user_id,
                source,
                source_name,
                level,
                message,
                duration_ms,
                detail
            ],
        );
    }

    pub fn list(
        &self,
        app_id: &str,
        user_id: Option<&str>,
        level: Option<&str>,
        source: Option<&str>,
        keyword: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AppLog>, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let user = user_id.unwrap_or("");
        let lv = level.unwrap_or("");
        let src = source.unwrap_or("");
        let kw = format!("%{}%", keyword.unwrap_or(""));
        let mut stmt = conn
            .prepare(
                "SELECT id, source, source_name, level, message, duration_ms, detail, created_at FROM app_logs
                 WHERE app_id = ?1
                   AND (?2 = '' OR user_id = ?2)
                   AND (?3 = '' OR level = ?3)
                   AND (?4 = '' OR source = ?4)
                   AND (?5 = '%%' OR message LIKE ?5 OR COALESCE(source_name,'') LIKE ?5)
                 ORDER BY created_at DESC, id DESC LIMIT ?6 OFFSET ?7",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![app_id, user, lv, src, kw, limit, offset], |row| {
                Ok(AppLog {
                    id: row.get(0)?,
                    source: row.get(1)?,
                    source_name: row.get(2)?,
                    level: row.get(3)?,
                    message: row.get(4)?,
                    duration_ms: row.get(5)?,
                    detail: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn count(
        &self,
        app_id: &str,
        user_id: Option<&str>,
        level: Option<&str>,
        source: Option<&str>,
        keyword: Option<&str>,
    ) -> Result<i64, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let user = user_id.unwrap_or("");
        let lv = level.unwrap_or("");
        let src = source.unwrap_or("");
        let kw = format!("%{}%", keyword.unwrap_or(""));
        conn.query_row(
            "SELECT COUNT(*) FROM app_logs
             WHERE app_id = ?1
               AND (?2 = '' OR user_id = ?2)
               AND (?3 = '' OR level = ?3)
               AND (?4 = '' OR source = ?4)
               AND (?5 = '%%' OR message LIKE ?5 OR COALESCE(source_name,'') LIKE ?5)",
            params![app_id, user, lv, src, kw],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())
    }

    pub fn clear(&self, app_id: &str, user_id: Option<&str>) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let n = match user_id {
            Some(uid) => conn.execute(
                "DELETE FROM app_logs WHERE app_id = ?1 AND user_id = ?2",
                params![app_id, uid],
            ),
            None => conn.execute("DELETE FROM app_logs WHERE app_id = ?1", params![app_id]),
        }
        .map_err(|e| e.to_string())?;
        Ok(n)
    }

    pub fn delete_by_app(&self, app_id: &str) -> Result<(), String> {
        self.clear(app_id, None)?;
        Ok(())
    }

    pub fn cleanup_batch(&self, days: i64, limit: i64) -> Result<usize, String> {
        let conn = self.pool.get().map_err(|e| e.to_string())?;
        let n = conn
            .execute(
                "DELETE FROM app_logs WHERE id IN (
                    SELECT id FROM app_logs WHERE created_at < datetime('now', '-' || ?1 || ' days') LIMIT ?2
                )",
                params![days, limit],
            )
            .map_err(|e| e.to_string())?;
        Ok(n)
    }
}
