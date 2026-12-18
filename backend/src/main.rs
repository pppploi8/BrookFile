mod config;
mod database;
mod handlers;
mod models;
mod app_state;
mod ai;
mod apps;
mod routes;
mod middleware;
mod error_logger;
mod session_manager;
mod storage;
mod backup;
mod restore;
mod static_files;
mod skins;
mod pwa_icons;
mod update;

use actix_web::{web, App, HttpServer};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use crate::backup::{BackupManager, BackupScheduler};
use crate::restore::RestoreManager;

fn start_cleanup_thread(
    pool: database::Pool,
    share_tokens: Arc<Mutex<HashMap<String, crate::app_state::ShareTokenEntry>>>,
    download_tokens: Arc<Mutex<HashMap<String, crate::app_state::DownloadTokenEntry>>>,
) {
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

            {
                let mut tokens = download_tokens.lock().unwrap_or_else(|e| e.into_inner());
                let now = std::time::Instant::now();
                tokens.retain(|_, entry| entry.expires_at > now);
            }
        }
    });
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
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

    update::cleanup_on_startup();
    println!("Startup cleanup checked");

    let database = database::Database::new().expect("Failed to initialize database");
    println!("Database initialized");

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

    match apps::registry::init_builtins() {
        Ok(count) => println!("Builtin apps indexed: {}", count),
        Err(e) => eprintln!("Index builtin apps failed: {}", e),
    }

    let app_state = web::Data::new(app_state::AppState::new(
        database.pool.clone(),
        Arc::clone(&session_manager),
        Arc::clone(&backup_manager),
        Arc::clone(&backup_scheduler),
        Arc::clone(&restore_manager),
    ));
    println!("AppState initialized");

    let ai_hub = Arc::clone(&app_state.ai);
    let app_hub = Arc::clone(&app_state.apps);
    let app_state_for_start = app_state.clone();

    {
        let hub = Arc::clone(&app_hub);
        let cleanup_state = app_state_for_start.clone();
        std::thread::spawn(move || {
            crate::handlers::apps::cleanup_expired_dev_data(&cleanup_state);
            hub.start_enabled_apps();
            hub.start_dev_runtimes();
        });
    }

    {
        let hub = Arc::clone(&app_hub);
        let state_for_orphans = app_state_for_start.clone();
        std::thread::spawn(move || {
            let alive: Vec<String> = crate::apps::registry::scan().into_iter().map(|r| r.app_id).collect();
            let _ = state_for_orphans.ai.models.app_state_model.delete_orphans(&alive);
            for record in crate::apps::registry::scan() {
                if record.is_builtin() && state_for_orphans.ai.models.app_state_model.all()
                    .map(|rows| rows.iter().all(|(id, _)| id != &record.app_id))
                    .unwrap_or(false)
                {
                    let _ = state_for_orphans.ai.models.app_state_model.upsert(&record.app_id, "active");
                }
            }
            let _ = hub;
        });
    }

    {
        let hub = Arc::clone(&app_hub);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = chrono::Local::now();
            Arc::clone(&hub).tick_timers(now.clone());
            Arc::clone(&hub).tick_dev_timers(now);
        });
    }

    crate::apps::file_watch::start(Arc::clone(&app_hub));
    println!("File watcher started");

    let state_for_maintenance = app_state.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        ai_hub.maintenance();
        crate::handlers::apps::cleanup_expired_dev_data(&state_for_maintenance);
    });

    {
        let state_for_dev = app_state.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            if let Ok(expired) = state_for_dev.ai.models.dev_session_model.expired() {
                for session in expired {
                    let _ = state_for_dev
                        .ai
                        .models
                        .dev_session_model
                        .set_running(&session.app_id, false);
                    state_for_dev.apps.stop_dev_runtime(&session.app_id, &session.owner_user_id);
                }
            }
        });
    }

    start_cleanup_thread(database.pool, app_state.share_tokens.clone(), app_state.download_tokens.clone());

    println!("Cleanup thread started");

    let scheduler_clone = Arc::clone(&backup_scheduler);
    tokio::spawn(async move {
        scheduler_clone.run().await;
    });
    println!("Backup scheduler started");

    HttpServer::new(move || {
        App::new()
            .wrap(middleware::AuthMiddleware::new(Arc::clone(&session_manager)))
            .wrap(middleware::SessionMiddleware::new(Arc::clone(&session_manager)))
            .wrap(actix_web::middleware::from_fn(middleware::skill_cli_version))
            .configure(|app| routes::configure(app, app_state.clone()))
    })
    .bind(("0.0.0.0", config.port))?
    .run()
    .await
}
