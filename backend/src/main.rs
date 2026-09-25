mod agent;
mod ai;
mod config;
mod database;
mod handlers;
mod models;
mod app_state;
mod ebook;
mod ebook_metadata;
mod routes;
mod middleware;
mod error_logger;
mod session_manager;
mod storage;
mod backup;
mod restore;
mod search;
mod static_files;

use actix_web::{web, App, HttpServer};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use crate::backup::{BackupManager, BackupScheduler};
use crate::restore::RestoreManager;

fn start_cleanup_thread(pool: database::Pool, notebook_key_cache: Arc<Mutex<HashMap<String, (Vec<u8>, std::time::Instant)>>>, share_tokens: Arc<Mutex<HashMap<String, crate::app_state::ShareTokenEntry>>>) {
    std::thread::spawn(move || {
        let upload_cache_model = models::UploadCacheModel::new(&pool);
        let share_model = models::ShareModel::new(&pool);
        let upload_timeout_seconds: i64 = 300;
        
        loop {
            std::thread::sleep(Duration::from_secs(60));
            
            match upload_cache_model.get_expired_uploads(upload_timeout_seconds) {
                Ok(expired_uploads) => {
                    for cache in expired_uploads {
                        let temp_path = std::path::Path::new(&cache.temp_file_path);
                        if temp_path.exists() {
                            let _ = std::fs::remove_file(temp_path);
                        }
                        let _ = upload_cache_model.delete(&cache.id);
                    }
                }
                Err(e) => {
                    eprintln!("Cleanup thread error: {}", e);
                }
            }

            if let Err(e) = share_model.cleanup_expired(7) {
                error_logger::log_error("SHARE_CLEANUP", &format!("cleanup_expired error: {}", e));
            }

            {
                let mut tokens = share_tokens.lock().unwrap_or_else(|e| e.into_inner());
                let now = std::time::Instant::now();
                tokens.retain(|_, entry| entry.expires_at > now);
            }

            let mut cache = notebook_key_cache.lock().unwrap_or_else(|e| e.into_inner());
            let now = std::time::Instant::now();
            cache.retain(|_, (_, created_at)| now.duration_since(*created_at).as_secs() < 3600);
        }
    });
}

fn cleanup_orphaned_attachments(pool: &database::Pool) {
    let notebook_model = models::NotebookModel::new(pool);
    let user_model = models::UserModel::new(pool);

    let notebooks = match notebook_model.list_all_non_encrypted() {
        Ok(list) => list,
        Err(_) => return,
    };

    for (user_id, nb) in &notebooks {
        let user = match user_model.get_user_full(user_id) {
            Ok(Some(u)) => u,
            _ => continue,
        };
        let root_path = match &user.root_path {
            Some(rp) => rp,
            None => continue,
        };

        let nb_path = std::path::Path::new(root_path).join(&nb.path);
        let attachment_dir = nb_path.join("attachment");
        if !attachment_dir.is_dir() {
            continue;
        }

        let mut referenced = std::collections::HashSet::new();
        for entry in walkdir::WalkDir::new(&nb_path)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension() {
                    if ext == "md" {
                        if let Ok(content) = std::fs::read_to_string(path) {
                            for cap in regex_find_attachments(&content) {
                                referenced.insert(cap);
                            }
                        }
                    }
                }
            }
        }

        if let Ok(entries) = std::fs::read_dir(&attachment_dir) {
            for entry in entries.flatten() {
                let file_path = entry.path();
                if file_path.is_file() {
                    if let Some(name) = file_path.file_name().and_then(|n| n.to_str()) {
                        if !referenced.contains(name) {
                            let _ = std::fs::remove_file(&file_path);
                        }
                    }
                }
            }
        }
    }
}

fn regex_find_attachments(content: &str) -> Vec<String> {
    let mut results = Vec::new();
    let patterns = ["attachment/", "attachment%2F"];
    for line in content.lines() {
        for pat in &patterns {
            let mut search_from = 0;
            while let Some(idx) = line[search_from..].find(pat) {
                let start = search_from + idx + pat.len();
                let rest = &line[start..];
                let end = rest.find(|c: char| c == ')' || c == '>' || c.is_whitespace() || c == '"');
                let filename = match end {
                    Some(e) => &rest[..e],
                    None => rest,
                };
                let filename = filename.trim();
                if !filename.is_empty() && !filename.contains('/') && !filename.contains("..") {
                    if let Some(decoded) = urlencoding::decode(filename).ok() {
                        results.push(decoded.to_string());
                    } else {
                        results.push(filename.to_string());
                    }
                }
                search_from = start;
            }
        }
    }
    results
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    std::panic::set_hook(Box::new(|panic_info| {
        let message = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic".to_string()
        };
        
        let location = panic_info.location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());
        
        error_logger::log_error("PANIC", &format!("{} at {}", message, location));
    }));

    let config = config::Config::init();
    println!("Configuration loaded: port = {}", config.port);

    let database = database::Database::new().expect("Failed to initialize database");
    println!("Database initialized");

    let system_config_model = models::SystemConfigModel::new(&database.pool);

    let fulltext_enabled = match system_config_model.get_config("notebook_fulltext_search") {
        Ok(Some(v)) => v == "true",
        _ => {
            let _ = system_config_model.set_config("notebook_fulltext_search", "true");
            true
        }
    };
    let needs_rebuild_flag = match system_config_model.get_config("notebook_needs_rebuild") {
        Ok(Some(v)) => v == "true",
        _ => false,
    };
    println!("Fulltext search: {}", fulltext_enabled);

    let session_manager = session_manager::SessionManager::new(database.pool.clone());
    println!("SessionManager initialized");

    let backup_manager = Arc::new(BackupManager::new(database.pool.clone()));
    backup_manager.handle_startup_interrupted_tasks().await;
    println!("BackupManager initialized");

    let backup_scheduler = Arc::new(BackupScheduler::new(Arc::clone(&backup_manager), database.pool.clone()));
    backup_scheduler.load_scheduled_rules().await;
    println!("BackupScheduler initialized");

    let restore_manager = Arc::new(RestoreManager::new());
    println!("RestoreManager initialized");

    let ebook_scan_manager = Arc::new(ebook::EbookScanManager::new());
    println!("EbookScanManager initialized");

    let app_state = web::Data::new(app_state::AppState::new(
        database.pool.clone(),
        Arc::clone(&session_manager),
        Arc::clone(&backup_manager),
        Arc::clone(&backup_scheduler),
        Arc::clone(&restore_manager),
        fulltext_enabled,
        Arc::clone(&ebook_scan_manager),
    ));
    // Agent 子进程通过环回地址回调工具桥，地址要等端口确定后才能回填
    app_state
        .tool_bridge
        .set_base_url(&agent::bridge::loopback_base_url(config.port));
    println!("AppState initialized");

    let pool_for_search = database.pool.clone();
    let pool_for_cleanup = database.pool.clone();

    start_cleanup_thread(database.pool, app_state.notebook_key_cache.clone(), app_state.share_tokens.clone());

    println!("Cleanup thread started");

    let search_mgr = Arc::clone(&app_state.search_manager);
    let pool_clone = pool_for_search.clone();
    actix_web::rt::spawn(async move {
        if search_mgr.is_enabled() {
            let notebook_model = crate::models::NotebookModel::new(&pool_clone);
            let user_model = crate::models::UserModel::new(&pool_clone);
            match notebook_model.list_all_non_encrypted() {
                Ok(notebooks) => {
                    for (user_id, nb) in &notebooks {
                        if let Ok(Some(user)) = user_model.get_user_full(user_id) {
                            if let Some(rp) = user.root_path {
                                let full_path = format!("{}/{}", rp, nb.path);
                                if needs_rebuild_flag || search_mgr.needs_rebuild(&nb.id) {
                                    let _ = search_mgr.rebuild_notebook_index(&nb.id, &full_path);
                                }
                            }
                        }
                    }
                    if needs_rebuild_flag {
                        let config_model = crate::models::SystemConfigModel::new(&pool_clone);
                        let _ = config_model.set_config("notebook_needs_rebuild", "false");
                    }
                }
                Err(_) => {}
            }
        }
        loop {
            actix_web::rt::time::sleep(std::time::Duration::from_secs(86400)).await;
            if !search_mgr.is_enabled() {
                continue;
            }
            let pool_inner = crate::models::NotebookModel::new(&pool_clone);
            let user_model_inner = crate::models::UserModel::new(&pool_clone);
            match pool_inner.list_all_non_encrypted() {
                Ok(notebooks) => {
                    for (user_id, nb) in &notebooks {
                        if let Ok(Some(user)) = user_model_inner.get_user_full(user_id) {
                            if let Some(rp) = user.root_path {
                                let full_path = format!("{}/{}", rp, nb.path);
                                let _ = search_mgr.incremental_rebuild(&nb.id, &full_path);
                            }
                        }
                    }
                }
                Err(_) => {}
            }
        }
    });

    let scheduler_clone = Arc::clone(&backup_scheduler);
    tokio::spawn(async move {
        scheduler_clone.run().await;
    });
    println!("Backup scheduler started");

    let pool_cleanup = pool_for_cleanup;
    tokio::spawn(async move {
        loop {
            actix_web::rt::time::sleep(Duration::from_secs(300)).await;
            cleanup_orphaned_attachments(&pool_cleanup);
            ebook::reading_notes::cleanup_orphaned_note_assets(&pool_cleanup);
        }
    });
    println!("Attachment cleanup timer started");

    HttpServer::new(move || {
        App::new()
            .wrap(middleware::AuthMiddleware::new(Arc::clone(&session_manager)))
            .wrap(middleware::SessionMiddleware::new(Arc::clone(&session_manager)))
            .configure(|app| routes::configure(app, app_state.clone()))
    })
    .bind(("0.0.0.0", config.port))?
    .run()
    .await
}
