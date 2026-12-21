use r2d2_sqlite::SqliteConnectionManager;

pub type Pool = r2d2::Pool<SqliteConnectionManager>;

const SCHEMA_VERSION: i32 = 21;

pub struct Database {
    pub pool: Pool,
}

impl Database {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let manager = SqliteConnectionManager::file("database.db")
            .with_init(|conn| {
                conn.execute_batch("PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
            });
        let pool = r2d2::Pool::builder().build(manager)?;

        let db = Database { pool };
        db.init_tables()?;

        Ok(db)
    }

    fn init_tables(&self) -> Result<(), Box<dyn std::error::Error>> {
        let conn = self.pool.get()?;

        let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;

        if version == 0 {
            Self::create_all_tables(&conn)?;
            Self::legacy_fixups(&conn)?;
            conn.execute(&format!("PRAGMA user_version = {}", SCHEMA_VERSION), [])?;
        } else if version < SCHEMA_VERSION {
            Self::migrate_incremental(&conn, version)?;
            conn.execute(&format!("PRAGMA user_version = {}", SCHEMA_VERSION), [])?;
        }

        Self::init_app_dev_tables(&conn)?;
        Self::create_launcher_icons_tables(&conn)?;
        Self::create_user_push_columns(&conn)?;

        Ok(())
    }

    fn init_app_dev_tables(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_dev_sessions (
                app_id TEXT PRIMARY KEY,
                owner_user_id TEXT NOT NULL REFERENCES users(id),
                connection_id TEXT,
                target TEXT NOT NULL DEFAULT 'root',
                revision TEXT,
                ttl_minutes INTEGER NOT NULL DEFAULT 10,
                running INTEGER NOT NULL DEFAULT 1,
                last_access_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_dev_data (
                app_id TEXT PRIMARY KEY,
                last_used_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_program_bindings (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                app_id TEXT NOT NULL,
                program_key TEXT NOT NULL,
                path TEXT NOT NULL,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_app_program_bindings_user_app_key ON app_program_bindings(user_id, app_id, program_key)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_program_bindings_user_app ON app_program_bindings(user_id, app_id)",
            [],
        )?;
        Ok(())
    }


    fn create_all_tables(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS system_config (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT UNIQUE NOT NULL,
                password_hash TEXT NOT NULL,
                root_path TEXT,
                recycle_bin_path TEXT,
                is_admin INTEGER DEFAULT 0,
                expire_at TIMESTAMP,
                remark TEXT,
                feature_order TEXT DEFAULT 'file,ai',
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                mail_address TEXT,
                mail_enabled INTEGER NOT NULL DEFAULT 1,
                push_channel TEXT NOT NULL DEFAULT 'off',
                qq_app_id TEXT,
                qq_app_secret TEXT,
                qq_push_id TEXT
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS upload_cache (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                file_path TEXT NOT NULL,
                temp_file_path TEXT NOT NULL,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                last_updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS backup_rules (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                name TEXT NOT NULL,
                storage_type TEXT NOT NULL,
                storage_config TEXT NOT NULL,
                local_path TEXT NOT NULL,
                encrypted INTEGER DEFAULT 0,
                backup_password TEXT,
                cycle TEXT NOT NULL,
                backup_time TEXT NOT NULL,
                last_backup_time TIMESTAMP,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS backup_logs (
                id TEXT PRIMARY KEY,
                backup_rule_id TEXT NOT NULL REFERENCES backup_rules(id),
                mode TEXT DEFAULT 'full',
                status TEXT NOT NULL,
                backup_success_count INTEGER DEFAULT 0,
                backup_fail_count INTEGER DEFAULT 0,
                cleanup_deleted_count INTEGER DEFAULT 0,
                fail_reason TEXT,
                started_at TIMESTAMP NOT NULL,
                finished_at TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_backup_logs_rule_started ON backup_logs(backup_rule_id, started_at)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS recycle_bin (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                original_path TEXT NOT NULL,
                original_name TEXT NOT NULL,
                is_directory INTEGER NOT NULL DEFAULT 0,
                file_size INTEGER NOT NULL DEFAULT 0,
                deleted_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_recycle_bin_user_deleted ON recycle_bin(user_id, deleted_at)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS shares (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                file_path TEXT NOT NULL,
                file_name TEXT NOT NULL,
                is_directory INTEGER NOT NULL DEFAULT 0,
                share_code TEXT NOT NULL UNIQUE,
                expire_type TEXT NOT NULL DEFAULT 'permanent',
                expire_at TIMESTAMP NULL,
                max_downloads INTEGER NULL,
                download_count INTEGER NOT NULL DEFAULT 0,
                share_mode TEXT NOT NULL DEFAULT 'page',
                password TEXT NULL,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_shares_user_id ON shares(user_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_shares_user_path ON shares(user_id, file_path)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS webdav_configs (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                dav_path TEXT NOT NULL DEFAULT '',
                access_path TEXT NOT NULL,
                password TEXT NOT NULL,
                password_salt TEXT NOT NULL,
                permission TEXT NOT NULL DEFAULT 'full_control',
                global_access INTEGER NOT NULL DEFAULT 0,
                lan_only INTEGER NOT NULL DEFAULT 0,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_webdav_configs_user_id ON webdav_configs(user_id)",
            [],
        )?;

        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_webdav_configs_user_dav_path ON webdav_configs(user_id, dav_path)",
            [],
        )?;

        Self::create_webdav_cors_table(conn)?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                device_name TEXT NOT NULL DEFAULT '',
                user_agent TEXT NOT NULL DEFAULT '',
                ip_address TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL,
                last_access_time INTEGER NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_sessions_user_id ON sessions(user_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_sessions_last_access ON sessions(last_access_time)",
            [],
        )?;

        conn.execute(
            "INSERT OR IGNORE INTO system_config (key, value) VALUES ('system_name', 'BrookFile')",
            [],
        )?;

        Self::create_ai_open_tables(conn)?;
        Self::create_open_api_tables(conn)?;
        Self::create_user_mail_columns(conn)?;
        Self::seed_ai_config_defaults(conn)?;

        Ok(())
    }

    fn legacy_fixups(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let _ = conn.execute(
            "ALTER TABLE webdav_configs ADD COLUMN global_access INTEGER NOT NULL DEFAULT 0",
            [],
        );

        let _ = conn.execute(
            "ALTER TABLE upload_cache ADD COLUMN user_id TEXT NOT NULL DEFAULT ''",
            [],
        );

        let _ = conn.execute(
            "ALTER TABLE webdav_configs ADD COLUMN digest_ha1 TEXT",
            [],
        );

        let _ = conn.execute(
            "ALTER TABLE webdav_configs ADD COLUMN lan_only INTEGER NOT NULL DEFAULT 0",
            [],
        );

        let _ = conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_upload_cache_user_path ON upload_cache(user_id, file_path)",
            [],
        );

        Self::drop_password_salt_if_exists(conn)?;

        Ok(())
    }

    fn migrate_incremental(conn: &r2d2::PooledConnection<SqliteConnectionManager>, from: i32) -> Result<(), Box<dyn std::error::Error>> {
        if from < 2 {
            Self::drop_password_salt_if_exists(conn)?;
        }
        if from < 3 {
            Self::create_webdav_cors_table(conn)?;
        }
        if from < 4 {
            conn.execute("DROP TABLE IF EXISTS sessions", [])?;
            conn.execute(
                "CREATE TABLE sessions (
                    id TEXT PRIMARY KEY,
                    user_id TEXT NOT NULL,
                    device_name TEXT NOT NULL DEFAULT '',
                    user_agent TEXT NOT NULL DEFAULT '',
                    ip_address TEXT NOT NULL DEFAULT '',
                    created_at INTEGER NOT NULL,
                    last_access_time INTEGER NOT NULL
                )",
                [],
            )?;
            conn.execute("CREATE INDEX idx_sessions_user_id ON sessions(user_id)", [])?;
            conn.execute("CREATE INDEX idx_sessions_last_access ON sessions(last_access_time)", [])?;
        }

        if from < 6 {
            let _ = conn.execute("ALTER TABLE users ADD COLUMN ai_chat_path TEXT", []);
            let _ = conn.execute(
                "CREATE TABLE IF NOT EXISTS ai_providers (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    base_url TEXT NOT NULL,
                    api_key TEXT NOT NULL,
                    proxy TEXT NOT NULL DEFAULT '',
                    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
                )",
                [],
            );
            let _ = conn.execute(
                "CREATE TABLE IF NOT EXISTS ai_models (
                    id TEXT PRIMARY KEY,
                    provider_id TEXT NOT NULL REFERENCES ai_providers(id) ON DELETE CASCADE,
                    model_id TEXT NOT NULL,
                    supports_vision INTEGER NOT NULL DEFAULT 0,
                    context_length INTEGER NOT NULL DEFAULT 0,
                    max_output_tokens INTEGER NOT NULL DEFAULT 0,
                    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
                )",
                [],
            );
            let _ = conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_ai_models_provider_id ON ai_models(provider_id)",
                [],
            );
            let _ = conn.execute(
                "CREATE UNIQUE INDEX IF NOT EXISTS idx_ai_models_provider_model ON ai_models(provider_id, model_id)",
                [],
            );
        }

        if from < 9 {
            Self::legacy_fixups(conn)?;
        }

        if from < 10 {
            Self::drop_legacy_ai_tables(conn)?;
        }

        if from < 11 {
            Self::create_ai_open_tables(conn)?;
            Self::create_user_mail_columns(conn)?;
            Self::seed_ai_config_defaults(conn)?;
        }

        if from < 12 {
            Self::upgrade_app_logs_v12(conn)?;
        }

        if from < 13 {
            Self::upgrade_app_logs_v13(conn)?;
        }

        if from < 14 {
            Self::create_open_api_tables(conn)?;
        }

        if from < 15 {
            Self::create_launcher_layout_table(conn)?;
        }

        if from < 16 {
            Self::upgrade_launcher_layouts_v16(conn)?;
        }

        if from < 17 {
            Self::upgrade_launcher_background_v17(conn)?;
        }

        if from < 19 {
            Self::upgrade_launcher_background_shared_v19(conn)?;
        }

        if from < 20 {
            Self::upgrade_launcher_settings_v20(conn)?;
        }

        if from < 21 {
            let _ = conn.execute(
                "ALTER TABLE webdav_configs ADD COLUMN lan_only INTEGER NOT NULL DEFAULT 0",
                [],
            );
        }

        Ok(())
    }

    /// 20：PC 桌面设置（打开模式、外观样式）。
    fn upgrade_launcher_settings_v20(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let mut stmt = conn.prepare("PRAGMA table_info(app_launcher_layouts)")?;
        let columns = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        if columns.is_empty() {
            Self::create_launcher_layout_table(conn)?;
            return Ok(());
        }

        if !columns.iter().any(|name| name == "open_mode") {
            conn.execute(
                "ALTER TABLE app_launcher_layouts ADD COLUMN open_mode TEXT NOT NULL DEFAULT 'single'",
                [],
            )?;
        }
        if !columns.iter().any(|name| name == "appearance") {
            conn.execute(
                "ALTER TABLE app_launcher_layouts ADD COLUMN appearance TEXT NOT NULL DEFAULT 'windows'",
                [],
            )?;
        }
        Ok(())
    }

    /// 15：用户首页布局（图标顺序、文件夹与应用归属）。
    fn create_launcher_layout_table(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_launcher_layouts (
                user_id TEXT PRIMARY KEY REFERENCES users(id),
                pc_layout TEXT NOT NULL DEFAULT '',
                mobile_layout TEXT NOT NULL DEFAULT '',
                background_image TEXT NOT NULL DEFAULT '',
                open_mode TEXT NOT NULL DEFAULT 'single',
                appearance TEXT NOT NULL DEFAULT 'windows',
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        Ok(())
    }

    /// 16：首页布局拆分为 PC 与移动端两套存储，旧布局复制到两端。
    fn upgrade_launcher_layouts_v16(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let mut stmt = conn.prepare("PRAGMA table_info(app_launcher_layouts)")?;
        let columns = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        if columns.is_empty() {
            Self::create_launcher_layout_table(conn)?;
            return Ok(());
        }

        if !columns.iter().any(|name| name == "layout") {
            return Ok(());
        }

        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "DROP TABLE IF EXISTS app_launcher_layouts_old;
             ALTER TABLE app_launcher_layouts RENAME TO app_launcher_layouts_old;
             CREATE TABLE app_launcher_layouts (
                 user_id TEXT PRIMARY KEY REFERENCES users(id),
                 pc_layout TEXT NOT NULL DEFAULT '',
                 mobile_layout TEXT NOT NULL DEFAULT '',
                 updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
             );
             INSERT INTO app_launcher_layouts (user_id, pc_layout, mobile_layout, updated_at)
             SELECT user_id, layout, layout, updated_at FROM app_launcher_layouts_old;
             DROP TABLE app_launcher_layouts_old;",
        )?;
        tx.commit()?;
        Ok(())
    }

    /// 17：用户自定义桌面背景（按用户存 data URL）。
    fn upgrade_launcher_background_v17(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let mut stmt = conn.prepare("PRAGMA table_info(app_launcher_layouts)")?;
        let columns = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        if columns.is_empty() {
            Self::create_launcher_layout_table(conn)?;
            return Ok(());
        }

        if columns.iter().any(|name| name == "background_image") {
            return Ok(());
        }

        conn.execute(
            "ALTER TABLE app_launcher_layouts ADD COLUMN background_image TEXT NOT NULL DEFAULT ''",
            [],
        )?;
        Ok(())
    }

    /// 19：桌面背景和图标改为全用户共享图片库，用户仅保存当前选中的背景与图标。
    fn create_launcher_icons_tables(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_launcher_icons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                icon TEXT NOT NULL UNIQUE,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_launcher_icon_overrides (
                user_id TEXT NOT NULL REFERENCES users(id),
                app_key TEXT NOT NULL,
                icon TEXT NOT NULL,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY (user_id, app_key)
            )",
            [],
        )?;
        Ok(())
    }

    fn create_launcher_backgrounds_table(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_launcher_backgrounds (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                image TEXT NOT NULL UNIQUE,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        Ok(())
    }

    fn upgrade_launcher_background_shared_v19(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        Self::create_launcher_backgrounds_table(conn)?;
        Self::create_launcher_icons_tables(conn)?;

        let mut stmt = conn.prepare("PRAGMA table_info(app_launcher_layouts)")?;
        let columns = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        if columns.is_empty() {
            Self::create_launcher_layout_table(conn)?;
            return Ok(());
        }

        let has_gallery = columns.iter().any(|name| name == "background_images");
        let rows = if has_gallery {
            let mut stmt = conn.prepare("SELECT background_image, background_images FROM app_launcher_layouts")?;
            let mapped = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            mapped.collect::<Result<Vec<_>, _>>()?
        } else {
            let mut stmt = conn.prepare("SELECT background_image FROM app_launcher_layouts")?;
            let mapped = stmt.query_map([], |row| row.get::<_, String>(0))?;
            mapped
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(|image| (image, String::new()))
                .collect()
        };

        for (selected, raw) in rows {
            if !selected.is_empty() {
                conn.execute(
                    "INSERT OR IGNORE INTO app_launcher_backgrounds (image) VALUES (?1)",
                    rusqlite::params![selected],
                )?;
            }
            if has_gallery {
                let images: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
                for image in images {
                    conn.execute(
                        "INSERT OR IGNORE INTO app_launcher_backgrounds (image) VALUES (?1)",
                        rusqlite::params![image],
                    )?;
                }
            }
        }

        if has_gallery {
            conn.execute("ALTER TABLE app_launcher_layouts DROP COLUMN background_images", [])?;
        }
        Ok(())
    }

    /// 14：用户自建开放接口密钥，一个 key 可同时授权系统能力和多个应用方法。
    fn create_open_api_tables(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS open_api_keys (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                token_prefix TEXT NOT NULL,
                token_hash TEXT NOT NULL UNIQUE,
                enabled INTEGER NOT NULL DEFAULT 1,
                last_used_at TIMESTAMP,
                generated_at TIMESTAMP,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_open_api_keys_user_created ON open_api_keys(user_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS open_api_scopes (
                id TEXT PRIMARY KEY,
                key_id TEXT NOT NULL REFERENCES open_api_keys(id) ON DELETE CASCADE,
                kind TEXT NOT NULL CHECK (kind IN ('app','system')),
                app_id TEXT,
                method TEXT NOT NULL
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_open_api_scopes_unique ON open_api_scopes(key_id, kind, COALESCE(app_id, ''), method)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_open_api_scopes_key ON open_api_scopes(key_id)",
            [],
        )?;
        Ok(())
    }

    /// 12：应用日志增加 debug 级别；source 不再限制枚举，兼容调试运行时来源。
    /// 历史 info 日志属于成功操作噪音，迁移时一次性清理。
    fn upgrade_app_logs_v12(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let exists: bool = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'app_logs'",
            [],
            |row| row.get::<_, i64>(0),
        )? > 0;
        if !exists {
            return Ok(());
        }

        for index in [
            "idx_app_logs_app_created",
            "idx_app_logs_app_user_created",
            "idx_app_logs_app_level_created",
            "idx_app_logs_created",
        ] {
            conn.execute(&format!("DROP INDEX IF EXISTS {}", index), [])?;
        }
        conn.execute("ALTER TABLE app_logs RENAME TO app_logs_v11", [])?;
        conn.execute(
            "CREATE TABLE app_logs (
                id TEXT PRIMARY KEY,
                app_id TEXT NOT NULL,
                user_id TEXT NOT NULL REFERENCES users(id),
                source TEXT NOT NULL,
                source_name TEXT,
                level TEXT NOT NULL CHECK (level IN ('debug','warn','error')),
                message TEXT NOT NULL,
                duration_ms INTEGER,
                detail TEXT,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "INSERT INTO app_logs (id, app_id, user_id, source, source_name, level, message, duration_ms, detail, created_at)
             SELECT id, app_id, user_id, source, source_name, level, message, duration_ms, detail, created_at
             FROM app_logs_v11 WHERE level IN ('debug','warn','error')",
            [],
        )?;
        conn.execute("DROP TABLE app_logs_v11", [])?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_created ON app_logs(app_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_user_created ON app_logs(app_id, user_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_level_created ON app_logs(app_id, level, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_created ON app_logs(created_at)",
            [],
        )?;
        Ok(())
    }

    fn upgrade_app_logs_v13(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let exists: bool = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'app_logs'",
            [],
            |row| row.get::<_, i64>(0),
        )? > 0;
        if !exists {
            return Ok(());
        }

        for index in [
            "idx_app_logs_app_created",
            "idx_app_logs_app_user_created",
            "idx_app_logs_app_level_created",
            "idx_app_logs_created",
        ] {
            conn.execute(&format!("DROP INDEX IF EXISTS {}", index), [])?;
        }
        conn.execute("ALTER TABLE app_logs RENAME TO app_logs_v12", [])?;
        conn.execute(
            "CREATE TABLE app_logs (
                id TEXT PRIMARY KEY,
                app_id TEXT NOT NULL,
                user_id TEXT NOT NULL REFERENCES users(id),
                source TEXT NOT NULL,
                source_name TEXT,
                level TEXT NOT NULL CHECK (level IN ('debug','warn','error')),
                message TEXT NOT NULL,
                duration_ms INTEGER,
                detail TEXT,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "INSERT INTO app_logs (id, app_id, user_id, source, source_name, level, message, duration_ms, detail, created_at)
             SELECT id, app_id, user_id, source, source_name, level, message, duration_ms, detail, created_at
             FROM app_logs_v12 WHERE level IN ('debug','warn','error')",
            [],
        )?;
        conn.execute("DROP TABLE app_logs_v12", [])?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_created ON app_logs(app_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_user_created ON app_logs(app_id, user_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_level_created ON app_logs(app_id, level, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_created ON app_logs(created_at)",
            [],
        )?;
        Ok(())
    }

    fn create_webdav_cors_table(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS webdav_cors (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                origin TEXT NOT NULL,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_webdav_cors_user_origin ON webdav_cors(user_id, origin)",
            [],
        )?;
        Ok(())
    }

    /// 11：AI 开放与应用。9 张新表全部 `IF NOT EXISTS`，可在旧库上重复执行。
    fn create_ai_open_tables(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS ai_connections (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                client_name TEXT NOT NULL,
                token_hash TEXT,
                status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','active','expired')),
                expires_at TIMESTAMP,
                last_seen_at TIMESTAMP,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                expired_at TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_ai_connections_token_hash ON ai_connections(token_hash)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ai_connections_user ON ai_connections(user_id, created_at)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS ai_activities (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                connection_id TEXT REFERENCES ai_connections(id) ON DELETE CASCADE,
                app_id TEXT,
                action TEXT NOT NULL,
                path TEXT,
                result TEXT NOT NULL CHECK (result IN ('success','denied','failed')),
                reason TEXT,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ai_activities_user_created ON ai_activities(user_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ai_activities_conn_created ON ai_activities(connection_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ai_activities_app_created ON ai_activities(app_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ai_activities_created ON ai_activities(created_at)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS ai_user_dirs (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                path TEXT NOT NULL,
                permission TEXT NOT NULL CHECK (permission IN ('readonly','readwrite','all')),
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_ai_user_dirs_user_path ON ai_user_dirs(user_id, path)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_ai_user_dirs_user ON ai_user_dirs(user_id)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS ai_user_config (
                user_id TEXT PRIMARY KEY REFERENCES users(id),
                memory_dir TEXT,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS notifications (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                source_kind TEXT NOT NULL CHECK (source_kind IN ('client','app','system')),
                source_id TEXT,
                source_name TEXT NOT NULL,
                level TEXT NOT NULL DEFAULT 'info' CHECK (level IN ('info','warn','error')),
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                link TEXT,
                read_at TIMESTAMP,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_notifications_user_created ON notifications(user_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_notifications_user_read ON notifications(user_id, read_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_notifications_created ON notifications(created_at)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_states (
                app_id TEXT PRIMARY KEY,
                status TEXT NOT NULL CHECK (status IN ('active','offline')),
                published_at TIMESTAMP,
                offline_at TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_bindings (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                app_id TEXT NOT NULL,
                dir_key TEXT NOT NULL,
                path TEXT NOT NULL,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_app_bindings_user_app_key ON app_bindings(user_id, app_id, dir_key)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_bindings_user_app ON app_bindings(user_id, app_id)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_user_prefs (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL REFERENCES users(id),
                app_id TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_app_user_prefs_user_app ON app_user_prefs(user_id, app_id)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_user_prefs_order ON app_user_prefs(user_id, sort_order)",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_launcher_layouts (
                user_id TEXT PRIMARY KEY REFERENCES users(id),
                pc_layout TEXT NOT NULL DEFAULT '',
                mobile_layout TEXT NOT NULL DEFAULT '',
                background_image TEXT NOT NULL DEFAULT '',
                open_mode TEXT NOT NULL DEFAULT 'single',
                appearance TEXT NOT NULL DEFAULT 'windows',
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        Self::create_launcher_backgrounds_table(conn)?;
        Self::create_launcher_icons_tables(conn)?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_logs (
                id TEXT PRIMARY KEY,
                app_id TEXT NOT NULL,
                user_id TEXT NOT NULL REFERENCES users(id),
                source TEXT NOT NULL,
                source_name TEXT,
                level TEXT NOT NULL CHECK (level IN ('debug','warn','error')),
                message TEXT NOT NULL,
                duration_ms INTEGER,
                detail TEXT,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_created ON app_logs(app_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_user_created ON app_logs(app_id, user_id, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_app_level_created ON app_logs(app_id, level, created_at)",
            [],
        )?;
        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_app_logs_created ON app_logs(created_at)",
            [],
        )?;

        Ok(())
    }

    fn create_user_mail_columns(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let has_mail_address: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'mail_address'",
            [],
            |row| row.get::<_, i32>(0),
        )? > 0;
        if !has_mail_address {
            conn.execute("ALTER TABLE users ADD COLUMN mail_address TEXT", [])?;
        }

        let has_mail_enabled: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'mail_enabled'",
            [],
            |row| row.get::<_, i32>(0),
        )? > 0;
        if !has_mail_enabled {
            conn.execute("ALTER TABLE users ADD COLUMN mail_enabled INTEGER NOT NULL DEFAULT 1", [])?;
        }

        Ok(())
    }

    fn create_user_push_columns(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let has_column = |name: &str| -> Result<bool, Box<dyn std::error::Error>> {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = ?1",
                rusqlite::params![name],
                |row| row.get::<_, i32>(0),
            )? > 0)
        };

        if !has_column("push_channel")? {
            conn.execute("ALTER TABLE users ADD COLUMN push_channel TEXT NOT NULL DEFAULT 'off'", [])?;
            conn.execute(
                "UPDATE users SET push_channel = 'mail' WHERE mail_enabled = 1 AND mail_address IS NOT NULL AND TRIM(mail_address) <> ''",
                [],
            )?;
        }
        if !has_column("qq_app_id")? {
            conn.execute("ALTER TABLE users ADD COLUMN qq_app_id TEXT", [])?;
        }
        if !has_column("qq_app_secret")? {
            conn.execute("ALTER TABLE users ADD COLUMN qq_app_secret TEXT", [])?;
        }
        if !has_column("qq_push_id")? {
            conn.execute("ALTER TABLE users ADD COLUMN qq_push_id TEXT", [])?;
        }
        Ok(())
    }

    fn seed_ai_config_defaults(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        for (key, value) in [
            ("mail_smtp_host", ""),
            ("mail_smtp_port", "465"),
            ("mail_smtp_security", "ssl"),
            ("mail_smtp_user", ""),
            ("mail_smtp_password", ""),
            ("mail_from_name", "网盘通知"),
            ("mail_from_address", ""),
            ("notice_retention_days", "30"),
            ("ai_activity_retention_days", "30"),
        ] {
            conn.execute(
                "INSERT OR IGNORE INTO system_config (key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )?;
        }
        Ok(())
    }

    fn drop_password_salt_if_exists(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        let has_password_salt: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'password_salt'",
            [],
            |row| row.get::<_, i32>(0),
        )? > 0;
        if has_password_salt {
            conn.execute("ALTER TABLE users DROP COLUMN password_salt", [])?;
        }

        Ok(())
    }

    /// 10：AI 改造为「接宿主机 Agent CLI」后，网盘不再自持供应商 / 模型与会话存储路径。
    /// `ai_providers` / `ai_models` 直接删除；`users.ai_chat_path` 用 `DROP COLUMN` 移除。
    ///
    /// 这里**不能**用「建新表 → 拷数据 → 换名」的常规做法：`users` 被 shares /
    /// recycle_bin 等多个表以 `REFERENCES users(id)` 引用，且连接初始化时开了
    /// `PRAGMA foreign_keys = ON`，`DROP TABLE users` 会触发外键约束失败。
    /// `DROP COLUMN` 是元数据操作、不重建表，因此不受该限制。
    fn drop_legacy_ai_tables(conn: &r2d2::PooledConnection<SqliteConnectionManager>) -> Result<(), Box<dyn std::error::Error>> {
        conn.execute("DROP TABLE IF EXISTS ai_models", [])?;
        conn.execute("DROP TABLE IF EXISTS ai_providers", [])?;

        let has_column: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('users') WHERE name = 'ai_chat_path'")
            .and_then(|mut stmt| stmt.exists([]))
            .unwrap_or(false);
        if has_column {
            conn.execute("ALTER TABLE users DROP COLUMN ai_chat_path", [])?;
        }
        Ok(())
    }
}
