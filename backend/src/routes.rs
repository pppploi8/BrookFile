use crate::app_state::AppState;
use crate::handlers;
use actix_cors::Cors;
use actix_web::http::header;
use actix_web::web;

pub fn configure(app: &mut web::ServiceConfig, app_state: web::Data<AppState>) {
    let cors_cache = app_state.cors_origins.clone();
    let dav_cors = Cors::default()
        .allowed_origin_fn(move |origin, _req| {
            origin
                .to_str()
                .map(|o| cors_cache.read().map(|set| set.contains(o)).unwrap_or(false))
                .unwrap_or(false)
        })
        .allowed_methods(vec![
            "OPTIONS", "HEAD", "PROPFIND", "GET", "PUT", "MKCOL", "COPY", "MOVE", "DELETE",
        ])
        .allowed_headers(vec![
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::HeaderName::from_static("depth"),
            header::HeaderName::from_static("destination"),
            header::HeaderName::from_static("overwrite"),
            header::HeaderName::from_static("if"),
            header::HeaderName::from_static("timeout"),
            header::HeaderName::from_static("lock-token"),
        ])
        .expose_headers(vec![
            header::HeaderName::from_static("dav"),
            header::HeaderName::from_static("allow"),
            header::CONTENT_LENGTH,
            header::ETAG,
            header::LAST_MODIFIED,
            header::WWW_AUTHENTICATE,
        ])
        .max_age(3600);

    app.app_data(app_state.clone())
        .route(
            "/api/system/info",
            web::post().to(handlers::get_system_info),
        )
        .route(
            "/api/system/health",
            web::post().to(handlers::update::health),
        )
        .route(
            "/api/system/update/check",
            web::post().to(handlers::update::check_update),
        )
        .route(
            "/api/system/update/start",
            web::post().to(handlers::update::start_update),
        )
        .route(
            "/api/system/update/status",
            web::post().to(handlers::update::update_status),
        )
        .route(
            "/api/system/update/cancel",
            web::post().to(handlers::update::cancel_update),
        )
        .route(
            "/api/system/update/proxy/get",
            web::post().to(handlers::update::proxy_get),
        )
        .route(
            "/api/system/update/proxy/save",
            web::post().to(handlers::update::proxy_save),
        )
        .route("/api/system/init", web::post().to(handlers::init_system))
        .route(
            "/api/system/browse",
            web::post().to(handlers::browse_folders),
        )
        .route(
            "/api/system/browse_local",
            web::post().to(handlers::browse_local),
        )
        .route(
            "/api/system/get_settings",
            web::post().to(handlers::get_settings),
        )
        .route(
            "/api/system/update_settings",
            web::post().to(handlers::update_settings),
        )
        .route(
            "/api/system/upload_logo",
            web::post().to(handlers::upload_system_logo),
        )
        .route(
            "/api/system/upload_favicon",
            web::post().to(handlers::upload_system_favicon),
        )
        .route(
            "/api/system/delete_logo",
            web::post().to(handlers::delete_system_logo),
        )
        .route(
            "/api/system/logo",
            web::get().to(handlers::get_system_logo),
        )
        .route(
            "/api/system/favicon",
            web::get().to(handlers::get_system_favicon),
        )
        .route("/api/auth/login", web::post().to(handlers::login))
        .route("/api/auth/logout", web::post().to(handlers::logout))
        .route("/api/session/list", web::post().to(handlers::list_sessions))
        .route(
            "/api/session/update_name",
            web::post().to(handlers::update_session_name),
        )
        .route(
            "/api/session/revoke",
            web::post().to(handlers::revoke_session),
        )
        .route("/api/file/browse", web::post().to(handlers::browse_files))
        .route(
            "/api/file/download",
            web::post().to(handlers::download_file),
        )
        .route(
            "/api/file/download_token",
            web::post().to(handlers::create_download_token),
        )
        .route(
            "/api/file/download_by_token/{token}",
            web::get().to(handlers::download_by_token),
        )
        .route(
            "/api/file/create_folder",
            web::post().to(handlers::create_folder),
        )
        .route("/api/file/delete", web::post().to(handlers::delete_file))
        .route("/api/file/move", web::post().to(handlers::move_files))
        .route("/api/file/copy", web::post().to(handlers::copy_files))
        .route("/api/file/rename", web::post().to(handlers::rename_file))
        .route(
            "/api/file/batch_delete",
            web::post().to(handlers::batch_delete),
        )
        .route(
            "/api/file/upload_start",
            web::post().to(handlers::upload_start),
        )
        .route(
            "/api/file/upload_chunk",
            web::post().to(handlers::upload_chunk),
        )
        .route(
            "/api/file/upload_complete",
            web::post().to(handlers::upload_complete),
        )
        .route(
            "/api/file/upload_cancel",
            web::post().to(handlers::upload_cancel),
        )
        .route(
            "/api/file/download_folder",
            web::post().to(handlers::download_folder),
        )
        .route("/api/user/list", web::post().to(handlers::list_users))
        .route("/api/user/get", web::post().to(handlers::get_user))
        .route("/api/user/create", web::post().to(handlers::create_user))
        .route("/api/user/update", web::post().to(handlers::update_user))
        .route("/api/user/delete", web::post().to(handlers::delete_user))
        .route(
            "/api/user/upload_avatar",
            web::post().to(handlers::upload_avatar),
        )
        .route("/api/user/get_avatar", web::post().to(handlers::get_avatar))
        .route(
            "/api/user/delete_avatar",
            web::post().to(handlers::delete_avatar),
        )
        .route(
            "/api/user/change_password",
            web::post().to(handlers::change_password),
        )
        .route(
            "/api/user/update_feature_order",
            web::post().to(handlers::update_feature_order),
        )
        .route(
            "/api/backup/list",
            web::post().to(handlers::list_backup_rules),
        )
        .route("/api/backup/get", web::post().to(handlers::get_backup_rule))
        .route(
            "/api/backup/create",
            web::post().to(handlers::create_backup_rule),
        )
        .route(
            "/api/backup/update",
            web::post().to(handlers::update_backup_rule),
        )
        .route(
            "/api/backup/delete",
            web::post().to(handlers::delete_backup_rule),
        )
        .route("/api/backup/start", web::post().to(handlers::start_backup))
        .route(
            "/api/backup/cancel",
            web::post().to(handlers::cancel_backup),
        )
        .route(
            "/api/backup/progress",
            web::post().to(handlers::get_backup_progress),
        )
        .route(
            "/api/backup/logs",
            web::post().to(handlers::get_backup_logs),
        )
        .route(
            "/api/restore/check",
            web::post().to(handlers::check_restore_target),
        )
        .route(
            "/api/restore/start",
            web::post().to(handlers::start_restore),
        )
        .route(
            "/api/restore/progress",
            web::post().to(handlers::get_restore_progress),
        )
        .route(
            "/api/restore/cancel",
            web::post().to(handlers::cancel_restore),
        )
        .route(
            "/api/restore/retry_file",
            web::post().to(handlers::retry_restore_file),
        )
        .route(
            "/api/recycle/list",
            web::post().to(handlers::list_recycle_bin),
        )
        .route(
            "/api/recycle/restore",
            web::post().to(handlers::restore_recycle_item),
        )
        .route(
            "/api/recycle/batch_restore",
            web::post().to(handlers::batch_restore_recycle_items),
        )
        .route(
            "/api/recycle/delete",
            web::post().to(handlers::delete_recycle_item),
        )
        .route(
            "/api/recycle/batch_delete",
            web::post().to(handlers::batch_delete_recycle_items),
        )
        .route(
            "/api/recycle/empty",
            web::post().to(handlers::empty_recycle_bin),
        )
        .route("/api/share/info", web::post().to(handlers::get_share_info))
        .route(
            "/api/share/get_download_token",
            web::post().to(handlers::get_share_download_token),
        )
        .route(
            "/api/share/file/{code}",
            web::get().to(handlers::download_share_file),
        )
        .route("/api/share/create", web::post().to(handlers::create_share))
        .route(
            "/api/share/get_by_path",
            web::post().to(handlers::get_share_by_path),
        )
        .route("/api/share/list", web::post().to(handlers::list_shares))
        .route("/api/share/delete", web::post().to(handlers::delete_shares))
        .route(
            "/api/webdav/list",
            web::post().to(handlers::list_webdav_configs),
        )
        .route(
            "/api/webdav/create",
            web::post().to(handlers::create_webdav_config),
        )
        .route(
            "/api/webdav/update",
            web::post().to(handlers::update_webdav_config),
        )
        .route(
            "/api/webdav/delete",
            web::post().to(handlers::delete_webdav_config),
        )
        .route(
            "/api/webdav/cors/list",
            web::post().to(handlers::list_webdav_cors),
        )
        .route(
            "/api/webdav/cors/save",
            web::post().to(handlers::save_webdav_cors),
        )
        .route("/api/ai/connections/list", web::post().to(handlers::ai::connection_list))
        .route("/api/ai/connections/update", web::post().to(handlers::ai::connection_update))
        .route("/api/ai/connections/delete", web::post().to(handlers::ai::connection_delete))
        .route("/api/ai/access/get", web::post().to(handlers::ai::access_get))
        .route("/api/ai/access/save", web::post().to(handlers::ai::access_save))
        .route("/api/ai/device/info", web::post().to(handlers::ai::device_info))
        .route("/api/ai/device/authorize", web::post().to(handlers::ai::authorize))
        .route("/api/ai/device/authorize_reject", web::post().to(handlers::ai::authorize_reject))
        .route("/api/ai/apps/list", web::post().to(handlers::ai::apps_list))
        .route("/api/ai/apps/enable", web::post().to(handlers::ai::apps_enable))
        .route("/api/ai/apps/order", web::post().to(handlers::ai::apps_order))
        .route("/api/ai/launcher/get", web::post().to(handlers::ai::launcher_get))
        .route("/api/ai/launcher/save", web::post().to(handlers::ai::launcher_save))
        .route("/api/ai/launcher/widgets/list", web::post().to(handlers::ai::launcher_widgets))
        .route("/api/ai/launcher/settings/get", web::post().to(handlers::ai::launcher_settings_get))
        .route("/api/ai/launcher/settings/save", web::post().to(handlers::ai::launcher_settings_save))
        .route("/api/ai/launcher/background/get", web::post().to(handlers::ai::launcher_background_get))
        .route("/api/ai/launcher/background/upload", web::post().to(handlers::ai::launcher_background_upload))
        .route("/api/ai/launcher/background/delete", web::post().to(handlers::ai::launcher_background_delete))
        .route("/api/ai/launcher/background/save", web::post().to(handlers::ai::launcher_background_save))
        .route("/api/ai/launcher/icons/get", web::post().to(handlers::ai::launcher_icons_get))
        .route("/api/ai/launcher/icons/upload", web::post().to(handlers::ai::launcher_icons_upload))
        .route("/api/ai/launcher/icons/delete", web::post().to(handlers::ai::launcher_icons_delete))
        .route("/api/ai/launcher/icons/save", web::post().to(handlers::ai::launcher_icons_save))
        .route("/api/ai/apps/bindings/get", web::post().to(handlers::ai::app_bindings_get))
        .route("/api/ai/apps/bindings/save", web::post().to(handlers::ai::app_bindings_save))
        .route("/api/ai/apps/runner_info", web::post().to(handlers::ai::runner_info))
        .route("/api/ai/admin/apps/list", web::post().to(handlers::ai::admin_apps_list))
        .route("/api/ai/admin/apps/icon", web::post().to(handlers::ai::admin_app_icon))
        .route("/api/ai/admin/apps/publish", web::post().to(handlers::ai::admin_publish))
        .route("/api/ai/admin/apps/unpublish", web::post().to(handlers::ai::admin_unpublish))
        .route("/api/ai/admin/apps/delete", web::post().to(handlers::ai::admin_delete))
        .route("/api/ai/admin/apps/accept_update", web::post().to(handlers::ai::admin_accept_update))
        .route("/api/ai/admin/apps/reject_update", web::post().to(handlers::ai::admin_reject_update))
        .route("/api/ai/admin/apps/dev_open", web::post().to(handlers::ai::admin_dev_open))
        .route("/api/ai/admin/apps/dev_close", web::post().to(handlers::ai::admin_dev_close))
        .route("/api/ai/admin/apps/dev_destroy", web::post().to(handlers::ai::admin_dev_destroy))
        .route("/api/ai/admin/apps/export", web::post().to(handlers::ai::admin_export))
        .route("/api/ai/admin/apps/import", web::post().to(handlers::ai::admin_import))
        .route("/api/ai/admin/apps/backup_all", web::post().to(handlers::ai::admin_backup_all))
        .route("/api/ai/admin/apps/backup_inspect", web::post().to(handlers::ai::admin_backup_inspect))
        .route("/api/ai/admin/apps/restore", web::post().to(handlers::ai::admin_restore_apps))
        .route("/api/ai/logs/list", web::post().to(handlers::ai::logs_list))
        .route("/api/ai/logs/clear", web::post().to(handlers::ai::logs_clear))
        .route("/api/ai/notices/list", web::post().to(handlers::ai::notices_list))
        .route("/api/ai/notices/stream", web::get().to(handlers::ai::notices_stream))
        .route("/api/ai/notices/unread", web::post().to(handlers::ai::notices_unread))
        .route("/api/ai/notices/read", web::post().to(handlers::ai::notices_read))
        .route("/api/ai/notices/read_all", web::post().to(handlers::ai::notices_read_all))
        .route("/api/ai/notices/delete", web::post().to(handlers::ai::notices_delete))
        .route("/api/ai/activities/list", web::post().to(handlers::ai::activities_list))
        .route("/api/ai/mail/config/get", web::post().to(handlers::ai::mail_config_get))
        .route("/api/ai/mail/config/save", web::post().to(handlers::ai::mail_config_save))
        .route("/api/ai/mail/config/test", web::post().to(handlers::ai::mail_test))
        .route("/api/ai/mail/history", web::post().to(handlers::ai::mail_history))
        .route("/api/ai/mail/user/get", web::post().to(handlers::ai::mail_user_get))
        .route("/api/ai/mail/user/save", web::post().to(handlers::ai::mail_user_save))
        .route("/api/ai/mail/user/test", web::post().to(handlers::ai::mail_user_test))
        .route("/api/ai/push/settings/get", web::post().to(handlers::ai::push_settings_get))
        .route("/api/ai/push/history", web::post().to(handlers::ai::push_history))
        .route("/api/ai/push/mail/save", web::post().to(handlers::ai::push_mail_save))
        .route("/api/ai/push/mail/test", web::post().to(handlers::ai::push_mail_test))
        .route("/api/ai/push/off/save", web::post().to(handlers::ai::push_off_save))
        .route("/api/ai/push/qq/test", web::post().to(handlers::ai::push_qq_test))
        .route("/api/ai/push/qq/status", web::post().to(handlers::ai::push_qq_status))
        .route("/api/ai/push/qq/send_test", web::post().to(handlers::ai::push_qq_send_test))
        .route("/api/ai/push/qq/save", web::post().to(handlers::ai::push_qq_save))
        .route("/api/ai/push/qq/rebind", web::post().to(handlers::ai::push_qq_rebind))
        .route("/api/ai/settings/get", web::post().to(handlers::ai::settings_get))
        .route("/api/ai/settings/save", web::post().to(handlers::ai::settings_save))
        .route("/api/ai/open-api/endpoints", web::post().to(handlers::open_api::endpoints))
        .route("/api/ai/open-api/keys", web::post().to(handlers::open_api::list_keys))
        .route("/api/ai/open-api/keys/create", web::post().to(handlers::open_api::create_key))
        .route("/api/ai/open-api/keys/update", web::post().to(handlers::open_api::update_key))
        .route("/api/ai/open-api/keys/rotate", web::post().to(handlers::open_api::rotate_key))
        .route("/api/ai/open-api/keys/delete", web::post().to(handlers::open_api::delete_key))
        .route("/api/open/v1/system/notify", web::post().to(handlers::open_api::system_notify))
        .route(
            "/api/open/v1/apps/{app_id}/{method}",
            web::post().to(handlers::open_api::app_call),
        )
        .route("/api/skill/auth/start", web::post().to(handlers::skill::auth_start))
        .route("/api/skill/auth/poll", web::post().to(handlers::skill::auth_poll))
        .route("/api/skill/auth/logout", web::post().to(handlers::skill::auth_logout))
        .route("/api/skill/fs/roots", web::post().to(handlers::skill::fs_roots))
        .route("/api/skill/fs/list", web::post().to(handlers::skill::fs_list))
        .route("/api/skill/fs/stat", web::post().to(handlers::skill::fs_stat))
        .route("/api/skill/fs/read", web::post().to(handlers::skill::fs_read))
        .route("/api/skill/fs/search", web::post().to(handlers::skill::fs_search))
        .route("/api/skill/fs/write", web::post().to(handlers::skill::fs_write))
        .route("/api/skill/fs/mkdir", web::post().to(handlers::skill::fs_mkdir))
        .route("/api/skill/fs/rename", web::post().to(handlers::skill::fs_rename))
        .route("/api/skill/fs/move", web::post().to(handlers::skill::fs_move))
        .route("/api/skill/fs/delete", web::post().to(handlers::skill::fs_delete))
        .route("/api/skill/fs/upload_start", web::post().to(handlers::skill::fs_upload_start))
        .route("/api/skill/fs/upload_chunk", web::post().to(handlers::skill::fs_upload_chunk))
        .route("/api/skill/fs/upload_complete", web::post().to(handlers::skill::fs_upload_complete))
        .route("/api/skill/memory/list", web::post().to(handlers::skill::memory_list))
        .route("/api/skill/memory/read", web::post().to(handlers::skill::memory_read))
        .route("/api/skill/memory/write", web::post().to(handlers::skill::memory_write))
        .route("/api/skill/memory/edit", web::post().to(handlers::skill::memory_edit))
        .route("/api/skill/memory/delete", web::post().to(handlers::skill::memory_delete))
        .route("/api/skill/memory/search", web::post().to(handlers::skill::memory_search))
        .route("/api/skill/notify", web::post().to(handlers::skill::notify))
        .route("/api/skill/app/submit", web::post().to(handlers::skill::app_submit))
        .route("/api/skill/app/list", web::post().to(handlers::skill::app_list))
        .route("/api/skill/app/status", web::post().to(handlers::skill::app_status))
        .route("/api/skill/app/call", web::post().to(handlers::skill::app_call))
        .route("/api/skill/app/update", web::post().to(handlers::skill::app_update))
        .route("/api/skill/app/source", web::post().to(handlers::skill::app_source))
        .route("/api/skill/app/logs", web::post().to(handlers::skill::app_logs))
        .route("/api/skill/docs/install", web::get().to(handlers::skill::docs_install))
        .route("/api/skill/docs/skill", web::get().to(handlers::skill::docs_skill))
        .route("/api/skill/docs/app", web::get().to(handlers::skill::docs_app))
        .route("/api/skill/docs/skin", web::get().to(handlers::skill::docs_skin))
        .route("/api/skill/docs/cli", web::get().to(handlers::skill::docs_cli))
        .route("/api/skill/docs/cli_download", web::get().to(handlers::skill::docs_cli_download))
        .route("/ai/skill", web::get().to(handlers::skill::docs_install))
        .route("/ai/skill/INSTALL.md", web::get().to(handlers::skill::docs_install))
        .route("/ai/skill/SKILL.md", web::get().to(handlers::skill::docs_skill))
        .route("/ai/skill/cli.py", web::get().to(handlers::skill::docs_cli))
        .configure(handlers::apps::register)
        .configure(handlers::skins::register)
        .service(
            web::scope("/dav")
                .wrap(dav_cors)
                .route("", web::route().to(handlers::dav_handler))
                .route("/{path:[^{}]*}", web::route().to(handlers::dav_handler)),
        )
        .default_service(
            web::route()
                .guard(actix_web::guard::Get())
                .to(crate::static_files::serve_static),
        );
}
