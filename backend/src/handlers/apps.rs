use crate::app_state::AppState;
use crate::apps::hub::{TunnelFrame, UploadTarget, WsPeer};
use crate::apps::runtime::{run_with_session, ExecCtx};
use crate::apps::{pages, registry};
use crate::handlers::response::{fail_response, get_current_user_id};
use actix_files::HttpRange;
use actix_web::http::{header, StatusCode};
use actix_web::{web, HttpRequest, HttpResponse};
use base64::Engine;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::io::ReaderStream;

fn runtime_code(code: &str) -> String {
    if code.is_empty() {
        return "APP_RUNTIME_ERROR".to_string();
    }
    if code.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
        code.to_string()
    } else {
        "APP_RUNTIME_ERROR".to_string()
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn parse_body(bytes: &[u8]) -> Value {
    if bytes.is_empty() {
        return json!({});
    }
    serde_json::from_slice::<Value>(bytes).unwrap_or(json!({}))
}

fn session_user(req: &HttpRequest, state: &AppState) -> Option<String> {
    let session_id = req.cookie("session_id")?.value().to_string();
    state.session_manager.get(&session_id, "user_id")
}

struct DownloadTarget {
    path: PathBuf,
    name: String,
    mime: String,
}

fn download_target(dirs: &HashMap<String, PathBuf>, spec: &Value) -> Result<DownloadTarget, String> {
    let key = spec.get("key").and_then(Value::as_str).unwrap_or("");
    let rel = spec.get("path").and_then(Value::as_str).unwrap_or("");
    let base = dirs.get(key).ok_or("APP_NO_DATA_DIR")?.clone();
    let norm = crate::ai::access::AccessScope::normalize_rel(rel)
        .map_err(|_| "PATH_INVALID".to_string())?;
    if norm.is_empty() || rel.trim_end().ends_with('/') {
        return Err("PATH_INVALID".to_string());
    }
    let base_canon = std::fs::canonicalize(&base).map_err(|_| "APP_NO_DATA_DIR".to_string())?;
    let path = std::fs::canonicalize(base_canon.join(&norm)).map_err(|_| "FILE_NOT_FOUND".to_string())?;
    if !path.starts_with(&base_canon) || !path.is_file() {
        return Err("FILE_NOT_FOUND".to_string());
    }
    let name = spec
        .get("name")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .map(|v| v.replace('\r', "").replace('\n', ""))
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|v| v.to_str())
                .unwrap_or("download")
                .to_string()
        });
    let mime = spec
        .get("mime")
        .and_then(Value::as_str)
        .map(|v| v.replace('\r', "").replace('\n', ""))
        .unwrap_or_else(|| pages::content_type(&path).to_string());
    Ok(DownloadTarget { path, name, mime })
}

async fn download_response(
    target: DownloadTarget,
    range_header: Option<&str>,
) -> Result<HttpResponse, String> {
    let mut file = tokio::fs::File::open(&target.path)
        .await
        .map_err(|_| "FILE_READ_ERROR".to_string())?;
    let total = file
        .metadata()
        .await
        .map_err(|_| "FILE_READ_ERROR".to_string())?
        .len();
    let disposition = format!(
        "inline; filename*=UTF-8''{}",
        urlencoding::encode(&target.name)
    );

    let (status, start, length) = match range_header {
        None => (StatusCode::OK, 0, total),
        Some(value) => {
            let ranges = match HttpRange::parse(value, total) {
                Ok(ranges) if !ranges.is_empty() => ranges,
                _ => {
                    return Ok(HttpResponse::build(StatusCode::RANGE_NOT_SATISFIABLE)
                        .content_type(target.mime)
                        .insert_header(("Cache-Control", "private, no-cache"))
                        .insert_header(("Accept-Ranges", "bytes"))
                        .insert_header(("X-BF-File", "1"))
                        .insert_header(("Content-Disposition", disposition))
                        .insert_header(("Content-Range", format!("bytes */{}", total)))
                        .finish());
                }
            };
            let range = ranges[0];
            (StatusCode::PARTIAL_CONTENT, range.start, range.length)
        }
    };

    if start > 0 {
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(|_| "FILE_READ_ERROR".to_string())?;
    }

    let reader = ReaderStream::new(file.take(length));
    let mut response = HttpResponse::build(status);
    response
        .content_type(target.mime)
        .insert_header(("Cache-Control", "private, no-cache"))
        .insert_header(("Accept-Ranges", "bytes"))
        .insert_header(("X-BF-File", "1"))
        .insert_header(("Content-Disposition", disposition))
        .insert_header(("Content-Length", length.to_string()));
    if status == StatusCode::PARTIAL_CONTENT {
        response.insert_header((
            "Content-Range",
            format!("bytes {}-{}/{}", start, start + length - 1, total),
        ));
    }
    Ok(response.streaming(reader))
}

fn upload_target(
    dirs: &HashMap<String, PathBuf>,
    spec: &Value,
    user_id: &str,
    app_id: &str,
) -> Result<UploadTarget, String> {
    let key = spec.get("key").and_then(Value::as_str).unwrap_or("");
    let rel = spec.get("path").and_then(Value::as_str).unwrap_or("");
    let base = dirs.get(key).ok_or("APP_NO_DATA_DIR")?.clone();
    let norm = crate::ai::access::AccessScope::normalize_rel(rel)
        .map_err(|_| "PATH_INVALID".to_string())?;
    if norm.is_empty() || rel.trim_end().ends_with('/') {
        return Err("PATH_INVALID".to_string());
    }
    let base = std::fs::canonicalize(&base).map_err(|_| "APP_NO_DATA_DIR".to_string())?;
    let path = base.join(&norm);
    let name = spec
        .get("name")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| {
            Path::new(&path)
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or("upload")
                .to_string()
        });
    let create = spec.get("create").and_then(Value::as_bool).unwrap_or(false);
    Ok(UploadTarget {
        user_id: user_id.to_string(),
        app_id: app_id.to_string(),
        key: key.to_string(),
        base,
        path,
        rel: norm,
        name,
        create,
        expires: Instant::now() + Duration::from_secs(300),
    })
}

fn prepare_app_call(
    state: &AppState,
    app_id: &str,
    user_id: &str,
    method: &str,
) -> Result<(registry::AppRecord, HashMap<String, PathBuf>), String> {
    if method.is_empty()
        || !method.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
        || !method.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("APP_METHOD_INVALID".to_string());
    }
    let record = registry::load(app_id).ok_or_else(|| "APP_NOT_FOUND".to_string())?;
    if !state.apps.is_active(app_id) {
        return Err("APP_NOT_AVAILABLE".to_string());
    }
    let mut dirs = state.apps.bindings_for(user_id, app_id);
    dirs.retain(|key, _| record.manifest.dirs.iter().any(|d| &d.key == key));
    let missing: Vec<String> = record
        .manifest
        .dirs
        .iter()
        .filter(|d| d.required && !dirs.contains_key(&d.key))
        .map(|d| d.key.clone())
        .collect();
    if !missing.is_empty() {
        return Err("APP_NO_DATA_DIR".to_string());
    }
    Ok((record, dirs))
}

/// `POST /api/apps/{appId}/{method}`：执行应用入口脚本里的方法。
pub async fn app_method(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    body: web::Bytes,
) -> HttpResponse {
    let (app_id, method) = path.into_inner();
    let user_id = match get_current_user_id(&req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let (record, dirs) = match prepare_app_call(&state, &app_id, &user_id, &method) {
        Ok(value) => value,
        Err(code) => return fail_response(&code),
    };
    let payload = parse_body(&body);
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    execute_app_method(
        &state,
        &app_id,
        &user_id,
        &method,
        &record,
        dirs,
        payload,
        false,
        range,
    )
    .await
}

/// `GET /api/apps/{appId}/media/{method}`：GET 形态的文件输出，供 `<img>` / `<video>` 直接引用。
pub async fn app_media(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    query: web::Query<HashMap<String, String>>,
) -> HttpResponse {
    let body = web::Bytes::from(query_payload(&query).to_string());
    app_method(req, state, path, body).await
}

fn query_payload(query: &HashMap<String, String>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in query {
        map.insert(key.clone(), Value::String(value.clone()));
    }
    Value::Object(map)
}

pub(crate) async fn execute_app_method(
    state: &AppState,
    app_id: &str,
    user_id: &str,
    method: &str,
    record: &registry::AppRecord,
    dirs: HashMap<String, PathBuf>,
    payload: Value,
    dev: bool,
    range: Option<String>,
) -> HttpResponse {
    let dirs_for_file = dirs.clone();
    let exec = Arc::new(ExecCtx {
        app_id: app_id.to_string(),
        user_id: user_id.to_string(),
        hub: Arc::clone(&state.apps),
        dirs,
        source: "http".to_string(),
        source_name: Some(method.to_string()),
        notify_allowed: record.manifest.permissions.notify,
        udp_allowed: record.manifest.permissions.udp,
        sqlite: Mutex::new(HashMap::new()),
        dev,
        imports: record.manifest.imports.clone(),
    });

    let package = Arc::clone(&record.package);
    let script = record.manifest.entry.script.clone();
    let request_text = truncate(&payload.to_string(), 8000);
    let method_name = method.to_string();
    let started = Instant::now();
    let hub = Arc::clone(&state.apps);
    let app_for_log = app_id.to_string();
    let user_for_log = user_id.to_string();

    let result = web::block(move || {
        run_with_session(
            package,
            exec,
            &script,
            &method_name,
            payload,
            std::time::Duration::from_secs(15),
        )
    })
    .await;

    let duration = started.elapsed().as_millis() as i64;
    match result {
        Ok(Ok(value)) => {
            if let Some(spec) = value.get("__bfFile") {
                let target = match download_target(&dirs_for_file, spec) {
                    Ok(target) => target,
                    Err(code) => {
                        hub.log_with_dev(
                            &app_for_log,
                            &user_for_log,
                            "http",
                            Some(method),
                            "error",
                            &format!("{} 文件描述无效：{}", method, code),
                            Some(duration),
                            None,
                            dev,
                        );
                        return fail_response(&code);
                    }
                };
                hub.log_with_dev(
                    &app_for_log,
                    &user_for_log,
                    "http",
                    Some(method),
                    "debug",
                    &format!("{} 返回文件 {}", method, target.path.display()),
                    Some(duration),
                    Some(json!({ "request": request_text })),
                    dev,
                );
                return match download_response(target, range.as_deref()).await {
                    Ok(response) => response,
                    Err(code) => fail_response(&code),
                };
            }
            if let Some(spec) = value.get("__bfUpload") {
                let target = match upload_target(&dirs_for_file, spec, user_id, app_id) {
                    Ok(target) => target,
                    Err(code) => {
                        hub.log_with_dev(
                            &app_for_log,
                            &user_for_log,
                            "http",
                            Some(method),
                            "error",
                            &format!("{} 上传目标无效：{}", method, code),
                            Some(duration),
                            None,
                            dev,
                        );
                        return fail_response(&code);
                    }
                };
                let name = target.name.clone();
                let token = state.apps.issue_upload(target);
                hub.log_with_dev(
                    &app_for_log,
                    &user_for_log,
                    "http",
                    Some(method),
                    "debug",
                    &format!("{} 签发上传目标", method),
                    Some(duration),
                    Some(json!({ "request": request_text })),
                    dev,
                );
                return HttpResponse::Ok().json(json!({
                    "success": true,
                    "data": { "__bfUpload": { "token": token, "name": name } }
                }));
            }
            let response_text = truncate(&value.to_string(), 4000);
            hub.log_with_dev(
                &app_for_log,
                &user_for_log,
                "http",
                Some(method),
                "debug",
                &format!("{} 调用成功", method),
                Some(duration),
                Some(json!({ "request": request_text, "response": response_text })),
                dev,
            );
            HttpResponse::Ok().json(json!({ "success": true, "data": value }))
        }
        Ok(Err(error)) => {
            hub.log_with_dev(
                &app_for_log,
                &user_for_log,
                "http",
                Some(method),
                "error",
                &format!("{} 调用失败：{}", method, error.message),
                Some(duration),
                Some(json!({ "request": request_text, "stack": truncate(&error.stack, 4000) })),
                dev,
            );
            HttpResponse::Ok().json(json!({
                "success": false,
                "fail_code": runtime_code(&error.code),
                "message": error.message.clone(),
                "detail": error.message,
            }))
        }
        Err(e) => {
            hub.log_with_dev(
                &app_for_log,
                &user_for_log,
                "http",
                Some(method),
                "error",
                &format!("{} 执行异常：{}", method, e),
                Some(duration),
                None,
                dev,
            );
            HttpResponse::Ok().json(json!({
                "success": false,
                "fail_code": "APP_RUNTIME_ERROR",
                "detail": e.to_string(),
            }))
        }
    }
}

fn app_asset_cache_control(record: &registry::AppRecord, versioned: bool, file: &Path) -> &'static str {
    if record.is_builtin() {
        if pages::is_hashed_asset(file) {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        }
    } else if versioned {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    }
}

fn serve_site(req: &HttpRequest, state: &AppState, app_id: &str, tail: &str) -> HttpResponse {
    let record = match registry::load(app_id) {
        Some(r) => r,
        None => return HttpResponse::NotFound().finish(),
    };
    if !state.apps.is_active(app_id) {
        return HttpResponse::NotFound().finish();
    }
    if record.manifest.page.is_empty() {
        return HttpResponse::NotFound().finish();
    }

    let mut relative = tail.trim_start_matches('/').to_string();
    let mut versioned = false;
    if !record.is_builtin() {
        let first = relative.split('/').next().unwrap_or("");
        let requested = first.strip_prefix('v').and_then(|value| value.parse::<u64>().ok());
        if let Some(requested) = requested {
            if requested != record.revision() {
                return HttpResponse::NotFound().finish();
            }
            versioned = true;
            relative = relative[first.len()..].trim_start_matches('/').to_string();
        } else {
            let mut location = format!(
                "/api/apps/{}/site/v{}/{}",
                record.app_id,
                record.revision(),
                relative
            );
            if !req.query_string().is_empty() {
                location.push('?');
                location.push_str(req.query_string());
            }
            return HttpResponse::TemporaryRedirect()
                .insert_header(("Location", location))
                .finish();
        }
    }

    let file = match pages::resolve(&record, &relative) {
        Some(f) => f,
        None => return HttpResponse::NotFound().finish(),
    };
    let content_type = pages::content_type(Path::new(&file));
    if content_type.starts_with("text/html") {
        let html = match record.package.read_text(&file) {
            Ok(h) => h,
            Err(_) => return HttpResponse::NotFound().finish(),
        };
        let tunnels: Vec<(String, String)> = record
            .manifest
            .tunnels
            .iter()
            .map(|t| (t.name.clone(), t.r#type.clone()))
            .collect();
        let injected = pages::inject_sdk(
            &html,
            &record.app_id,
            &record.manifest.name,
            &record.effective_version(),
            record.revision(),
            &tunnels,
        );
        HttpResponse::Ok()
            .content_type(content_type)
            .insert_header(("Cache-Control", "no-store"))
            .body(injected)
    } else {
        match record.package.read_file(&file) {
            Ok(bytes) => HttpResponse::Ok()
                .content_type(content_type)
                .insert_header(("Cache-Control", app_asset_cache_control(&record, versioned, Path::new(&file))))
                .body(bytes),
            Err(_) => HttpResponse::NotFound().finish(),
        }
    }
}

pub async fn app_site_root(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let app_id = path.into_inner();
    if session_user(&req, &state).is_none() {
        return HttpResponse::Unauthorized().finish();
    }
    serve_site(&req, &state, &app_id, "")
}

pub async fn app_site_file(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (app_id, tail) = path.into_inner();
    if session_user(&req, &state).is_none() {
        return HttpResponse::Unauthorized().finish();
    }
    serve_site(&req, &state, &app_id, &tail)
}

fn serve_widget_page(
    req: &HttpRequest,
    state: &web::Data<AppState>,
    app_id: String,
    widget_id: String,
    settings: bool,
) -> HttpResponse {
    if session_user(req, state).is_none() {
        return HttpResponse::Unauthorized().finish();
    }
    let record = match registry::load(&app_id) {
        Some(r) => r,
        None => return HttpResponse::NotFound().finish(),
    };
    if !state.apps.is_active(&record.app_id) {
        return HttpResponse::NotFound().finish();
    }
    let widget = match record.manifest.widgets.iter().find(|item| item.id == widget_id) {
        Some(widget) => widget,
        None => return HttpResponse::NotFound().finish(),
    };
    let path = if settings { &widget.settings } else { &widget.entry };
    if path.is_empty() {
        return HttpResponse::NotFound().finish();
    }
    let html = match record.package.read_text(path) {
        Ok(html) => html,
        Err(_) => return HttpResponse::NotFound().finish(),
    };
    let tunnels: Vec<(String, String)> = record
        .manifest
        .tunnels
        .iter()
        .map(|t| (t.name.clone(), t.r#type.clone()))
        .collect();
    let injected = pages::inject_widget_sdk(
        &html,
        &record.app_id,
        &record.manifest.name,
        &record.effective_version(),
        record.revision(),
        &tunnels,
    );
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .insert_header(("Cache-Control", "no-store"))
        .body(injected)
}

pub async fn app_widget(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (app_id, widget_id) = path.into_inner();
    serve_widget_page(&req, &state, app_id, widget_id, false)
}

pub async fn app_widget_settings(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (app_id, widget_id) = path.into_inner();
    serve_widget_page(&req, &state, app_id, widget_id, true)
}

pub async fn appkit(path: web::Path<(String, String)>) -> HttpResponse {
    let (version, file) = path.into_inner();
    if version != pages::APPKIT_VERSION {
        return HttpResponse::NotFound().finish();
    }
    let (body, content_type) = match file.as_str() {
        "bf.js" => (pages::BF_JS, "text/javascript; charset=utf-8"),
        "ui.js" => (pages::UI_JS, "text/javascript; charset=utf-8"),
        "ui.css" => (pages::UI_CSS, "text/css; charset=utf-8"),
        "tokens.css" => (pages::TOKENS_CSS, "text/css; charset=utf-8"),
        _ => return HttpResponse::NotFound().finish(),
    };
    HttpResponse::Ok()
        .content_type(content_type)
        .insert_header(("Cache-Control", "public, max-age=31536000, immutable"))
        .body(body)
}

pub(crate) struct DevPackage {
    pub(crate) record: registry::AppRecord,
}

pub(crate) fn dev_package(app_id: &str, target: &str) -> Result<DevPackage, String> {
    let record = registry::load(app_id).ok_or_else(|| "APP_NOT_FOUND".to_string())?;
    if target == "pending" {
        let (meta, manifest) = record
            .pending
            .clone()
            .ok_or_else(|| "DEV_PENDING_NOT_FOUND".to_string())?;
        let pending_dir = record.pending_dir();
        let package = Arc::new(crate::apps::package::AppPackage::from_dir(pending_dir.clone()));
        let pending = registry::AppRecord {
            app_id: record.app_id.clone(),
            dir: pending_dir,
            package,
            meta,
            manifest,
            pending: None,
            source: record.source.clone(),
        };
        Ok(DevPackage { record: pending })
    } else {
        Ok(DevPackage { record })
    }
}

pub fn dev_data_dir(app_id: &str) -> PathBuf {
    registry::dev_data_root().join(app_id)
}

pub fn ensure_dev_dirs(app_id: &str, dirs: &[crate::apps::manifest::DirDecl]) -> Result<HashMap<String, PathBuf>, String> {
    if !registry::valid_app_id(app_id) {
        return Err("APP_NOT_FOUND".to_string());
    }
    let base = dev_data_dir(app_id);
    let mut out = HashMap::new();
    for dir in dirs {
        let path = base.join(&dir.key);
        std::fs::create_dir_all(&path).map_err(|_| "DEV_DIR_CREATE_FAILED".to_string())?;
        out.insert(dir.key.clone(), path);
    }
    Ok(out)
}

pub fn remove_dev_data(app_id: &str) {
    if !registry::valid_app_id(app_id) {
        return;
    }
    let dir = dev_data_dir(app_id);
    if dir.is_dir() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    let root = registry::dev_data_root();
    let _ = std::fs::remove_dir(&root);
}

pub const DEV_DATA_RETENTION_DAYS: i64 = 30;

pub fn cleanup_expired_dev_data(state: &AppState) {
    let root = registry::dev_data_root();
    if root.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let app_id = entry.file_name().to_string_lossy().to_string();
                if !registry::valid_app_id(&app_id) {
                    continue;
                }
                let session_last = state
                    .ai
                    .models
                    .dev_session_model
                    .get(&app_id)
                    .ok()
                    .flatten()
                    .map(|session| session.last_access_at);
                let _ = state
                    .ai
                    .models
                    .dev_data_model
                    .touch_if_missing(&app_id, session_last.as_deref());
            }
        }
    }
    let stale = match state.ai.models.dev_data_model.stale(DEV_DATA_RETENTION_DAYS) {
        Ok(items) => items,
        Err(_) => return,
    };
    for app_id in stale {
        if let Ok(Some(session)) = state.ai.models.dev_session_model.get(&app_id) {
            state.apps.stop_dev_runtime(&app_id, &session.owner_user_id);
            let _ = state.ai.models.dev_session_model.set_running(&app_id, false);
        }
        remove_dev_data(&app_id);
        let _ = state.ai.models.dev_data_model.delete(&app_id);
    }
    let _ = std::fs::remove_dir(&root);
}

/// 启动 dev 运行时（后台脚本 + 定时任务使用同一份 dev 包和全局调试目录）。
pub fn start_dev_runtime(state: &AppState, user_id: &str, app_id: &str) -> Result<(), String> {
    if state.apps.has_dev_runtime(app_id, user_id) {
        return Ok(());
    }
    let session = state
        .ai
        .models
        .dev_session_model
        .get(app_id)?
        .ok_or_else(|| "DEV_SESSION_NOT_FOUND".to_string())?;
    let package = dev_package(app_id, &session.target)?;
    let dirs = ensure_dev_dirs(app_id, &package.record.manifest.dirs)?;
    state.apps.start_dev_runtime(
        app_id,
        user_id,
        package.record.dir.clone(),
        package.record.manifest.clone(),
        dirs,
    );
    Ok(())
}

fn dev_session_for(state: &AppState, app_id: &str, user_id: &str) -> Result<crate::models::AppDevSession, String> {
    let session = state
        .ai
        .models
        .dev_session_model
        .get(app_id)?
        .ok_or_else(|| "DEV_SESSION_NOT_FOUND".to_string())?;
    if session.owner_user_id != user_id {
        return Err("DEV_NOT_OWNER".to_string());
    }
    Ok(session)
}

fn dev_available(state: &AppState, app_id: &str) -> Result<bool, String> {
    state.ai.models.dev_session_model.is_available(app_id)
}

fn serve_dev_site(_state: &AppState, package: &DevPackage, tail: &str) -> HttpResponse {
    if package.record.manifest.page.is_empty() {
        return HttpResponse::NotFound().finish();
    }
    let file = match pages::resolve(&package.record, tail) {
        Some(f) => f,
        None => return HttpResponse::NotFound().finish(),
    };
    let content_type = pages::content_type(Path::new(&file));
    if content_type.starts_with("text/html") {
        let html = match package.record.package.read_text(&file) {
            Ok(h) => h,
            Err(_) => return HttpResponse::NotFound().finish(),
        };
        let tunnels: Vec<(String, String)> = package
            .record
            .manifest
            .tunnels
            .iter()
            .map(|t| (t.name.clone(), t.r#type.clone()))
            .collect();
        let injected = pages::inject_sdk_at(
            &html,
            &package.record.app_id,
            &package.record.manifest.name,
            &package.record.effective_version(),
            0,
            &tunnels,
            "/api/dev-apps",
        );
        HttpResponse::Ok()
            .content_type(content_type)
            .insert_header(("Cache-Control", "no-store"))
            .body(injected)
    } else {
        match package.record.package.read_file(&file) {
            Ok(bytes) => HttpResponse::Ok()
                .content_type(content_type)
                .insert_header(("Cache-Control", "no-store"))
                .body(bytes),
            Err(_) => HttpResponse::NotFound().finish(),
        }
    }
}

pub async fn dev_site_root(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let app_id = path.into_inner();
    dev_site_response(&req, &state, &app_id, "")
}

pub async fn dev_site_file(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (app_id, tail) = path.into_inner();
    dev_site_response(&req, &state, &app_id, &tail)
}

fn dev_site_response(req: &HttpRequest, state: &AppState, app_id: &str, tail: &str) -> HttpResponse {
    let user_id = match dev_user(req, state) {
        Some(id) => id,
        None => return HttpResponse::Unauthorized().finish(),
    };
    let session = match dev_session_for(state, app_id, &user_id) {
        Ok(s) => s,
        Err(code) => {
            return if code == "DEV_NOT_OWNER" { HttpResponse::Forbidden().finish() } else { HttpResponse::NotFound().finish() };
        }
    };
    if !dev_available(state, app_id).unwrap_or(false) {
        let _ = state.ai.models.dev_session_model.set_running(app_id, false);
        return HttpResponse::ServiceUnavailable().json(json!({
            "success": false,
            "fail_code": "DEV_SLEEPING",
        }));
    }
    let package = match dev_package(app_id, &session.target) {
        Ok(p) => p,
        Err(_) => return HttpResponse::NotFound().finish(),
    };
    let _ = start_dev_runtime(state, &user_id, app_id);
    let _ = state.ai.models.dev_session_model.touch(app_id);
    let _ = state.ai.models.dev_data_model.touch(app_id);
    serve_dev_site(state, &package, tail)
}

/// `POST /api/dev-apps/{appId}/{method}`：dev 会话下的方法调用。
pub async fn dev_method(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    body: web::Bytes,
) -> HttpResponse {
    let (app_id, method) = path.into_inner();
    let user_id = match dev_user(&req, &state) {
        Some(id) => id,
        None => return fail_response("NOT_LOGGED_IN"),
    };
    if method.is_empty()
        || !method.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
        || !method.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return fail_response("APP_METHOD_INVALID");
    }
    let session = match dev_session_for(&state, &app_id, &user_id) {
        Ok(s) => s,
        Err(code) => return fail_response(&code),
    };
    if !dev_available(&state, &app_id).unwrap_or(false) {
        let _ = state.ai.models.dev_session_model.set_running(&app_id, false);
        return fail_response("DEV_SLEEPING");
    }
    let package = match dev_package(&app_id, &session.target) {
        Ok(p) => p,
        Err(code) => return fail_response(&code),
    };
    let _ = state.ai.models.dev_session_model.touch(&app_id);
    let _ = state.ai.models.dev_data_model.touch(&app_id);
    let dirs = match ensure_dev_dirs(&app_id, &package.record.manifest.dirs) {
        Ok(dirs) => dirs,
        Err(code) => return fail_response(&code),
    };
    let _ = start_dev_runtime(&state, &user_id, &app_id);
    let payload = parse_body(&body);
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    execute_app_method(
        &state,
        &app_id,
        &user_id,
        &method,
        &package.record,
        dirs,
        payload,
        true,
        range,
    )
    .await
}

/// `GET /api/dev-apps/{appId}/media/{method}`：dev 会话下的 GET 文件输出。
pub async fn dev_media(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    query: web::Query<HashMap<String, String>>,
) -> HttpResponse {
    let body = web::Bytes::from(query_payload(&query).to_string());
    dev_method(req, state, path, body).await
}

fn skill_connection(req: &HttpRequest, state: &AppState) -> Option<crate::models::AiConnection> {
    let token = crate::ai::extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    state.ai.authenticate(&token)
}

fn dev_user(req: &HttpRequest, state: &AppState) -> Option<String> {
    if let Some(user_id) = session_user(req, state) {
        return Some(user_id);
    }
    skill_connection(req, state).map(|c| c.user_id)
}

fn skill_dev_body(body: &Value) -> Result<(String, String), String> {
    let app_id = body.get("app_id").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if app_id.is_empty() {
        return Err("APP_ID_REQUIRED".to_string());
    }
    let token = body.get("token").and_then(Value::as_str).unwrap_or("").to_string();
    Ok((app_id, token))
}

fn dev_skill_session(state: &AppState, conn: &crate::models::AiConnection, app_id: &str) -> Result<crate::models::AppDevSession, String> {
    let session = state
        .ai
        .models
        .dev_session_model
        .get(app_id)?
        .ok_or_else(|| "DEV_SESSION_NOT_FOUND".to_string())?;
    if session.owner_user_id != conn.user_id {
        return Err("DEV_NOT_OWNER".to_string());
    }
    Ok(session)
}

pub async fn dev_settings(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    let conn = match skill_connection(&req, &state) {
        Some(c) => c,
        None => return fail_response("NOT_LOGGED_IN"),
    };
    let (app_id, _) = match skill_dev_body(&body) {
        Ok(v) => v,
        Err(code) => return fail_response(&code),
    };
    if let Err(code) = dev_skill_session(&state, &conn, &app_id) {
        return fail_response(&code);
    }
    let minutes = body.get("ttl_minutes").and_then(Value::as_i64).unwrap_or(10);
    if !(1..=1440).contains(&minutes) {
        return fail_response("DEV_TTL_INVALID");
    }
    if state.ai.models.dev_session_model.set_ttl(&app_id, minutes).is_err() {
        return fail_response("INTERNAL_ERROR");
    }
    let _ = state.ai.models.dev_data_model.touch(&app_id);
    HttpResponse::Ok().json(json!({ "success": true, "data": { "ttl_minutes": minutes } }))
}

pub async fn dev_status(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    let conn = match skill_connection(&req, &state) {
        Some(c) => c,
        None => return fail_response("NOT_LOGGED_IN"),
    };
    let (app_id, _) = match skill_dev_body(&body) {
        Ok(v) => v,
        Err(code) => return fail_response(&code),
    };
    let session = match dev_skill_session(&state, &conn, &app_id) {
        Ok(s) => s,
        Err(code) => return fail_response(&code),
    };
    let available = dev_available(&state, &app_id).unwrap_or(false);
    let package = dev_package(&app_id, &session.target);
    let dirs_json: Vec<Value> = match &package {
        Ok(package) => {
            let base = dev_data_dir(&app_id);
            package
                .record
                .manifest
                .dirs
                .iter()
                .map(|d| json!({ "key": d.key, "path": base.join(&d.key).display().to_string() }))
                .collect()
        }
        Err(_) => Vec::new(),
    };
    let (version, background_declared, timers, cli) = match &package {
        Ok(p) => (
            p.record.effective_version(),
            p.record.manifest.background.is_some(),
            p.record.manifest.timers.iter().map(|t| json!({
                "name": t.name,
                "schedule": t.schedule,
                "script": t.script,
                "method": t.method,
            })).collect::<Vec<_>>(),
            p.record.manifest.cli.iter().map(|c| json!({
                "name": c.name,
                "description": c.description,
                "input": c.input,
            })).collect::<Vec<_>>(),
        ),
        Err(_) => (String::new(), false, Vec::new(), Vec::new()),
    };
    HttpResponse::Ok().json(json!({
        "success": true,
        "data": {
            "app_id": app_id,
            "running": session.running && available,
            "available": available,
            "target": session.target,
            "revision": session.revision,
            "ttl_minutes": session.ttl_minutes,
            "last_access_at": session.last_access_at,
            "preview_url": format!("/ai/dev/{}", app_id),
            "api_base": format!("/api/dev-apps/{}", app_id),
            "version": version,
            "dirs": dirs_json,
            "cli": cli,
            "background_declared": background_declared,
            "background_running": state.apps.has_dev_background(&app_id, &conn.user_id),
            "timers": timers,
        }
    }))
}

pub async fn dev_close(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    dev_set_running(req, state, body, false).await
}

pub async fn dev_resume(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    dev_set_running(req, state, body, true).await
}

async fn dev_set_running(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
    running: bool,
) -> HttpResponse {
    let conn = match skill_connection(&req, &state) {
        Some(c) => c,
        None => return fail_response("NOT_LOGGED_IN"),
    };
    let (app_id, _) = match skill_dev_body(&body) {
        Ok(v) => v,
        Err(code) => return fail_response(&code),
    };
    let session = match dev_skill_session(&state, &conn, &app_id) {
        Ok(s) => s,
        Err(code) => return fail_response(&code),
    };
    if running && dev_package(&app_id, &session.target).is_err() {
        return fail_response("DEV_PACKAGE_NOT_FOUND");
    }
    if state.ai.models.dev_session_model.set_running(&app_id, running).is_err() {
        return fail_response("INTERNAL_ERROR");
    }
    if running {
        if let Err(code) = start_dev_runtime(&state, &conn.user_id, &app_id) {
            let _ = state.ai.models.dev_session_model.set_running(&app_id, false);
            return fail_response(&code);
        }
        let _ = state.ai.models.dev_session_model.touch(&app_id);
        let _ = state.ai.models.dev_data_model.touch(&app_id);
    } else {
        state.apps.stop_dev_runtime(&app_id, &conn.user_id);
    }
    HttpResponse::Ok().json(json!({ "success": true, "data": { "running": running } }))
}

pub async fn dev_destroy(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    let conn = match skill_connection(&req, &state) {
        Some(c) => c,
        None => return fail_response("NOT_LOGGED_IN"),
    };
    let (app_id, _) = match skill_dev_body(&body) {
        Ok(v) => v,
        Err(code) => return fail_response(&code),
    };
    let session = match dev_skill_session(&state, &conn, &app_id) {
        Ok(s) => s,
        Err(code) => return fail_response(&code),
    };
    match destroy_dev_package(&state, &app_id, &session.target) {
        Ok(_) => {}
        Err(code) => return fail_response(&code),
    }
    state.apps.stop_dev_runtime(&app_id, &conn.user_id);
    let _ = state.ai.models.dev_session_model.delete(&app_id);
    remove_dev_data(&app_id);
    let _ = state.ai.models.dev_data_model.delete(&app_id);
    HttpResponse::Ok().json(json!({ "success": true }))
}

pub async fn dev_clean(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    let conn = match skill_connection(&req, &state) {
        Some(c) => c,
        None => return fail_response("NOT_LOGGED_IN"),
    };
    let (app_id, _) = match skill_dev_body(&body) {
        Ok(v) => v,
        Err(code) => return fail_response(&code),
    };
    if let Some(session) = state.ai.models.dev_session_model.get(&app_id).ok().flatten() {
        if session.owner_user_id != conn.user_id {
            return fail_response("DEV_NOT_OWNER");
        }
        state.apps.stop_dev_runtime(&app_id, &conn.user_id);
        let _ = state.ai.models.dev_session_model.set_running(&app_id, false);
    }
    remove_dev_data(&app_id);
    let _ = state.ai.models.dev_data_model.delete(&app_id);
    HttpResponse::Ok().json(json!({ "success": true }))
}

pub fn destroy_dev_package(state: &AppState, app_id: &str, target: &str) -> Result<(), String> {    let record = registry::load(app_id).ok_or_else(|| "APP_NOT_FOUND".to_string())?;
    if target == "pending" {
        let pending = record.pending_dir();
        if pending.is_dir() {
            std::fs::remove_dir_all(&pending).map_err(|_| "DEV_DELETE_FAILED".to_string())?;
        }
        return Ok(());
    }
    let _ = state.ai.models.app_state_model.delete(app_id);
    registry::remove_app_files(&record.dir).map_err(|_| "DEV_DELETE_FAILED".to_string())
}

pub async fn app_upload(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<String>,
    query: web::Query<HashMap<String, String>>,
    payload: actix_multipart::Multipart,
) -> HttpResponse {
    let app_id = path.into_inner();
    handle_upload(req, state, app_id, query, payload, false).await
}

pub async fn dev_upload(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<String>,
    query: web::Query<HashMap<String, String>>,
    payload: actix_multipart::Multipart,
) -> HttpResponse {
    let app_id = path.into_inner();
    handle_upload(req, state, app_id, query, payload, true).await
}

async fn handle_upload(
    req: HttpRequest,
    state: web::Data<AppState>,
    app_id: String,
    query: web::Query<HashMap<String, String>>,
    mut payload: actix_multipart::Multipart,
    dev: bool,
) -> HttpResponse {
    let user_id = if dev {
        match dev_user(&req, &state) {
            Some(id) => id,
            None => return fail_response("NOT_LOGGED_IN"),
        }
    } else {
        match get_current_user_id(&req, &state) {
            Ok(id) => id,
            Err(resp) => return resp,
        }
    };
    if registry::load(&app_id).is_none() {
        return fail_response("APP_NOT_FOUND");
    }
    if dev {
        if let Err(code) = dev_session_for(&state, &app_id, &user_id) {
            return fail_response(&code);
        }
        if !dev_available(&state, &app_id).unwrap_or(false) {
            let _ = state.ai.models.dev_session_model.set_running(&app_id, false);
            return fail_response("DEV_SLEEPING");
        }
        let _ = state.ai.models.dev_session_model.touch(&app_id);
        let _ = state.ai.models.dev_data_model.touch(&app_id);
    } else if !state.apps.is_active(&app_id) {
        return fail_response("APP_NOT_AVAILABLE");
    }
    let ticket = query.get("ticket").cloned().unwrap_or_default();
    if ticket.is_empty() {
        return fail_response("APP_UPLOAD_TARGET");
    }
    let target = match state.apps.take_upload(&ticket, &user_id, &app_id) {
        Some(target) => target,
        None => return fail_response("APP_UPLOAD_TARGET"),
    };
    let base_canon = match std::fs::canonicalize(&target.base) {
        Ok(p) => p,
        Err(_) => return fail_response("APP_NO_DATA_DIR"),
    };
    let parent = match target.path.parent() {
        Some(p) => p.to_path_buf(),
        None => return fail_response("PATH_INVALID"),
    };
    if std::fs::create_dir_all(&parent).is_err() {
        return fail_response("FILE_WRITE_ERROR");
    }
    match std::fs::canonicalize(&parent) {
        Ok(p) if p.starts_with(&base_canon) => {}
        _ => return fail_response("NOT_AUTHORIZED"),
    }
    if target.create && target.path.exists() {
        return fail_response("FILE_EXISTS");
    }
    let temp = parent.join(format!(".upload-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = match std::fs::File::create(&temp) {
        Ok(f) => f,
        Err(_) => return fail_response("FILE_WRITE_ERROR"),
    };
    use std::io::Write;
    let mut size: i64 = 0;
    while let Some(chunk) = payload.next().await {
        let mut field = match chunk {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_file(&temp);
                return fail_response("MULTIPART_PARSE_ERROR");
            }
        };
        while let Some(bytes) = field.next().await {
            match bytes {
                Ok(data) => {
                    if file.write_all(&data).is_err() {
                        drop(file);
                        let _ = std::fs::remove_file(&temp);
                        return fail_response("FILE_WRITE_ERROR");
                    }
                    size += data.len() as i64;
                }
                Err(_) => {
                    drop(file);
                    let _ = std::fs::remove_file(&temp);
                    return fail_response("MULTIPART_PARSE_ERROR");
                }
            }
        }
    }
    drop(file);
    if target.create && target.path.exists() {
        let _ = std::fs::remove_file(&temp);
        return fail_response("FILE_EXISTS");
    }
    if target.path.exists() {
        if std::fs::remove_file(&target.path).is_err() {
            let _ = std::fs::remove_file(&temp);
            return fail_response("FILE_WRITE_ERROR");
        }
    }
    if std::fs::rename(&temp, &target.path).is_err() {
        let _ = std::fs::remove_file(&temp);
        return fail_response("FILE_WRITE_ERROR");
    }

    let display = crate::ai::access::AccessScope::display_path(&target.rel);
    let _ = state.ai.models.activity_model.insert(
        &user_id,
        None,
        Some(&app_id),
        "upload",
        Some(&format!("/{}", target.rel)),
        "success",
        None,
    );
    state.apps.log(
        &app_id,
        &user_id,
        "http",
        Some("upload"),
        "debug",
        &format!("写入 {}", display),
        None,
        None,
    );
    HttpResponse::Ok().json(json!({
        "success": true,
        "data": { "key": target.key, "path": target.rel, "name": target.name, "size": size }
    }))
}

async fn run_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    app_id: String,
    channel: String,
    dev: bool,
) -> Result<HttpResponse, actix_web::Error> {
    let user_id = match if dev { dev_user(&req, &state) } else { session_user(&req, &state) } {
        Some(id) => id,
        None => return Ok(HttpResponse::Unauthorized().finish()),
    };
    if !channel.is_empty()
        && !channel
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Ok(HttpResponse::BadRequest().finish());
    }
    let (record, room_app) = if dev {
        let session = match dev_session_for(&state, &app_id, &user_id) {
            Ok(s) => s,
            Err(_) => return Ok(HttpResponse::NotFound().finish()),
        };
        if !dev_available(&state, &app_id).unwrap_or(false) {
            return Ok(HttpResponse::ServiceUnavailable().finish());
        }
        let package = match dev_package(&app_id, &session.target) {
            Ok(p) => p,
            Err(_) => return Ok(HttpResponse::NotFound().finish()),
        };
        let _ = start_dev_runtime(&state, &user_id, &app_id);
        let _ = state.ai.models.dev_session_model.touch(&app_id);
        (package.record, format!("dev:{}", app_id))
    } else {
        let record = match registry::load(&app_id) {
            Some(r) => r,
            None => return Ok(HttpResponse::NotFound().finish()),
        };
        if !state.apps.is_active(&app_id) {
            return Ok(HttpResponse::NotFound().finish());
        }
        (record, app_id.clone())
    };

    let (response, session, mut stream) = actix_ws::handle(&req, payload)?;
    let peer_id = uuid::Uuid::new_v4().to_string();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    state.apps.rooms.add(
        &room_app,
        &user_id,
        &channel,
        crate::apps::hub::WsPeer {
            id: peer_id.clone(),
            tx: tx.clone(),
        },
    );
    if !channel.is_empty() {
        let peers = state.apps.rooms.peers_of(&room_app, &channel);
        let _ = tx.send(json!({ "t": "peers", "peers": peers }));
    }

    let mut sender = session.clone();
    let forward = actix_web::rt::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if sender.text(frame.to_string()).await.is_err() {
                break;
            }
        }
        let _ = sender.close(None).await;
    });

    let hub = Arc::clone(&state.apps);
    let app_for_ws = app_id.clone();
    let user_for_ws = user_id.clone();
    let room_app_for_ws = room_app.clone();
    let channel_for_ws = channel.clone();
    let peer_for_ws = peer_id.clone();
    let has_background = record.manifest.background.is_some();
    let dev_for_ws = dev;

    actix_web::rt::spawn(async move {
        while let Some(message) = stream.next().await {
            let message = match message {
                Ok(m) => m,
                Err(_) => break,
            };
            match message {
                actix_ws::Message::Text(text) => {
                    let frame: Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    if frame.get("t").and_then(|v| v.as_str()) != Some("msg") {
                        continue;
                    }
                    if channel_for_ws.is_empty() {
                        continue;
                    }
                    let data = frame.get("data").cloned().unwrap_or(Value::Null);
                    hub.rooms.broadcast_except(
                        &room_app_for_ws,
                        &user_for_ws,
                        &channel_for_ws,
                        &data,
                        Some(&peer_for_ws),
                    );
                    if has_background {
                        if dev_for_ws {
                            hub.dispatch_channel_to_dev_background(
                                &app_for_ws,
                                &user_for_ws,
                                &channel_for_ws,
                                &peer_for_ws,
                                data,
                            );
                        } else {
                            hub.dispatch_channel_to_background(
                                &app_for_ws,
                                &user_for_ws,
                                &channel_for_ws,
                                &peer_for_ws,
                                data,
                            );
                        }
                    }
                }
                actix_ws::Message::Close(_) => break,
                _ => {}
            }
        }
        hub.rooms
            .remove(&room_app_for_ws, &user_for_ws, &channel_for_ws, &peer_for_ws);
        let _ = session.close(None).await;
        forward.abort();
    });

    Ok(response)
}

pub async fn app_push_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> Result<HttpResponse, actix_web::Error> {
    run_ws(req, payload, state, path.into_inner(), String::new(), false).await
}

pub async fn app_channel_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, actix_web::Error> {
    let (app_id, channel) = path.into_inner();
    run_ws(req, payload, state, app_id, channel, false).await
}

fn valid_app_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

async fn execute_widget_method(
    state: &AppState,
    app_id: &str,
    user_id: &str,
    method: &str,
    payload: Value,
) -> Value {
    let (record, dirs) = match prepare_app_call(state, app_id, user_id, method) {
        Ok(value) => value,
        Err(code) => return json!({ "success": false, "fail_code": code }),
    };
    let response = execute_app_method(
        state,
        app_id,
        user_id,
        method,
        &record,
        dirs,
        payload,
        false,
        None,
    )
    .await;
    if response.headers().contains_key("X-BF-File") {
        return json!({ "success": false, "fail_code": "APP_FILE_RESPONSE" });
    }
    match actix_web::body::to_bytes(response.into_body()).await {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .unwrap_or_else(|_| json!({ "success": false, "fail_code": "INTERNAL_ERROR" })),
        Err(_) => json!({ "success": false, "fail_code": "INTERNAL_ERROR" }),
    }
}

pub async fn widget_bridge_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
) -> Result<HttpResponse, actix_web::Error> {
    let user_id = match session_user(&req, &state) {
        Some(id) => id,
        None => return Ok(HttpResponse::Unauthorized().finish()),
    };
    let (response, mut session, stream) = actix_ws::handle(&req, payload)?;
    let mut stream = stream.max_frame_size(1024 * 1024);
    let peer_id = uuid::Uuid::new_v4().to_string();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let state_clone = state.clone();

    actix_web::rt::spawn(async move {
        let mut subscribed: HashSet<String> = HashSet::new();
        let mut channels: HashMap<(String, String), (String, bool, tokio::task::JoinHandle<()>)> = HashMap::new();
        let mut heartbeat = tokio::time::interval(Duration::from_secs(25));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        heartbeat.tick().await;

        loop {
            tokio::select! {
                frame = rx.recv() => {
                    match frame {
                        Some(frame) => {
                            if session.text(frame.to_string()).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
                message = stream.next() => {
                    let message = match message {
                        Some(Ok(message)) => message,
                        _ => break,
                    };
                    match message {
                        actix_ws::Message::Text(text) => {
                            let frame: Value = match serde_json::from_str(&text) {
                                Ok(value) => value,
                                Err(_) => continue,
                            };
                            let kind = frame.get("t").and_then(Value::as_str).unwrap_or("");
                            match kind {
                                "call" => {
                                    let id = frame.get("id").cloned().unwrap_or(Value::Null);
                                    let app_id = frame.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                                    let method = frame.get("method").and_then(Value::as_str).unwrap_or("").to_string();
                                    let params = frame.get("params").cloned().unwrap_or_else(|| json!({}));
                                    if !valid_app_id(&app_id) || method.is_empty() {
                                        let _ = tx.send(json!({
                                            "t": "result",
                                            "id": id,
                                            "success": false,
                                            "fail_code": "APP_METHOD_INVALID"
                                        }));
                                        continue;
                                    }
                                    let call_state = state_clone.clone();
                                    let call_user = user_id.clone();
                                    let call_tx = tx.clone();
                                    actix_web::rt::spawn(async move {
                                        let result = execute_widget_method(&call_state, &app_id, &call_user, &method, params).await;
                                        let mut out = serde_json::Map::new();
                                        out.insert("t".to_string(), json!("result"));
                                        out.insert("id".to_string(), id);
                                        if let Value::Object(map) = result {
                                            for (key, value) in map {
                                                out.insert(key, value);
                                            }
                                        }
                                        let _ = call_tx.send(Value::Object(out));
                                    });
                                }
                                "subscribe" => {
                                    let app_id = frame.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                                    if valid_app_id(&app_id)
                                        && registry::load(&app_id).is_some()
                                        && state_clone.apps.is_active(&app_id)
                                        && subscribed.insert(app_id.clone())
                                    {
                                        state_clone.apps.rooms.add_push_bridge(&app_id, &user_id, &peer_id, tx.clone());
                                    }
                                }
                                "unsubscribe" => {
                                    let app_id = frame.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                                    if subscribed.remove(&app_id) {
                                        state_clone.apps.rooms.remove_push_bridge(&app_id, &user_id, &peer_id);
                                    }
                                }
                                "channel-open" => {
                                    let app_id = frame.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                                    let channel = frame.get("channel").and_then(Value::as_str).unwrap_or("").to_string();
                                    let valid_channel = !channel.is_empty()
                                        && channel.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                                    if !valid_app_id(&app_id) || !valid_channel {
                                        let _ = tx.send(json!({
                                            "t": "channel-opened",
                                            "app": app_id,
                                            "channel": channel,
                                            "ok": false
                                        }));
                                        continue;
                                    }
                                    let key = (app_id.clone(), channel.clone());
                                    if channels.contains_key(&key) {
                                        let _ = tx.send(json!({
                                            "t": "channel-opened",
                                            "app": app_id,
                                            "channel": channel,
                                            "ok": true
                                        }));
                                        continue;
                                    }
                                    let record = match registry::load(&app_id) {
                                        Some(record) if state_clone.apps.is_active(&app_id) => record,
                                        _ => {
                                            let _ = tx.send(json!({
                                                "t": "channel-opened",
                                                "app": app_id,
                                                "channel": channel,
                                                "ok": false
                                            }));
                                            continue;
                                        }
                                    };
                                    let needs_background = record.manifest.background.is_some();
                                    let room_peer = format!("wb:{}:{}:{}", peer_id, app_id, channel);
                                    let (channel_tx, mut channel_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
                                    let forward_tx = tx.clone();
                                    let forward_app = app_id.clone();
                                    let forward_channel = channel.clone();
                                    let forward_task = actix_web::rt::spawn(async move {
                                        while let Some(frame) = channel_rx.recv().await {
                                            let data = frame.get("data").cloned().unwrap_or(Value::Null);
                                            if forward_tx.send(json!({
                                                "t": "channel",
                                                "app": forward_app,
                                                "channel": forward_channel,
                                                "data": data
                                            })).is_err() {
                                                break;
                                            }
                                        }
                                    });
                                    state_clone.apps.rooms.add(
                                        &app_id,
                                        &user_id,
                                        &channel,
                                        WsPeer { id: room_peer.clone(), tx: channel_tx },
                                    );
                                    channels.insert(key, (room_peer, needs_background, forward_task));
                                    let _ = tx.send(json!({
                                        "t": "channel-opened",
                                        "app": app_id,
                                        "channel": channel,
                                        "ok": true
                                    }));
                                }
                                "channel-send" => {
                                    let app_id = frame.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                                    let channel = frame.get("channel").and_then(Value::as_str).unwrap_or("").to_string();
                                    let data = frame.get("data").cloned().unwrap_or(Value::Null);
                                    if let Some((room_peer, needs_background, _)) = channels.get(&(app_id.clone(), channel.clone())) {
                                        state_clone.apps.rooms.broadcast_except(
                                            &app_id,
                                            &user_id,
                                            &channel,
                                            &data,
                                            Some(room_peer),
                                        );
                                        if *needs_background {
                                            state_clone.apps.dispatch_channel_to_background(
                                                &app_id,
                                                &user_id,
                                                &channel,
                                                room_peer,
                                                data,
                                            );
                                        }
                                    }
                                }
                                "channel-close" => {
                                    let app_id = frame.get("app").and_then(Value::as_str).unwrap_or("").to_string();
                                    let channel = frame.get("channel").and_then(Value::as_str).unwrap_or("").to_string();
                                    if let Some((room_peer, _, task)) = channels.remove(&(app_id.clone(), channel.clone())) {
                                        state_clone.apps.rooms.remove(&app_id, &user_id, &channel, &room_peer);
                                        task.abort();
                                    }
                                }
                                _ => {}
                            }
                        }
                        actix_ws::Message::Ping(bytes) => {
                            if session.pong(&bytes).await.is_err() {
                                break;
                            }
                        }
                        actix_ws::Message::Close(_) => break,
                        _ => {}
                    }
                }
                _ = heartbeat.tick() => {
                    if session.ping(b"").await.is_err() {
                        break;
                    }
                }
            }
        }

        for app_id in subscribed {
            state_clone.apps.rooms.remove_push_bridge(&app_id, &user_id, &peer_id);
        }
        for ((app_id, channel), (room_peer, _, task)) in channels {
            state_clone.apps.rooms.remove(&app_id, &user_id, &channel, &room_peer);
            task.abort();
        }
        let _ = session.close(None).await;
    });

    Ok(response)
}

pub async fn dev_push_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> Result<HttpResponse, actix_web::Error> {
    run_ws(req, payload, state, path.into_inner(), String::new(), true).await
}

pub async fn dev_channel_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, actix_web::Error> {
    let (app_id, channel) = path.into_inner();
    run_ws(req, payload, state, app_id, channel, true).await
}

pub async fn tunnel_client_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    dev: bool,
) -> Result<HttpResponse, actix_web::Error> {
    let (app_id, name) = path.into_inner();
    let user_id = if dev {
        match dev_user(&req, &state) {
            Some(id) => id,
            None => return Ok(HttpResponse::Unauthorized().finish()),
        }
    } else {
        match session_user(&req, &state) {
            Some(id) => id,
            None => return Ok(HttpResponse::Unauthorized().finish()),
        }
    };
    let (record, available) = if dev {
        let session = match dev_session_for(&state, &app_id, &user_id) {
            Ok(s) => s,
            Err(_) => return Ok(HttpResponse::NotFound().finish()),
        };
        let package = match dev_package(&app_id, &session.target) {
            Ok(p) => p,
            Err(_) => return Ok(HttpResponse::NotFound().finish()),
        };
        (package.record, dev_available(&state, &app_id).unwrap_or(false))
    } else {
        let record = match registry::load(&app_id) {
            Some(r) => r,
            None => return Ok(HttpResponse::NotFound().finish()),
        };
        let active = state.apps.is_active(&app_id);
        (record, active)
    };
    let tunnel = match record.manifest.tunnels.iter().find(|t| t.name == name) {
        Some(t) => t.clone(),
        None => return Ok(HttpResponse::NotFound().finish()),
    };
    if !available || !state.apps.tunnels.is_online(&app_id, &name, dev) {
        return Ok(HttpResponse::ServiceUnavailable().finish());
    }

    let (response, session, mut stream) = actix_ws::handle(&req, payload)?;
    let conn_id = uuid::Uuid::new_v4().to_string();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<TunnelFrame>();
    state.apps.tunnels.add_conn(&conn_id, tx);
    state.apps.tunnels.client_send(
        &app_id,
        &name,
        dev,
        json!({ "t": "open", "conn": conn_id, "kind": tunnel.r#type }),
    );

    let mut sender = session.clone();
    let forward = actix_web::rt::spawn(async move {
        while let Some(frame) = rx.recv().await {
            let sent = match frame {
                TunnelFrame::Json(value) => sender.text(value.to_string()).await,
                TunnelFrame::Binary(bytes) => sender.binary(bytes).await,
            };
            if sent.is_err() {
                break;
            }
        }
        let _ = sender.close(None).await;
    });

    let state_clone = state.clone();
    let app_for_ws = app_id.clone();
    let name_for_ws = name.clone();
    let conn_for_ws = conn_id.clone();
    let _ = user_id;

    actix_web::rt::spawn(async move {
        while let Some(message) = stream.next().await {
            let message = match message {
                Ok(m) => m,
                Err(_) => break,
            };
            let (payload_bytes, payload_kind) = match message {
                actix_ws::Message::Text(text) => {
                    let frame: Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    if frame.get("t").and_then(|v| v.as_str()) != Some("msg") {
                        continue;
                    }
                    let data = frame.get("data").cloned().unwrap_or(Value::Null);
                    let payload = match data {
                        Value::String(text) => text.into_bytes(),
                        other => other.to_string().into_bytes(),
                    };
                    (payload, "text")
                }
                actix_ws::Message::Binary(bytes) => (bytes.to_vec(), "binary"),
                actix_ws::Message::Close(_) => break,
                _ => continue,
            };
            let encoded = base64::engine::general_purpose::STANDARD.encode(&payload_bytes);
            state_clone.apps.tunnels.client_send(
                &app_for_ws,
                &name_for_ws,
                dev,
                json!({ "t": "data", "conn": conn_for_ws, "b": encoded, "x": payload_kind }),
            );
        }
        state_clone
            .apps
            .tunnels
            .client_send(&app_for_ws, &name_for_ws, dev, json!({ "t": "close", "conn": conn_for_ws }));
        state_clone.apps.tunnels.remove_conn(&conn_for_ws);
        let _ = session.close(None).await;
        forward.abort();
    });

    Ok(response)
}

async fn proxy_http(
    req: HttpRequest,
    state: web::Data<AppState>,
    app_id: String,
    name: String,
    tail: Option<String>,
    payload: web::Payload,
    dev: bool,
) -> HttpResponse {
    let user_id = if dev {
        match dev_user(&req, &state) {
            Some(id) => id,
            None => return HttpResponse::Unauthorized().finish(),
        }
    } else {
        match get_current_user_id(&req, &state) {
            Ok(id) => id,
            Err(_) => return HttpResponse::Unauthorized().finish(),
        }
    };
    let (record, available) = if dev {
        let session = match dev_session_for(&state, &app_id, &user_id) {
            Ok(s) => s,
            Err(_) => return HttpResponse::NotFound().finish(),
        };
        let package = match dev_package(&app_id, &session.target) {
            Ok(p) => p,
            Err(_) => return HttpResponse::NotFound().finish(),
        };
        (package.record, dev_available(&state, &app_id).unwrap_or(false))
    } else {
        let record = match registry::load(&app_id) {
            Some(r) => r,
            None => return HttpResponse::NotFound().finish(),
        };
        let active = state.apps.is_active(&app_id);
        (record, active)
    };
    let valid = record
        .manifest
        .tunnels
        .iter()
        .any(|t| t.name == name && t.r#type == "http");
    if !valid {
        return HttpResponse::NotFound().finish();
    }
    if !available || !state.apps.tunnels.is_online(&app_id, &name, dev) {
        return HttpResponse::ServiceUnavailable().finish();
    }

    let conn_id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = tokio::sync::oneshot::channel::<Value>();
    state
        .apps
        .tunnels
        .add_pending(&conn_id, &app_id, &name, dev, tx);
    let (body_tx, body_rx) =
        tokio::sync::mpsc::unbounded_channel::<Result<web::Bytes, std::io::Error>>();
    state
        .apps
        .tunnels
        .open_stream(&conn_id, &app_id, &name, dev, body_tx);

    let mut headers = serde_json::Map::new();
    for (key, value) in req.headers() {
        let lower = key.as_str().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host"
                | "cookie"
                | "connection"
                | "keep-alive"
                | "proxy-connection"
                | "proxy-authenticate"
                | "proxy-authorization"
                | "te"
                | "trailer"
                | "transfer-encoding"
                | "upgrade"
                | "expect"
        ) {
            continue;
        }
        if let Ok(text) = value.to_str() {
            headers.insert(key.to_string(), Value::String(text.to_string()));
        }
    }
    let has_body = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            let trimmed = v.trim();
            !trimmed.is_empty() && trimmed != "0"
        })
        .unwrap_or(false)
        || req.headers().contains_key(header::TRANSFER_ENCODING);
    let mut path_value = match tail {
        Some(t) => format!("/{}", t.trim_start_matches('/')),
        None => "/".to_string(),
    };
    if !req.query_string().is_empty() {
        path_value.push('?');
        path_value.push_str(req.query_string());
    }
    let request_frame = json!({
        "t": "req",
        "conn": conn_id,
        "method": req.method().as_str(),
        "path": path_value,
        "headers": headers,
        "body": has_body,
        "stream": true,
    });
    if !state
        .apps
        .tunnels
        .client_send(&app_id, &name, dev, request_frame)
    {
        state.apps.tunnels.take_pending(&conn_id);
        state.apps.tunnels.end_stream(&conn_id);
        return HttpResponse::ServiceUnavailable().finish();
    }

    let forward_state = state.clone();
    let forward_app = app_id.clone();
    let forward_name = name.clone();
    let forward_conn = conn_id.clone();
    actix_web::rt::spawn(async move {
        let mut stream = payload;
        let mut cancelled = false;
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(data) => {
                    for part in data.chunks(64 * 1024) {
                        if part.is_empty() {
                            continue;
                        }
                        let encoded =
                            base64::engine::general_purpose::STANDARD.encode(part);
                        if !forward_state.apps.tunnels.client_send(
                            &forward_app,
                            &forward_name,
                            dev,
                            json!({ "t": "req_body", "conn": forward_conn, "b": encoded }),
                        ) {
                            cancelled = true;
                            break;
                        }
                    }
                    if cancelled {
                        break;
                    }
                }
                Err(_) => {
                    cancelled = true;
                    break;
                }
            }
        }
        let end = if cancelled {
            json!({ "t": "cancel", "conn": forward_conn })
        } else {
            json!({ "t": "req_end", "conn": forward_conn })
        };
        forward_state
            .apps
            .tunnels
            .client_send(&forward_app, &forward_name, dev, end);
    });

    match rx.await {
        Ok(response) => {
            let status = response.get("status").and_then(|v| v.as_u64()).unwrap_or(200) as u16;
            let code = actix_web::http::StatusCode::from_u16(status)
                .unwrap_or(actix_web::http::StatusCode::OK);
            let mut builder = HttpResponse::build(code);
            if let Some(map) = response.get("headers").and_then(|v| v.as_object()) {
                for (key, value) in map {
                    if key.eq_ignore_ascii_case("content-length")
                        || key.eq_ignore_ascii_case("transfer-encoding")
                        || key.eq_ignore_ascii_case("connection")
                        || key.eq_ignore_ascii_case("keep-alive")
                    {
                        continue;
                    }
                    if let Some(text) = value.as_str() {
                        builder.insert_header((key.as_str(), text));
                    }
                }
            }
            let body_stream = futures_util::stream::unfold(body_rx, |mut rx| async move {
                rx.recv().await.map(|item| (item, rx))
            });
            builder.streaming(body_stream)
        }
        Err(_) => {
            state.apps.tunnels.end_stream(&conn_id);
            HttpResponse::BadGateway().finish()
        }
    }
}

pub async fn tunnel_http(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String, String)>,
    payload: web::Payload,
) -> HttpResponse {
    let (app_id, name, tail) = path.into_inner();
    proxy_http(req, state, app_id, name, Some(tail), payload, false).await
}

pub async fn dev_tunnel_http(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String, String)>,
    payload: web::Payload,
) -> HttpResponse {
    let (app_id, name, tail) = path.into_inner();
    proxy_http(req, state, app_id, name, Some(tail), payload, true).await
}

pub async fn tunnel_entry(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, actix_web::Error> {
    let is_ws = req
        .headers()
        .get("Upgrade")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);
    let (app_id, name) = path.into_inner();
    if is_ws {
        return tunnel_client_ws(req, payload, state, web::Path::from((app_id, name)), false).await;
    }
    Ok(proxy_http(req, state, app_id, name, None, payload, false).await)
}

pub async fn dev_tunnel_entry(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> Result<HttpResponse, actix_web::Error> {
    let is_ws = req
        .headers()
        .get("Upgrade")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);
    let (app_id, name) = path.into_inner();
    if is_ws {
        return tunnel_client_ws(req, payload, state, web::Path::from((app_id, name)), true).await;
    }
    Ok(proxy_http(req, state, app_id, name, None, payload, true).await)
}

pub async fn skill_tunnel_ws(
    req: HttpRequest,
    payload: web::Payload,
    state: web::Data<AppState>,
    query: web::Query<HashMap<String, String>>,
) -> Result<HttpResponse, actix_web::Error> {
    let header_token = crate::ai::extract_bearer(
        req.headers()
            .get("Authorization")
            .and_then(|v| v.to_str().ok()),
    );
    let token = if header_token.is_empty() {
        query.get("token").cloned().unwrap_or_default()
    } else {
        header_token
    };
    let conn = match state.ai.authenticate(&token) {
        Some(c) => c,
        None => return Ok(HttpResponse::Unauthorized().finish()),
    };
    let is_admin = state
        .ai
        .models
        .user_model
        .get_user_full(&conn.user_id)
        .ok()
        .flatten()
        .map(|user| user.is_admin)
        .unwrap_or(false);
    let (response, mut session, stream) = actix_ws::handle(&req, payload)?;
    let mut stream = stream.max_frame_size(16 * 1024 * 1024);
    let state_clone = state.clone();
    let user_id = conn.user_id.clone();

    actix_web::rt::spawn(async move {
        if !is_admin {
            let _ = session
                .text(json!({ "t": "error", "fail_code": "APP_FORBIDDEN" }).to_string())
                .await;
            let _ = session.close(None).await;
            return;
        }
        let mut registered: Option<(String, String, bool)> = None;
        let mut receiver: Option<tokio::sync::mpsc::UnboundedReceiver<Value>> = None;

        loop {
            let incoming = if let Some(rx) = receiver.as_mut() {
                tokio::select! {
                    frame = rx.recv() => {
                        match frame {
                            Some(frame) => {
                                if session.text(frame.to_string()).await.is_err() {
                                    break;
                                }
                                continue;
                            }
                            None => break,
                        }
                    }
                    message = stream.next() => message,
                }
            } else {
                stream.next().await
            };

            let message = match incoming {
                Some(Ok(m)) => m,
                _ => break,
            };

            match message {
                actix_ws::Message::Text(text) => {
                    let frame: Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    let kind = frame.get("t").and_then(|v| v.as_str()).unwrap_or("");

                    if registered.is_none() {
                        if kind != "hello" && frame.get("app_id").is_none() {
                            break;
                        }
                        let app_id = frame
                            .get("app_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let name = frame
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let dev = frame
                            .get("dev")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let (record, available) = if dev {
                            let dev_session = match dev_session_for(&state_clone, &app_id, &user_id) {
                                Ok(s) => s,
                                Err(_) => {
                                    let _ = session
                                        .text(json!({ "t": "error", "fail_code": "APP_NOT_FOUND" }).to_string())
                                        .await;
                                    break;
                                }
                            };
                            let package = match dev_package(&app_id, &dev_session.target) {
                                Ok(p) => p,
                                Err(_) => {
                                    let _ = session
                                        .text(json!({ "t": "error", "fail_code": "APP_NOT_FOUND" }).to_string())
                                        .await;
                                    break;
                                }
                            };
                            (package.record, dev_available(&state_clone, &app_id).unwrap_or(false))
                        } else {
                            let record = match registry::load(&app_id) {
                                Some(r) => r,
                                None => {
                                    let _ = session
                                        .text(json!({ "t": "error", "fail_code": "APP_NOT_FOUND" }).to_string())
                                        .await;
                                    break;
                                }
                            };
                            let active = state_clone.apps.is_active(&app_id);
                            (record, active)
                        };
                        let declared = record.manifest.tunnels.iter().any(|t| t.name == name);
                        if !declared || !available {
                            let text = if !declared {
                                json!({ "t": "error", "fail_code": "TUNNEL_NOT_DECLARED" })
                            } else {
                                json!({ "t": "error", "fail_code": "APP_NOT_AVAILABLE" })
                            };
                            let _ = session.text(text.to_string()).await;
                            break;
                        }
                        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
                        receiver = Some(rx);
                        state_clone.apps.tunnels.register(&app_id, &name, dev, tx);
                        registered = Some((app_id.clone(), name.clone(), dev));
                        let _ = session
                            .text(
                                json!({
                                    "t": "ready",
                                    "app_id": app_id,
                                    "name": name,
                                    "stream_http": true
                                })
                                .to_string(),
                            )
                            .await;
                        state_clone.apps.log(
                            &app_id,
                            &user_id,
                            "background",
                            Some(&name),
                            "debug",
                            "通道已连接",
                            None,
                            None,
                        );
                        continue;
                    }

                    match kind {
                        "data" => {
                            let conn_id = frame.get("conn").and_then(|v| v.as_str()).unwrap_or("");
                            if let Some(text) = frame.get("s").and_then(|v| v.as_str()) {
                                state_clone
                                    .apps
                                    .tunnels
                                    .conn_send(conn_id, TunnelFrame::Json(json!({ "t": "msg", "data": text })));
                                continue;
                            }
                            let bytes = frame
                                .get("b")
                                .and_then(|v| v.as_str())
                                .and_then(|v| base64::engine::general_purpose::STANDARD.decode(v).ok());
                            let Some(bytes) = bytes else { continue };
                            if frame.get("x").and_then(|v| v.as_str()) == Some("text") {
                                let text = String::from_utf8_lossy(&bytes).to_string();
                                let value = serde_json::from_str::<Value>(&text)
                                    .unwrap_or_else(|_| Value::String(text));
                                state_clone
                                    .apps
                                    .tunnels
                                    .conn_send(conn_id, TunnelFrame::Json(json!({ "t": "msg", "data": value })));
                            } else {
                                state_clone
                                    .apps
                                    .tunnels
                                    .conn_send(conn_id, TunnelFrame::Binary(bytes));
                            }
                        }
                        "close" => {
                            let conn_id = frame.get("conn").and_then(|v| v.as_str()).unwrap_or("");
                            state_clone.apps.tunnels.remove_conn(conn_id);
                        }
                        "res" => {
                            let conn_id = frame
                                .get("conn")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let streaming = frame
                                .get("stream")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            if streaming {
                                state_clone.apps.tunnels.resolve_pending(&conn_id, frame);
                            } else {
                                let body = frame
                                    .get("b")
                                    .and_then(Value::as_str)
                                    .and_then(|v| {
                                        base64::engine::general_purpose::STANDARD.decode(v).ok()
                                    })
                                    .unwrap_or_default();
                                state_clone.apps.tunnels.resolve_pending(&conn_id, frame);
                                if !body.is_empty() {
                                    let _ = state_clone
                                        .apps
                                        .tunnels
                                        .send_stream(&conn_id, web::Bytes::from(body));
                                }
                                state_clone.apps.tunnels.end_stream(&conn_id);
                            }
                        }
                        "res_body" => {
                            let conn_id = frame
                                .get("conn")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let bytes = frame
                                .get("b")
                                .and_then(Value::as_str)
                                .and_then(|v| {
                                    base64::engine::general_purpose::STANDARD.decode(v).ok()
                                });
                            let Some(bytes) = bytes else { continue };
                            if !state_clone
                                .apps
                                .tunnels
                                .send_stream(&conn_id, web::Bytes::from(bytes))
                            {
                                state_clone.apps.tunnels.end_stream(&conn_id);
                                if let Some((app_id, name, dev)) = registered.as_ref() {
                                    state_clone.apps.tunnels.client_send(
                                        app_id,
                                        name,
                                        *dev,
                                        json!({ "t": "cancel", "conn": conn_id }),
                                    );
                                }
                            }
                        }
                        "res_end" => {
                            let conn_id = frame
                                .get("conn")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            if let Some(err) = frame.get("e").and_then(Value::as_str) {
                                state_clone.apps.tunnels.fail_stream(conn_id, err);
                            } else {
                                state_clone.apps.tunnels.end_stream(conn_id);
                            }
                        }
                        _ => {}
                    }
                }
                actix_ws::Message::Close(_) => break,
                actix_ws::Message::Ping(bytes) => {
                    if session.pong(&bytes).await.is_err() {
                        break;
                    }
                }
                _ => {}
            }
        }

        if let Some((app_id, name, dev)) = registered {
            state_clone.apps.tunnels.unregister(&app_id, &name, dev);
            state_clone
                .apps
                .tunnels
                .cleanup_owner(&app_id, &name, dev);
            state_clone.ai.models.app_log_model.insert(
                &app_id,
                &user_id,
                "background",
                Some(&name),
                "warn",
                "通道已断开",
                None,
                None,
            );
        }
        let _ = session.close(None).await;
    });

    Ok(response)
}

pub fn register(cfg: &mut web::ServiceConfig) {
    cfg.route("/_appkit/{version}/{file}", web::get().to(appkit))
        .route("/api/apps/{app_id}/site", web::get().to(app_site_root))
        .route("/api/apps/{app_id}/site/{tail:.*}", web::get().to(app_site_file))
        .route("/api/apps/{app_id}/widget/{widget_id}/settings", web::get().to(app_widget_settings))
        .route("/api/apps/{app_id}/widget/{widget_id}", web::get().to(app_widget))
        .route("/api/apps/{app_id}/upload", web::post().to(app_upload))
        .route("/api/apps/{app_id}/media/{method}", web::get().to(app_media))
        .route("/api/apps/{app_id}/ws", web::get().to(app_push_ws))
        .route("/api/apps/{app_id}/ws/{channel}", web::get().to(app_channel_ws))
        .route("/api/apps/{app_id}/tunnel/{name}", web::route().to(tunnel_entry))
        .route("/api/apps/{app_id}/tunnel/{name}/{tail:.*}", web::route().to(tunnel_http))
        .route("/api/widgets/ws", web::get().to(widget_bridge_ws))
        .route("/api/skill/tunnel", web::get().to(skill_tunnel_ws))
        .route("/api/apps/{app_id}/{method}", web::post().to(app_method))
        .route("/api/dev-apps/{app_id}/site", web::get().to(dev_site_root))
        .route("/api/dev-apps/{app_id}/site/{tail:.*}", web::get().to(dev_site_file))
        .route("/api/dev-apps/{app_id}/ws", web::get().to(dev_push_ws))
        .route("/api/dev-apps/{app_id}/ws/{channel}", web::get().to(dev_channel_ws))
        .route("/api/dev-apps/{app_id}/upload", web::post().to(dev_upload))
        .route("/api/dev-apps/{app_id}/media/{method}", web::get().to(dev_media))
        .route("/api/dev-apps/{app_id}/tunnel/{name}", web::route().to(dev_tunnel_entry))
        .route("/api/dev-apps/{app_id}/tunnel/{name}/{tail:.*}", web::route().to(dev_tunnel_http))
        .route("/api/skill/app/dev/settings", web::post().to(dev_settings))
        .route("/api/skill/app/dev/status", web::post().to(dev_status))
        .route("/api/skill/app/dev/close", web::post().to(dev_close))
        .route("/api/skill/app/dev/resume", web::post().to(dev_resume))
        .route("/api/skill/app/dev/destroy", web::post().to(dev_destroy))
        .route("/api/skill/app/dev/clean", web::post().to(dev_clean))
        .route("/api/dev-apps/{app_id}/{method}", web::post().to(dev_method));
}

#[allow(dead_code)]
fn _assert_send() {
    fn assert_send<T: Send + Sync>() {}
    assert_send::<UnboundedSender<TunnelFrame>>();
}
