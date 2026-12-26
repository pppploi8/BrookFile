use crate::ai::access::AccessScope;
use crate::ai::mail::MailConfig;
use crate::ai::{expiry_from_days, hash_token, new_token};
use crate::app_state::AppState;
use crate::apps::manifest;
use crate::apps::pages;
use crate::apps::registry;
use crate::handlers::response::{fail_response, get_current_user_id, get_user_root_path, check_admin};
use crate::handlers::security::{is_path_under_root, is_safe_path};
use actix_web::{web, HttpRequest, HttpResponse};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::broadcast;

fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "success": true, "data": data }))
}

fn format_time(value: Option<String>) -> String {
    let raw = match value {
        Some(v) => v,
        None => return "—".to_string(),
    };
    let naive = match chrono::NaiveDateTime::parse_from_str(&raw, "%Y-%m-%d %H:%M:%S") {
        Ok(v) => v,
        Err(_) => return raw,
    };
    let utc = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc);
    let local = utc.with_timezone(&chrono::Local);
    let today = chrono::Local::now().date_naive();
    if local.date_naive() == today {
        format!("今天 {}", local.format("%H:%M"))
    } else if local.date_naive() == today.pred_opt().unwrap_or(today) {
        format!("昨天 {}", local.format("%H:%M"))
    } else {
        local.format("%m-%d %H:%M").to_string()
    }
}

fn accent_of(app_id: &str) -> String {
    const COLORS: [&str; 8] = [
        "#0ea5e9", "#8b5cf6", "#f59e0b", "#10b981", "#6366f1", "#ec4899", "#14b8a6", "#ef4444",
    ];
    let mut acc: u32 = 0;
    for byte in app_id.as_bytes() {
        acc = acc.wrapping_mul(31).wrapping_add(*byte as u32);
    }
    COLORS[(acc as usize) % COLORS.len()].to_string()
}

fn svg_safe(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("<svg")
        && lower.contains("</svg>")
        && !lower.contains("<script")
        && !lower.contains("<foreignobject")
        && !lower.contains("javascript:")
        && !lower.contains("onload=")
        && !lower.contains("onerror=")
        && !lower.contains("onclick=")
        && !lower.contains("href=\"http")
        && !lower.contains("href='http")
}

fn icon_mime_for_ext(ext: &str) -> Option<&'static str> {
    match ext {
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        "jpg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn image_signature_ok(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "png" => bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
        "jpg" => bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff,
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

fn icon_data_url_from_bytes(bytes: Vec<u8>, path: &str) -> Option<String> {
    let ext = manifest::icon_extension(path)?;
    let max = manifest::icon_max_bytes(path)?;
    if bytes.is_empty() || bytes.len() > max {
        return None;
    }
    if ext == "svg" {
        let text = std::str::from_utf8(&bytes).ok()?;
        if !svg_safe(text) {
            return None;
        }
    } else if !image_signature_ok(ext, &bytes) {
        return None;
    }
    let mime = icon_mime_for_ext(ext)?;
    Some(format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn icon_data_url_from(dir: &Path, icon: &str) -> Option<String> {
    let rel = icon.trim();
    if rel.is_empty() || manifest::icon_extension(rel).is_none() {
        return None;
    }
    let root = std::fs::canonicalize(dir).ok()?;
    let target = std::fs::canonicalize(dir.join(rel)).ok()?;
    if !target.starts_with(&root) || !target.is_file() {
        return None;
    }
    let max = manifest::icon_max_bytes(rel)?;
    if std::fs::metadata(&target).ok()?.len() as usize > max {
        return None;
    }
    icon_data_url_from_bytes(std::fs::read(&target).ok()?, rel)
}

fn icon_data_url_from_package(package: &crate::apps::package::AppPackage, icon: &str) -> Option<String> {
    let rel = icon.trim();
    if rel.is_empty() || manifest::icon_extension(rel).is_none() {
        return None;
    }
    icon_data_url_from_bytes(package.read_file(rel).ok()?, rel)
}

fn decode_image_icon(data: &str) -> Result<(&'static str, Vec<u8>), &'static str> {
    let raw = data.trim();
    let rest = raw.strip_prefix("data:").ok_or("APP_ICON_INVALID")?;
    let (meta, payload) = rest.split_once(',').ok_or("APP_ICON_INVALID")?;
    let mime = meta.strip_suffix(";base64").ok_or("APP_ICON_INVALID")?;
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => return Err("APP_ICON_INVALID"),
    };
    if payload.len() > manifest::MAX_IMAGE_ICON_BYTES * 4 / 3 + 8 {
        return Err("APP_ICON_TOO_LARGE");
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|_| "APP_ICON_INVALID")?;
    if bytes.is_empty() {
        return Err("APP_ICON_INVALID");
    }
    if bytes.len() > manifest::MAX_IMAGE_ICON_BYTES {
        return Err("APP_ICON_TOO_LARGE");
    }
    if !image_signature_ok(ext, &bytes) {
        return Err("APP_ICON_INVALID");
    }
    Ok((ext, bytes))
}

fn app_icon_data_url(record: &registry::AppRecord) -> Option<String> {
    icon_data_url_from_package(&record.package, &record.manifest.icon)
}

fn pending_icon_data_url(record: &registry::AppRecord) -> Option<String> {
    let (_, manifest) = record.pending.as_ref()?;
    icon_data_url_from(&record.pending_dir(), &manifest.icon)
}

fn tunnel_online(state: &AppState, app_id: &str) -> bool {
    match registry::load(app_id) {
        Some(record) => record
            .manifest
            .tunnels
            .iter()
            .any(|t| state.apps.tunnels.is_online(app_id, &t.name, false)),
        None => false,
    }
}

fn app_source_name(record: &registry::AppRecord) -> String {
    if record.is_builtin() {
        "网盘内置".to_string()
    } else {
        record
            .meta
            .client_name
            .clone()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "外部客户端".to_string())
    }
}

// ---------- 连接 ----------

#[derive(Deserialize)]
pub struct ConnectionListRequest {}

pub async fn connection_list(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    _body: web::Json<ConnectionListRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let rows = match state.ai.models.conn_model.list_by_user(&user_id) {
        Ok(rows) => rows,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/connections/list", &e),
    };
    let now = crate::ai::now_string();
    let items: Vec<Value> = rows
        .into_iter()
        .map(|conn| {
            let expired = conn.status == "expired"
                || conn
                    .expires_at
                    .as_deref()
                    .map(|v| v < now.as_str())
                    .unwrap_or(false);
            let expires_days = conn.expires_at.as_deref().and_then(|value| {
                let dt = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").ok()?;
                let days = (dt - chrono::Utc::now().naive_utc()).num_days();
                Some((days.max(0)) as i64)
            });
            json!({
                "id": conn.id,
                "clientName": conn.client_name,
                "expiresDays": expires_days,
                "lastUsed": format_time(conn.last_seen_at),
                "status": if expired { "expired" } else { "active" },
                "expiresAt": conn.expires_at,
                "createdAt": format_time(conn.created_at),
            })
        })
        .collect();
    ok(json!({ "items": items }))
}

#[derive(Deserialize)]
pub struct ConnectionUpdateRequest {
    id: String,
    expires_days: Option<i64>,
}

pub async fn connection_update(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<ConnectionUpdateRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let expires_at = expiry_from_days(body.expires_days);
    match state
        .ai
        .models
        .conn_model
        .update_expires_at(&body.id, &user_id, expires_at.as_deref())
    {
        Ok(_) => ok(json!({ "ok": true })),
        Err(code) => fail_response(&code),
    }
}

#[derive(Deserialize)]
pub struct ConnectionDeleteRequest {
    id: String,
}

pub async fn connection_delete(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<ConnectionDeleteRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.conn_model.delete(&body.id, &user_id) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/connections/delete", &e),
    }
}

// ---------- 访问权限 ----------

#[derive(Deserialize)]
pub struct AccessSaveRequest {
    dirs: Vec<AccessDirInput>,
    #[serde(default)]
    memory_dir: Option<String>,
}

#[derive(Deserialize)]
pub struct AccessDirInput {
    path: String,
    permission: String,
}

fn access_fail(code: &str, field: &str, path: &str) -> HttpResponse {
    HttpResponse::Ok().json(json!({
        "success": false,
        "fail_code": code,
        "field": field,
        "path": path,
    }))
}

fn validate_memory_dir(root: &str, raw: Option<&str>) -> Result<Option<String>, String> {
    let raw = match raw {
        Some(value) => value,
        None => return Ok(None),
    };
    let norm = AccessScope::normalize_rel(raw)?;
    if norm.is_empty() {
        return Ok(None);
    }
    let target = PathBuf::from(root).join(&norm);
    if !target.is_dir() {
        return Err("PATH_NOT_FOUND".to_string());
    }
    let root_real = std::fs::canonicalize(root).map_err(|_| "NO_ROOT_PATH".to_string())?;
    let target_real =
        std::fs::canonicalize(&target).map_err(|_| "PATH_NOT_FOUND".to_string())?;
    if !target_real.starts_with(&root_real) {
        return Err("PATH_INVALID".to_string());
    }
    Ok(Some(norm))
}

pub async fn access_get(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let dirs = match state.ai.models.dir_model.list(&user_id) {
        Ok(dirs) => dirs,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/access/get", &e),
    };
    let memory_dir = state.ai.models.config_model.get_memory_dir(&user_id).unwrap_or(None);
    let root = state
        .ai
        .models
        .user_model
        .get_user_full(&user_id)
        .ok()
        .flatten()
        .and_then(|u| u.root_path);
    ok(json!({
        "dirs": dirs.iter().map(|d| json!({
            "path": if d.path.trim_matches('/').is_empty() { "/".to_string() } else { d.path.clone() },
            "permission": d.permission,
        })).collect::<Vec<_>>(),
        "memoryDir": memory_dir,
        "root": root,
    }))
}

pub async fn access_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AccessSaveRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let root = match state
        .ai
        .models
        .user_model
        .get_user_full(&user_id)
        .ok()
        .flatten()
        .and_then(|u| u.root_path)
    {
        Some(root) => root,
        None => return fail_response("NO_ROOT_PATH"),
    };

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut dirs = Vec::new();
    for input in &body.dirs {
        let norm = match AccessScope::normalize_rel(&input.path) {
            Ok(v) => v,
            Err(code) => return access_fail(&code, "dirs", &input.path),
        };
        if !seen.insert(norm.clone()) {
            return access_fail("DIR_DUPLICATED", "dirs", &input.path);
        }
        if !matches!(input.permission.as_str(), "readonly" | "readwrite" | "all") {
            return access_fail("PARAM_INVALID", "dirs", &input.path);
        }
        let target = PathBuf::from(&root).join(&norm);
        if !target.is_dir() {
            return access_fail("PATH_NOT_FOUND", "dirs", &input.path);
        }
        dirs.push(crate::models::AiUserDir {
            path: norm,
            permission: input.permission.clone(),
        });
    }

    let memory_dir = match validate_memory_dir(&root, body.memory_dir.as_deref()) {
        Ok(value) => value,
        Err(code) => {
            return access_fail(
                &code,
                "memory_dir",
                body.memory_dir.as_deref().unwrap_or(""),
            );
        }
    };

    if let Err(e) = state.ai.models.dir_model.replace_all(&user_id, &dirs) {
        return crate::handlers::response::internal_error_response("/api/ai/access/save", &e);
    }
    if let Err(e) = state.ai.models.config_model.set_memory_dir(&user_id, memory_dir.as_deref()) {
        return crate::handlers::response::internal_error_response("/api/ai/access/save", &e);
    }
    ok(json!({ "ok": true }))
}

// ---------- 授权页 ----------

#[derive(Deserialize)]
pub struct DeviceInfoRequest {
    code: String,
}

pub async fn device_info(state: web::Data<AppState>, body: web::Json<DeviceInfoRequest>) -> HttpResponse {
    match state.ai.device.get(&body.code) {
        Some(code) => ok(json!({
            "clientName": code.client_name,
            "expiresIn": crate::ai::device::DEVICE_CODE_TTL,
        })),
        None => fail_response("DEVICE_CODE_EXPIRED"),
    }
}

#[derive(Deserialize)]
pub struct AuthorizeRequest {
    code: String,
    #[serde(default)]
    client_name: Option<String>,
    #[serde(default)]
    validity_days: Option<i64>,
}

pub async fn authorize(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AuthorizeRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let device = match state.ai.device.get(&body.code) {
        Some(d) => d,
        None => return fail_response("DEVICE_CODE_EXPIRED"),
    };
    if device.rejected {
        return fail_response("DEVICE_CODE_REJECTED");
    }

    // 授权页不再单独配置目录和记忆范围；连接始终跟随当前账户的 AI 访问设置。
    let client_name = body
        .client_name
        .as_deref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or(device.client_name);

    let expires_at = expiry_from_days(body.validity_days);
    let connection_id = match state.ai.models.conn_model.insert_pending(&user_id, &client_name, expires_at.as_deref()) {
        Ok(id) => id,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/authorize", &e),
    };

    let token = new_token();
    match state.ai.models.conn_model.activate(&connection_id, &hash_token(&token)) {
        Ok(_) => {}
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/authorize", &e),
    }
    state.ai.device.approve(&body.code, &user_id, &connection_id, &token, expires_at.as_deref());
    state.ai.models.activity_model.insert(&user_id, Some(&connection_id), None, "authorize", None, "success", None);

    ok(json!({ "ok": true, "clientName": client_name }))
}

#[derive(Deserialize)]
pub struct AuthorizeRejectRequest {
    code: String,
}

pub async fn authorize_reject(state: web::Data<AppState>, body: web::Json<AuthorizeRejectRequest>) -> HttpResponse {
    if state.ai.device.reject(&body.code) {
        ok(json!({ "ok": true }))
    } else {
        fail_response("DEVICE_CODE_EXPIRED")
    }
}

// ---------- 应用（用户） ----------

pub async fn apps_list(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    let records = registry::scan();
    let prefs = state.ai.models.pref_model.list(&user_id).unwrap_or_default();
    let mut items = Vec::new();

    for record in &records {
        if state.apps.status_of(&record.app_id) != "active" {
            continue;
        }
        let pref = prefs.iter().find(|p| p.app_id == record.app_id);
        let enabled = match pref {
            Some(p) => p.enabled,
            None => {
                // 新应用首次出现时就固定排序位；所有应用默认停用，由用户完成设置后手动启用。
                let enabled = false;
                let _ = state.ai.models.pref_model.set_enabled(&user_id, &record.app_id, enabled);
                enabled
            }
        };
        let bindings = state.ai.models.binding_model.list(&user_id, &record.app_id).unwrap_or_default();
        let selected_programs = state.apps.program_bindings_for(&user_id, &record.app_id);
        let detected_programs = state.apps.detected_programs(&user_id, &record.app_id);
        let dir_needs: Vec<Value> = record
            .manifest
            .dirs
            .iter()
            .map(|d| json!({ "key": d.key, "purpose": d.name, "required": d.required }))
            .collect();
        let program_needs: Vec<Value> = record
            .manifest
            .programs
            .iter()
            .map(|p| json!({
                "key": p.key,
                "purpose": p.name,
                "command": p.command,
                "required": p.required,
                "path": selected_programs.get(&p.key).cloned().unwrap_or_default(),
                "detected": detected_programs.get(&p.key).map(|v| v.to_string_lossy().to_string()).unwrap_or_default(),
            }))
            .collect();
        let dir_ready = record
            .manifest
            .dirs
            .iter()
            .filter(|d| d.required)
            .all(|d| bindings.iter().any(|b| b.dir_key == d.key && !b.path.trim().is_empty()));
        let program_ready = record
            .manifest
            .programs
            .iter()
            .filter(|p| p.required)
            .all(|p| {
                selected_programs.get(&p.key).map(|v| !v.trim().is_empty()).unwrap_or(false)
                    || detected_programs.contains_key(&p.key)
            });
        let binding_values: Vec<Value> = bindings
            .iter()
            .map(|b| json!({ "dirKey": b.dir_key, "path": b.path }))
            .collect();
        let latest = state
            .ai
            .models
            .app_log_model
            .list(&record.app_id, Some(&user_id), None, None, None, 1, 0)
            .ok()
            .and_then(|rows| rows.into_iter().next());
        let last_used = latest
            .as_ref()
            .and_then(|row| row.created_at.clone())
            .map(|value| format_time(Some(value)))
            .unwrap_or_else(|| "—".to_string());
        let last_level = latest.as_ref().map(|row| row.level.clone()).unwrap_or_default();

        items.push(json!({
            "id": record.app_id,
            "name": record.manifest.name,
            "source": app_source_name(record),
            "form": record.manifest.form,
            "renderMode": if record.manifest.render_mode() == "full" { "fullscreen" } else { "embedded" },
            "status": "active",
            "description": record.manifest.description,
            "dirNeeds": dir_needs,
            "programNeeds": program_needs,
            "permissions": {
                "notify": record.manifest.permissions.notify,
                "udp": record.manifest.permissions.udp,
                "process": record.manifest.permissions.process,
            },
            "bindings": binding_values,
            "channelOnline": tunnel_online(&state, &record.app_id),
            "lastUsed": last_used,
            "lastLogLevel": last_level,
            "accent": accent_of(&record.app_id),
            "iconUrl": app_icon_data_url(record),
            "version": record.effective_version(),
            "origin": if record.is_builtin() { "builtin" } else { "custom" },
            "enabled": enabled,
            "exports": record.manifest.exports.iter().map(|item| json!({
                "name": item.name,
                "description": item.description,
            })).collect::<Vec<_>>(),
            "imports": record.manifest.imports.clone(),
            "dirReady": dir_ready,
            "programReady": program_ready,
            "settingsReady": dir_ready,
        }));
    }

    let prefs = state.ai.models.pref_model.list(&user_id).unwrap_or(prefs);
    ok(json!({ "items": items, "prefs": prefs.iter().map(|p| json!({ "appId": p.app_id, "enabled": p.enabled, "order": p.sort_order })).collect::<Vec<_>>() }))
}

#[derive(Deserialize)]
pub struct AppToggleRequest {
    id: String,
    enabled: bool,
}

pub async fn apps_enable(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppToggleRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if state.apps.status_of(&body.id) != "active" {
        return fail_response("APP_NOT_AVAILABLE");
    }
    if body.enabled {
        let Some(record) = registry::load(&body.id) else {
            return fail_response("APP_NOT_AVAILABLE");
        };
        let bindings = state.ai.models.binding_model.list(&user_id, &body.id).unwrap_or_default();
        let dir_ready = record
            .manifest
            .dirs
            .iter()
            .filter(|d| d.required)
            .all(|d| bindings.iter().any(|b| b.dir_key == d.key && !b.path.trim().is_empty()));
        if !dir_ready {
            return fail_response("APP_NO_DATA_DIR");
        }
    }
    match state.apps.set_enabled(&user_id, &body.id, body.enabled) {
        Ok(_) => {
            if !body.enabled {
                state.apps.processes.stop_user_app(&user_id, &body.id);
            }
            ok(json!({ "ok": true }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/apps/enable", &e),
    }
}

#[derive(Deserialize)]
pub struct AppOrderRequest {
    items: Vec<String>,
}

pub async fn apps_order(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppOrderRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    for (index, app_id) in body.items.iter().enumerate() {
        if let Err(e) = state
            .ai
            .models
            .pref_model
            .set_order(&user_id, app_id, (index as i64) * 10)
        {
            return crate::handlers::response::internal_error_response("/api/ai/apps/order", &e);
        }
    }
    ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
pub struct LauncherLayoutGetRequest {
    #[serde(default)]
    platform: String,
}

#[derive(Deserialize)]
pub struct LauncherLayoutRequest {
    #[serde(default)]
    platform: String,
    layout: String,
}

fn normalize_launcher_platform(platform: &str) -> Option<&'static str> {
    match platform {
        "" | "pc" => Some("pc"),
        "mobile" => Some("mobile"),
        _ => None,
    }
}

pub async fn launcher_get(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherLayoutGetRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let Some(platform) = normalize_launcher_platform(&body.platform) else {
        return fail_response("INVALID_PLATFORM");
    };
    match state.ai.models.launcher_model.get(&user_id, platform) {
        Ok(layout) => ok(json!({ "layout": layout.unwrap_or_default() })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/get", &e),
    }
}

pub async fn launcher_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherLayoutRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let Some(platform) = normalize_launcher_platform(&body.platform) else {
        return fail_response("INVALID_PLATFORM");
    };
    if body.layout.len() > 65536 {
        return fail_response("LAYOUT_TOO_LARGE");
    }
    match state.ai.models.launcher_model.save(&user_id, platform, &body.layout) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/save", &e),
    }
}

pub async fn launcher_widgets(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let prefs = state.ai.models.pref_model.list(&user_id).unwrap_or_default();
    let records = registry::scan();
    let mut items = Vec::new();
    for record in records {
        if record.manifest.widgets.is_empty() || state.apps.status_of(&record.app_id) != "active" {
            continue;
        }
        if !prefs.iter().any(|p| p.app_id == record.app_id && p.enabled) {
            continue;
        }
        let bindings = state.ai.models.binding_model.list(&user_id, &record.app_id).unwrap_or_default();
        let dir_ready = record
            .manifest
            .dirs
            .iter()
            .filter(|d| d.required)
            .all(|d| bindings.iter().any(|b| b.dir_key == d.key && !b.path.trim().is_empty()));
        if !dir_ready {
            continue;
        }
        let icon_url = app_icon_data_url(&record);
        for widget in &record.manifest.widgets {
            items.push(json!({
                "id": format!("{}:{}", record.app_id, widget.id),
                "appId": record.app_id,
                "widgetId": widget.id,
                "name": widget.name,
                "description": widget.description,
                "appName": record.manifest.name,
                "iconUrl": icon_url,
                "entryUrl": format!("/api/apps/{}/widget/{}", record.app_id, widget.id),
                "settingsUrl": if widget.settings.is_empty() { None } else { Some(format!("/api/apps/{}/widget/{}/settings", record.app_id, widget.id)) },
                "width": widget.width,
                "height": widget.height,
                "minWidth": widget.min_width(),
                "minHeight": widget.min_height(),
                "maxWidth": widget.max_width(),
                "maxHeight": widget.max_height(),
                "actions": widget.actions,
            }));
        }
    }
    ok(json!({ "items": items }))
}

#[derive(Deserialize)]
pub struct LauncherSettingsRequest {
    #[serde(default)]
    open_mode: String,
    #[serde(default)]
    appearance: String,
}

pub async fn launcher_settings_get(
    http_req: HttpRequest,
    state: web::Data<AppState>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.launcher_model.get_desktop_settings(&user_id) {
        Ok((open_mode, appearance)) => ok(json!({ "openMode": open_mode, "appearance": appearance })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/settings/get", &e),
    }
}

pub async fn launcher_settings_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherSettingsRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if !matches!(body.open_mode.as_str(), "double" | "single") {
        return fail_response("INVALID_SETTINGS");
    }
    if !matches!(body.appearance.as_str(), "windows" | "mac") {
        return fail_response("INVALID_SETTINGS");
    }
    match state.ai.models.launcher_model.save_desktop_settings(&user_id, &body.open_mode, &body.appearance) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/settings/save", &e),
    }
}

#[derive(Deserialize)]
pub struct LauncherBackgroundRequest {
    #[serde(default)]
    image: String,
}

fn is_valid_background_image(value: &str) -> bool {
    let Some((prefix, data)) = value.split_once(',') else {
        return false;
    };
    let prefix_ok = matches!(
        prefix,
        "data:image/png;base64"
            | "data:image/jpeg;base64"
            | "data:image/jpg;base64"
            | "data:image/webp;base64"
            | "data:image/gif;base64"
    );
    prefix_ok
        && !data.is_empty()
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

pub async fn launcher_background_get(
    http_req: HttpRequest,
    state: web::Data<AppState>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.launcher_model.get_background(&user_id) {
        Ok((image, images)) => ok(json!({ "image": image, "images": images })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/background/get", &e),
    }
}

pub async fn launcher_background_upload(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherBackgroundRequest>,
) -> HttpResponse {
    if let Err(resp) = get_current_user_id(&http_req, &state) {
        return resp;
    }
    let image = body.image.trim();
    if image.len() > 2_000_000 {
        return fail_response("BACKGROUND_TOO_LARGE");
    }
    if !is_valid_background_image(image) {
        return fail_response("INVALID_BACKGROUND_IMAGE");
    }
    match state.ai.models.launcher_model.add_background(image) {
        Ok(images) => ok(json!({ "images": images })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/background/upload", &e),
    }
}

pub async fn launcher_background_delete(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherBackgroundRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let image = body.image.trim();
    if image.len() > 2_000_000 {
        return fail_response("BACKGROUND_TOO_LARGE");
    }
    if image.is_empty() {
        return fail_response("INVALID_BACKGROUND_IMAGE");
    }
    match state.ai.models.launcher_model.remove_background(&user_id, image) {
        Ok((image, images)) => ok(json!({ "image": image, "images": images })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/background/delete", &e),
    }
}

pub async fn launcher_background_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherBackgroundRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let image = body.image.trim();
    if image.len() > 2_000_000 {
        return fail_response("BACKGROUND_TOO_LARGE");
    }
    if !image.is_empty() && !is_valid_background_image(image) {
        return fail_response("INVALID_BACKGROUND_IMAGE");
    }
    if !image.is_empty() {
        match state.ai.models.launcher_model.background_exists(image) {
            Ok(true) => {}
            Ok(false) => return fail_response("INVALID_BACKGROUND_IMAGE"),
            Err(e) => return crate::handlers::response::internal_error_response("/api/ai/launcher/background/save", &e),
        }
    }
    match state.ai.models.launcher_model.save_background(&user_id, image) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/background/save", &e),
    }
}

#[derive(Deserialize)]
pub struct LauncherIconRequest {
    #[serde(default)]
    icon: String,
}

#[derive(Deserialize)]
pub struct LauncherIconSaveRequest {
    #[serde(default, alias = "appKey")]
    app_key: String,
    #[serde(default)]
    icon: String,
}

fn canonical_launcher_icon(value: &str) -> Result<String, &'static str> {
    let raw = value.trim();
    if raw.is_empty() {
        return Err("APP_ICON_INVALID");
    }
    if let Some(payload) = raw.strip_prefix("data:image/svg+xml;base64,") {
        if payload.len() > manifest::MAX_SVG_ICON_BYTES * 4 / 3 + 8 {
            return Err("APP_ICON_TOO_LARGE");
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload.trim())
            .map_err(|_| "APP_ICON_INVALID")?;
        if bytes.is_empty() {
            return Err("APP_ICON_INVALID");
        }
        if bytes.len() > manifest::MAX_SVG_ICON_BYTES {
            return Err("APP_ICON_TOO_LARGE");
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| "APP_ICON_INVALID")?;
        if !svg_safe(text) {
            return Err("APP_ICON_INVALID");
        }
        return Ok(format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        ));
    }
    let (ext, bytes) = decode_image_icon(raw)?;
    let mime = icon_mime_for_ext(ext).unwrap_or("application/octet-stream");
    Ok(format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

fn valid_launcher_icon_key(key: &str) -> bool {
    let Some(rest) = key.strip_prefix("app:").or_else(|| key.strip_prefix("sys:")) else {
        return false;
    };
    !rest.is_empty()
        && key.len() <= 128
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub async fn launcher_icons_get(
    http_req: HttpRequest,
    state: web::Data<AppState>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.launcher_model.get_icons(&user_id) {
        Ok((icons, overrides)) => ok(json!({ "icons": icons, "overrides": overrides })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/icons/get", &e),
    }
}

pub async fn launcher_icons_upload(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherIconRequest>,
) -> HttpResponse {
    if let Err(resp) = get_current_user_id(&http_req, &state) {
        return resp;
    }
    let icon = match canonical_launcher_icon(&body.icon) {
        Ok(icon) => icon,
        Err(code) => return fail_response(code),
    };
    match state.ai.models.launcher_model.add_icon(&icon) {
        Ok(icons) => ok(json!({ "icons": icons })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/icons/upload", &e),
    }
}

pub async fn launcher_icons_delete(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherIconRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let icon = body.icon.trim();
    if icon.is_empty() {
        return fail_response("APP_ICON_INVALID");
    }
    if icon.len() > 1_000_000 {
        return fail_response("APP_ICON_TOO_LARGE");
    }
    match state.ai.models.launcher_model.remove_icon(&user_id, icon) {
        Ok((icons, overrides)) => ok(json!({ "icons": icons, "overrides": overrides })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/icons/delete", &e),
    }
}

pub async fn launcher_icons_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LauncherIconSaveRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let app_key = body.app_key.trim();
    if !valid_launcher_icon_key(app_key) {
        return fail_response("APP_KEY_INVALID");
    }
    let icon = body.icon.trim();
    if !icon.is_empty() {
        if icon.len() > 1_000_000 {
            return fail_response("APP_ICON_TOO_LARGE");
        }
        match state.ai.models.launcher_model.icon_exists(icon) {
            Ok(true) => {}
            Ok(false) => return fail_response("APP_ICON_NOT_FOUND"),
            Err(e) => return crate::handlers::response::internal_error_response("/api/ai/launcher/icons/save", &e),
        }
    }
    match state.ai.models.launcher_model.save_icon(&user_id, app_key, icon) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/launcher/icons/save", &e),
    }
}

#[derive(Deserialize)]
pub struct AppIdRequest {
    #[serde(alias = "appId")]
    id: String,
}

pub async fn app_bindings_get(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.id) {
        Some(r) => r,
        None => return fail_response("APP_NOT_FOUND"),
    };
    let bindings = state.ai.models.binding_model.list(&user_id, &body.id).unwrap_or_default();
    let selected_programs = state.apps.program_bindings_for(&user_id, &body.id);
    let detected_programs = state.apps.detected_programs(&user_id, &body.id);
    ok(json!({
        "appId": record.app_id,
        "name": record.manifest.name,
        "description": record.manifest.description,
        "dirs": record.manifest.dirs.iter().map(|d| json!({ "key": d.key, "purpose": d.name, "required": d.required })).collect::<Vec<_>>(),
        "programs": record.manifest.programs.iter().map(|p| json!({
            "key": p.key,
            "purpose": p.name,
            "command": p.command,
            "required": p.required,
            "path": selected_programs.get(&p.key).cloned().unwrap_or_default(),
            "detected": detected_programs.get(&p.key).map(|v| v.to_string_lossy().to_string()).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "bindings": bindings.iter().map(|b| json!({ "dirKey": b.dir_key, "path": b.path })).collect::<Vec<_>>(),
        "root": state.ai.models.user_model.get_user_full(&user_id).ok().flatten().and_then(|u| u.root_path),
    }))
}

#[derive(Deserialize)]
pub struct BindingInput {
    dir_key: String,
    path: String,
}

#[derive(Deserialize)]
pub struct ProgramInput {
    program_key: String,
    path: String,
}

#[derive(Deserialize)]
pub struct BindingsSaveRequest {
    id: String,
    #[serde(default)]
    bindings: Vec<BindingInput>,
    #[serde(default)]
    programs: Vec<ProgramInput>,
}

pub async fn app_bindings_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<BindingsSaveRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.id) {
        Some(r) => r,
        None => return fail_response("APP_NOT_FOUND"),
    };
    let root = match state.ai.models.user_model.get_user_full(&user_id).ok().flatten().and_then(|u| u.root_path) {
        Some(r) => r,
        None => return fail_response("NO_ROOT_PATH"),
    };
    for binding in &body.bindings {
        if !record.manifest.dirs.iter().any(|d| d.key == binding.dir_key) {
            return fail_response("PARAM_INVALID");
        }
        let norm = match AccessScope::normalize_rel(&binding.path) {
            Ok(v) => v,
            Err(code) => return fail_response(&code),
        };
        let is_root = binding.path.trim() == "/";
        if !is_root && (norm.is_empty() || !PathBuf::from(&root).join(&norm).is_dir()) {
            return fail_response("PATH_NOT_FOUND");
        }
        if is_root && !PathBuf::from(&root).is_dir() {
            return fail_response("PATH_NOT_FOUND");
        }
        let stored = if is_root { "/".to_string() } else { norm };
        if let Err(e) = state
            .ai
            .models
            .binding_model
            .upsert(&user_id, &body.id, &binding.dir_key, &stored)
        {
            return crate::handlers::response::internal_error_response("/api/ai/apps/bindings/save", &e);
        }
    }
    let keys: Vec<String> = body.bindings.iter().map(|b| b.dir_key.clone()).collect();
    let _ = state
        .ai
        .models
        .binding_model
        .delete_keys_not_in(&user_id, &body.id, &keys);
    for program in &body.programs {
        if !record.manifest.programs.iter().any(|d| d.key == program.program_key) {
            return fail_response("PARAM_INVALID");
        }
        let path = program.path.trim();
        if path.is_empty() {
            if let Err(e) = state
                .ai
                .models
                .program_binding_model
                .delete(&user_id, &body.id, &program.program_key)
            {
                return crate::handlers::response::internal_error_response(
                    "/api/ai/apps/bindings/save",
                    &e,
                );
            }
            continue;
        }
        let canonical = match crate::apps::programs::canonical_program_path(path) {
            Ok(path) => path,
            Err(code) => return fail_response(&code),
        };
        if let Err(e) = state.ai.models.program_binding_model.upsert(
            &user_id,
            &body.id,
            &program.program_key,
            &canonical.to_string_lossy(),
        ) {
            return crate::handlers::response::internal_error_response(
                "/api/ai/apps/bindings/save",
                &e,
            );
        }
    }
    let program_keys: Vec<String> = body
        .programs
        .iter()
        .map(|p| p.program_key.clone())
        .collect();
    let _ = state
        .ai
        .models
        .program_binding_model
        .delete_keys_not_in(&user_id, &body.id, &program_keys);
    ok(json!({ "ok": true }))
}

pub async fn runner_info(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.id) {
        Some(r) => r,
        None => return fail_response("APP_NOT_FOUND"),
    };
    if state.apps.status_of(&record.app_id) != "active" {
        return fail_response("APP_NOT_AVAILABLE");
    }
    let bindings = state.ai.models.binding_model.list(&user_id, &record.app_id).unwrap_or_default();
    let dir_ready = record
        .manifest
        .dirs
        .iter()
        .filter(|d| d.required)
        .all(|d| bindings.iter().any(|b| b.dir_key == d.key && !b.path.trim().is_empty()));
    if !dir_ready {
        return fail_response("APP_NO_DATA_DIR");
    }
    let program_ready = record.manifest.programs.iter().filter(|p| p.required).all(|p| {
        state
            .apps
            .resolve_app_program(&user_id, &record.app_id, &p.key)
            .is_ok()
    });
    if !program_ready {
        return fail_response("APP_NO_PROGRAM");
    }
    let tunnels: Vec<Value> = record
        .manifest
        .tunnels
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "type": t.r#type,
                "online": state.apps.tunnels.is_online(&record.app_id, &t.name, false),
            })
        })
        .collect();
    let tunnel_ready = !record.manifest.tunnels.iter().any(|t| !state.apps.tunnels.is_online(&record.app_id, &t.name, false));
    let entry_url = if record.manifest.form == "static" {
        Value::String(pages::page_url_for(&record))
    } else {
        match record.manifest.tunnels.iter().find(|t| t.r#type == "http") {
            Some(t) => Value::String(format!("/api/apps/{}/tunnel/{}/", record.app_id, t.name)),
            None => Value::Null,
        }
    };
    ok(json!({
        "id": record.app_id,
        "name": record.manifest.name,
        "form": record.manifest.form,
        "renderMode": if record.manifest.render_mode() == "full" { "fullscreen" } else { "embedded" },
        "version": record.effective_version(),
        "pageUrl": if record.manifest.form == "static" { json!(pages::page_url_for(&record)) } else { Value::Null },
        "entryUrl": entry_url,
        "tunnels": tunnels,
        "tunnelReady": tunnel_ready,
        "enabled": state.ai.models.pref_model.list(&user_id).unwrap_or_default().iter().any(|p| p.app_id == record.app_id && p.enabled),
    }))
}

// ---------- 应用（管理员） ----------

#[derive(Deserialize)]
pub struct AppIconRequest {
    id: String,
    #[serde(default)]
    svg: String,
    #[serde(default)]
    image: String,
}

pub async fn admin_app_icon(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIconRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if !registry::valid_app_id(&body.id) {
        return fail_response("APP_NOT_FOUND");
    }
    let record = match registry::load(&body.id) {
        Some(record) => record,
        None => return fail_response("APP_NOT_FOUND"),
    };
    if record.is_builtin() {
        return fail_response("APP_ICON_BUILTIN");
    }
    let (ext, bytes, data_url) = if !body.svg.trim().is_empty() {
        let svg = body.svg.trim();
        if svg.len() > manifest::MAX_SVG_ICON_BYTES {
            return fail_response("APP_ICON_TOO_LARGE");
        }
        if !svg_safe(svg) {
            return fail_response("APP_ICON_INVALID");
        }
        let bytes = svg.as_bytes().to_vec();
        let url = format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        );
        ("svg", bytes, url)
    } else if !body.image.trim().is_empty() {
        match decode_image_icon(&body.image) {
            Ok((ext, bytes)) => {
                let mime = icon_mime_for_ext(ext).unwrap_or("application/octet-stream");
                let url = format!(
                    "data:{};base64,{}",
                    mime,
                    base64::engine::general_purpose::STANDARD.encode(&bytes)
                );
                (ext, bytes, url)
            }
            Err(code) => return fail_response(code),
        }
    } else {
        return fail_response("APP_ICON_INVALID");
    };

    let icon_dir = if record.pending.is_some() {
        record.pending_dir()
    } else {
        record.dir.clone()
    };
    let assets = icon_dir.join("assets");
    if let Err(e) = std::fs::create_dir_all(&assets) {
        return crate::handlers::response::internal_error_response(
            "/api/ai/admin/apps/icon",
            &format!("create assets dir failed: {}", e),
        );
    }
    let icon_file = format!("icon.{}", ext);
    if let Err(e) = std::fs::write(assets.join(&icon_file), &bytes) {
        return crate::handlers::response::internal_error_response(
            "/api/ai/admin/apps/icon",
            &format!("write icon failed: {}", e),
        );
    }

    let manifest_path = icon_dir.join("app.json");
    let mut manifest: Value = match std::fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
    {
        Some(value) => value,
        None => {
            return crate::handlers::response::internal_error_response(
                "/api/ai/admin/apps/icon",
                "read app.json failed",
            )
        }
    };
    if let Some(obj) = manifest.as_object_mut() {
        obj.insert("icon".to_string(), json!(format!("assets/{}", icon_file)));
    }
    let text = match serde_json::to_string_pretty(&manifest) {
        Ok(text) => text,
        Err(e) => {
            return crate::handlers::response::internal_error_response(
                "/api/ai/admin/apps/icon",
                &format!("serialize app.json failed: {}", e),
            )
        }
    };
    if let Err(e) = std::fs::write(&manifest_path, text) {
        return crate::handlers::response::internal_error_response(
            "/api/ai/admin/apps/icon",
            &format!("write app.json failed: {}", e),
        );
    }

    ok(json!({ "iconUrl": data_url }))
}

pub async fn admin_apps_list(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let records = registry::scan();
    let items: Vec<Value> = records
        .iter()
        .map(|record| {
            let status = state.apps.status_of(&record.app_id);
            let status = if status == "active" || status == "offline" { status } else { "pending".to_string() };
            let dev = state.ai.models.dev_session_model.get(&record.app_id).ok().flatten();
            let dev_package = dev
                .as_ref()
                .and_then(|session| crate::handlers::apps::dev_package(&record.app_id, &session.target).ok());
            let dev_available = dev
                .as_ref()
                .map(|_| state.ai.models.dev_session_model.is_available(&record.app_id).unwrap_or(false))
                .unwrap_or(false);
            let status = if dev.is_some() && status != "active" { "dev".to_string() } else { status };
            let update_pending = record
                .pending
                .as_ref()
                .map(|(meta, manifest)| {
                    let next = if manifest.version.is_empty() { meta.version.clone() } else { manifest.version.clone() };
                    next != record.effective_version()
                })
                .unwrap_or(false);
            json!({
                "id": record.app_id,
                "name": record.manifest.name,
                "description": record.manifest.description,
                "version": record.effective_version(),
                "icon": record.manifest.icon,
                "iconUrl": app_icon_data_url(record),
                "pendingIconUrl": pending_icon_data_url(record),
                "form": record.manifest.form,
                "render": record.manifest.render_mode(),
                "renderMode": if record.manifest.render_mode() == "full" { "fullscreen" } else { "embedded" },
                "status": status,
                "updatePending": update_pending,
                "pendingVersion": record.pending.as_ref().map(|(m, mm)| if mm.version.is_empty() { m.version.clone() } else { mm.version.clone() }),
                "pendingSummary": record.pending.as_ref().map(|(_, mm)| mm.description.clone()),
                "pendingTime": record.pending.as_ref().map(|(m, _)| format_time(if m.submitted_at.is_empty() { None } else { Some(m.submitted_at.clone()) })),
                "builtin": record.is_builtin(),
                "source": app_source_name(record),
                "clientName": record.meta.client_name,
                "submittedAt": format_time(if record.meta.submitted_at.is_empty() { None } else { Some(record.meta.submitted_at.clone()) }),
                "dirs": record.manifest.dirs.iter().map(|d| json!({ "key": d.key, "purpose": d.name })).collect::<Vec<_>>(),
                "permissions": {
                    "notify": record.manifest.permissions.notify,
                    "udp": record.manifest.permissions.udp,
                    "process": record.manifest.permissions.process,
                },
                "pendingPermissions": record.pending.as_ref().map(|(_, m)| json!({
                    "notify": m.permissions.notify,
                    "udp": m.permissions.udp,
                    "process": m.permissions.process,
                })),
                "devPermissions": dev_package.as_ref().map(|p| json!({
                    "notify": p.record.manifest.permissions.notify,
                    "udp": p.record.manifest.permissions.udp,
                    "process": p.record.manifest.permissions.process,
                })),
                "tunnels": record.manifest.tunnels.iter().map(|t| json!({ "name": t.name, "type": t.r#type, "online": state.apps.tunnels.is_online(&record.app_id, &t.name, false) })).collect::<Vec<_>>(),
                "channelOnline": tunnel_online(&state, &record.app_id),
                "accent": accent_of(&record.app_id),
                "formKind": record.manifest.form,
                "devActive": dev.is_some(),
                "devRunning": dev.as_ref().map(|s| s.running).unwrap_or(false) && dev_available,
                "devAvailable": dev_available,
                "devName": dev_package.as_ref().map(|p| p.record.manifest.name.clone()),
                "devRenderMode": dev_package.as_ref().map(|p| if p.record.manifest.render_mode() == "full" { "fullscreen" } else { "embedded" }),
                "devTarget": dev.as_ref().map(|s| s.target.clone()),
                "devLastAccess": dev.as_ref().map(|s| s.last_access_at.clone()),
                "devTtlMinutes": dev.as_ref().map(|s| s.ttl_minutes),
                "devPreviewUrl": dev.as_ref().map(|_| format!("/ai/dev/{}", record.app_id)),
            })
        })
        .collect();
    ok(json!({ "items": items }))
}

fn refresh_states(state: &AppState) {
    let alive: Vec<String> = registry::scan().into_iter().map(|r| r.app_id).collect();
    let _ = state.ai.models.app_state_model.delete_orphans(&alive);
}

pub async fn admin_dev_open(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let session = match state.ai.models.dev_session_model.get(&body.id).ok().flatten() {
        Some(s) => s,
        None => return fail_response("DEV_SESSION_NOT_FOUND"),
    };
    if crate::handlers::apps::dev_package(&body.id, &session.target).is_err() {
        return fail_response("DEV_PACKAGE_NOT_FOUND");
    }
    if state.ai.models.dev_session_model.set_running(&body.id, true).is_err() {
        return crate::handlers::response::internal_error_response("/api/ai/admin/apps/dev_open", "failed");
    }
    if let Err(code) = crate::handlers::apps::start_dev_runtime(&state, &session.owner_user_id, &body.id) {
        let _ = state.ai.models.dev_session_model.set_running(&body.id, false);
        return fail_response(&code);
    }
    let _ = state.ai.models.dev_session_model.touch(&body.id);
    let _ = state.ai.models.dev_data_model.touch(&body.id);
    ok(json!({ "running": true }))
}

pub async fn admin_dev_close(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if state.ai.models.dev_session_model.get(&body.id).ok().flatten().is_none() {
        return fail_response("DEV_SESSION_NOT_FOUND");
    }
    if state.ai.models.dev_session_model.set_running(&body.id, false).is_err() {
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/dev_close", "failed");
    }
    if let Some(session) = state.ai.models.dev_session_model.get(&body.id).ok().flatten() {
        state.apps.stop_dev_runtime(&body.id, &session.owner_user_id);
    }
    ok(json!({ "ok": true }))
}

pub async fn admin_dev_destroy(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let session = match state.ai.models.dev_session_model.get(&body.id).ok().flatten() {
        Some(s) => s,
        None => return fail_response("DEV_SESSION_NOT_FOUND"),
    };
    if let Err(code) = crate::handlers::apps::destroy_dev_package(&state, &body.id, &session.target) {
        return fail_response(&code);
    }
    state.apps.stop_dev_runtime(&body.id, &session.owner_user_id);
    crate::handlers::apps::remove_dev_data(&body.id);
    let _ = state.ai.models.dev_data_model.delete(&body.id);
    let _ = state.ai.models.dev_session_model.delete(&body.id);
    ok(json!({ "ok": true }))
}

pub async fn admin_publish(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.id) {
        Some(r) => r,
        None => return fail_response("APP_NOT_FOUND"),
    };
    if let Err(e) = state.ai.models.app_state_model.upsert(&record.app_id, "active") {
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/publish", &e);
    }
    let _ = state.ai.models.dev_session_model.delete(&record.app_id);
    state.apps.stop_all_dev_runtime_for(&record.app_id);
    refresh_states(&state);
    let users = state.ai.models.pref_model.list_by_app_users(&record.app_id).unwrap_or_default();
    for user_id in &users {
        let _ = state.apps.ensure_background(&record.app_id, user_id);
        state.apps.run_lifecycle(&record.app_id, user_id, "start");
    }
    ok(json!({ "ok": true }))
}

pub async fn admin_unpublish(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if registry::load(&body.id).is_none() {
        return fail_response("APP_NOT_FOUND");
    }
    if let Err(e) = state.ai.models.app_state_model.upsert(&body.id, "offline") {
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/unpublish", &e);
    }
    state.apps.rooms.drop_app(&body.id);
    state.apps.processes.stop_app(&body.id);
    let users = match state.ai.models.pref_model.list_by_app_users(&body.id) {
        Ok(users) => users,
        Err(_) => Vec::new(),
    };
    for user_id in users {
        state.apps.stop_background(&body.id, &user_id);
        state.apps.run_lifecycle(&body.id, &user_id, "stop");
    }
    ok(json!({ "ok": true }))
}

pub async fn admin_delete(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if registry::is_builtin_id(&body.id) {
        return fail_response("BUILTIN_APP_PROTECTED");
    }
    if let Some(dir) = registry::app_dir_of(&body.id) {
        if dir.starts_with(registry::builtin_root()) {
            return fail_response("BUILTIN_APP_PROTECTED");
        }
        state.apps.rooms.drop_app(&body.id);
        state.apps.tunnels.drop_app(&body.id);
        state.apps.processes.stop_app(&body.id);
        let users = state.ai.models.pref_model.list_by_app_users(&body.id).unwrap_or_default();
        for user_id in &users {
            state.apps.stop_background(&body.id, user_id);
            state.apps.run_lifecycle(&body.id, user_id, "stop");
        }
        state.apps.stop_all_background_for(&body.id);
        if let Err(e) = registry::remove_app_files(&dir) {
            return crate::handlers::response::internal_error_response("/api/ai/apps/admin/delete", &e);
        }
    }
    let _ = state.ai.models.app_state_model.delete(&body.id);
    let _ = state.ai.models.binding_model.delete_by_app(&body.id);
    let _ = state.ai.models.program_binding_model.delete_by_app(&body.id);
    state.apps.stop_all_dev_runtime_for(&body.id);
    crate::handlers::apps::remove_dev_data(&body.id);
    let _ = state.ai.models.dev_data_model.delete(&body.id);
    let _ = state.ai.models.dev_session_model.delete(&body.id);
    let _ = state.ai.models.pref_model.delete_by_app(&body.id);
    let _ = state.ai.models.app_log_model.delete_by_app(&body.id);
    ok(json!({ "ok": true }))
}

pub async fn admin_accept_update(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.id) {
        Some(r) => r,
        None => return fail_response("APP_NOT_FOUND"),
    };
    if record.is_builtin() {
        return fail_response("BUILTIN_APP_PROTECTED");
    }
    let pending_dir = record.pending_dir();
    if !pending_dir.is_dir() {
        return fail_response("UPDATE_NOT_FOUND");
    }
    if let Err(e) = registry::backup_current(&record.dir) {
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/accept_update", &e);
    }
    if let Err(e) = registry::clear_dir(&record.dir, &["pending", "backup"]) {
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/accept_update", &e);
    }
    if let Err(e) = registry::copy_package(&pending_dir, &record.dir) {
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/accept_update", &e);
    }
    let mut pending_meta = record.pending.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    pending_meta.revision = record.revision().saturating_add(1);
    let _ = registry::write_meta(&record.dir, &pending_meta);
    let _ = std::fs::remove_dir_all(&pending_dir);
    let _ = state.ai.models.dev_session_model.delete(&record.app_id);
    state.apps.stop_all_dev_runtime_for(&record.app_id);

    let users = state.ai.models.pref_model.list_by_app_users(&record.app_id).unwrap_or_default();
    for user_id in &users {
        state.apps.stop_background(&record.app_id, user_id);
        let _ = state.apps.ensure_background(&record.app_id, user_id);
        state.apps.run_lifecycle(&record.app_id, user_id, "start");
    }
    ok(json!({ "ok": true }))
}

pub async fn admin_reject_update(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.id) {
        Some(r) => r,
        None => return fail_response("APP_NOT_FOUND"),
    };
    let pending_dir = record.pending_dir();
    if pending_dir.is_dir() {
        if let Err(e) = std::fs::remove_dir_all(&pending_dir) {
            return crate::handlers::response::internal_error_response("/api/ai/apps/admin/reject_update", &e.to_string());
        }
    }
    let _ = state.ai.models.dev_session_model.delete(&record.app_id);
    state.apps.stop_all_dev_runtime_for(&record.app_id);
    ok(json!({ "ok": true }))
}

fn zip_package(app_dir: &std::path::Path, output: &mut Vec<u8>) -> Result<(), String> {
    use std::io::Write;
    use zip::write::FileOptions;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(output));
    let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (rel, path) in registry::package_entries(app_dir) {
        let data = std::fs::read(&path).map_err(|e| e.to_string())?;
        writer.start_file(rel, options).map_err(|e| e.to_string())?;
        writer.write_all(&data).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn zip_apps(records: &[registry::AppRecord], output: &mut Vec<u8>) -> Result<(), String> {
    use std::io::Write;
    use zip::write::FileOptions;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(output));
    let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for record in records {
        for (rel, path) in registry::package_entries(&record.dir) {
            let data = std::fs::read(&path).map_err(|e| e.to_string())?;
            let name = format!("{}/{}", record.app_id, rel);
            writer.start_file(name, options).map_err(|e| e.to_string())?;
            writer.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Deserialize)]
pub struct ExportRequest {
    #[serde(default)]
    id: Option<String>,
}

pub async fn admin_export(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<ExportRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let mut buffer: Vec<u8> = Vec::new();
    match &body.id {
        Some(id) if !id.is_empty() => {
            let record = match registry::load(id) {
                Some(r) => r,
                None => return fail_response("APP_NOT_FOUND"),
            };
            if record.is_builtin() {
                return fail_response("BUILTIN_APP_PROTECTED");
            }
            let mut meta = record.meta.clone();
            meta.app_id = record.app_id.clone();
            let _ = registry::write_meta(&record.dir, &meta);
            if let Err(e) = zip_package(&record.dir, &mut buffer) {
                return crate::handlers::response::internal_error_response("/api/ai/apps/admin/export", &e);
            }
            HttpResponse::Ok()
                .content_type("application/zip")
                .insert_header(("Content-Disposition", format!("attachment; filename=\"{}.zip\"", record.app_id)))
                .body(buffer)
        }
        _ => {
            if let Err(e) = zip_package(&registry::apps_root(), &mut buffer) {
                return crate::handlers::response::internal_error_response("/api/ai/apps/admin/export", &e);
            }
            HttpResponse::Ok()
                .content_type("application/zip")
                .insert_header(("Content-Disposition", "attachment; filename=\"apps.zip\""))
                .body(buffer)
        }
    }
}

pub async fn admin_import(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    mut payload: actix_multipart::Multipart,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    use futures_util::StreamExt;
    let staging = registry::work_root().join(".bf-tmp").join(uuid::Uuid::new_v4().to_string());
    if std::fs::create_dir_all(&staging).is_err() {
        return fail_response("IMPORT_FAILED");
    }
    let zip_path = staging.join("package.zip");
    let mut written = false;
    while let Some(field) = payload.next().await {
        let mut field = match field {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return fail_response("IMPORT_FAILED");
            }
        };
        let filename = field
            .content_disposition()
            .get_filename()
            .map(|v| v.to_string())
            .unwrap_or_default();
        let mut file = match std::fs::File::create(&zip_path) {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return fail_response("IMPORT_FAILED");
            }
        };
        use std::io::Write;
        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(bytes) => {
                    if !filename.is_empty() || written {
                        if file.write_all(&bytes).is_err() {
                            return fail_response("IMPORT_FAILED");
                        }
                    }
                }
                Err(_) => {
                    let _ = std::fs::remove_dir_all(&staging);
                    return fail_response("IMPORT_FAILED");
                }
            }
        }
        written = true;
        break;
    }
    if !written {
        let _ = std::fs::remove_dir_all(&staging);
        return fail_response("NO_FILE_UPLOADED");
    }

    let extract_dir = staging.join("extract");
    if let Err(code) = registry::extract_zip(&zip_path, &extract_dir).map(|_| ()).map_err(|e| {
        if e == "PACKAGE_TOO_LARGE" { "PACKAGE_TOO_LARGE".to_string() } else { "IMPORT_FAILED".to_string() }
    }) {
        let _ = std::fs::remove_dir_all(&staging);
        return fail_response(&code);
    }

    let package_root = find_package_root(&extract_dir);
    let manifest = match package_root
        .join("app.json")
        .exists()
        .then(|| std::fs::read_to_string(package_root.join("app.json")).ok())
        .flatten()
        .and_then(|text| serde_json::from_str::<crate::apps::manifest::Manifest>(&text).ok())
    {
        Some(m) => m,
        None => {
            let _ = std::fs::remove_dir_all(&staging);
            return fail_response("IMPORT_FAILED");
        }
    };
    let errors = manifest.validate(&package_root);
    if !errors.is_empty() {
        let _ = std::fs::remove_dir_all(&staging);
        return ok(json!({ "errors": errors }));
    }

    let meta = std::fs::read_to_string(package_root.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<registry::AppMeta>(&t).ok());
    let app_id = meta
        .as_ref()
        .map(|m| m.app_id.clone())
        .filter(|v| registry::valid_app_id(v))
        .or_else(|| {
            if registry::valid_app_id(&package_root.file_name().unwrap_or_default().to_string_lossy()) {
                Some(package_root.file_name().unwrap_or_default().to_string_lossy().to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| format!("app-{}", uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect::<String>()));

    let target = registry::apps_root().join(&app_id);
    if target.is_dir() {
        let _ = std::fs::remove_dir_all(&staging);
        return fail_response("APP_ID_TAKEN");
    }
    if let Err(e) = registry::copy_package(&package_root, &target) {
        let _ = std::fs::remove_dir_all(&staging);
        return crate::handlers::response::internal_error_response("/api/ai/apps/admin/import", &e);
    }
    let mut new_meta = meta.unwrap_or_default();
    new_meta.app_id = app_id.clone();
    if new_meta.revision == 0 {
        new_meta.revision = 1;
    }
    if new_meta.source.is_empty() {
        new_meta.source = registry::SOURCE_APP.to_string();
    }
    if new_meta.submitted_at.is_empty() {
        new_meta.submitted_at = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    let _ = registry::write_meta(&target, &new_meta);
    let _ = std::fs::remove_dir_all(&staging);

    ok(json!({ "id": app_id, "name": manifest.name }))
}

#[derive(Deserialize)]
pub struct BackupAllRequest {
    dir: String,
}

#[derive(Deserialize)]
pub struct BackupInspectRequest {
    path: String,
}

#[derive(Deserialize)]
pub struct RestoreAppsRequest {
    path: String,
    ids: Vec<String>,
    #[serde(default)]
    overwrite: bool,
}

fn selected_user_path(root: &str, relative: &str) -> Option<PathBuf> {
    let root_path = Path::new(root);
    let rel = relative.trim().trim_start_matches('/');
    if !rel.is_empty() && !is_safe_path(rel) {
        return None;
    }
    let path = if rel.is_empty() { root_path.to_path_buf() } else { root_path.join(rel) };
    if !is_path_under_root(&path, root_path) {
        return None;
    }
    Some(path)
}

fn temp_restore_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!("brookfile-app-restore-{}", uuid::Uuid::new_v4().simple()));
    let _ = std::fs::create_dir_all(&path);
    path
}

fn collect_package_roots(dir: &Path, depth: usize, roots: &mut Vec<PathBuf>) {
    if dir.join("app.json").is_file() {
        roots.push(dir.to_path_buf());
        return;
    }
    if depth >= 8 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "pending" || name == "backup" {
            continue;
        }
        collect_package_roots(&path, depth + 1, roots);
    }
}

fn package_app_id(dir: &Path) -> Option<String> {
    let meta = std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<registry::AppMeta>(&text).ok());
    meta.map(|m| m.app_id)
        .filter(|id| registry::valid_app_id(id))
        .or_else(|| {
            dir.file_name()
                .and_then(|name| name.to_str())
                .filter(|name| registry::valid_app_id(name))
                .map(|name| name.to_string())
        })
}

fn inspect_package_roots(roots: &[PathBuf]) -> Result<Vec<Value>, String> {
    let mut apps = Vec::new();
    for root in roots {
        let manifest = std::fs::read_to_string(root.join("app.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<crate::apps::manifest::Manifest>(&text).ok());
        let manifest = match manifest {
            Some(manifest) => manifest,
            None => continue,
        };
        let app_id = match package_app_id(root) {
            Some(id) => id,
            None => continue,
        };
        let exists = registry::load(&app_id).is_some();
        let builtin = registry::is_builtin_id(&app_id);
        apps.push(json!({
            "id": app_id,
            "name": manifest.name,
            "version": manifest.version,
            "builtin": builtin,
            "exists": exists,
        }));
    }
    apps.sort_by(|a, b| {
        let a = a.get("name").and_then(Value::as_str).unwrap_or("");
        let b = b.get("name").and_then(Value::as_str).unwrap_or("");
        a.cmp(b)
    });
    Ok(apps)
}

fn install_package_root(package_root: &Path, app_id: &str) -> Result<bool, String> {
    let manifest = std::fs::read_to_string(package_root.join("app.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<crate::apps::manifest::Manifest>(&text).ok())
        .ok_or_else(|| "INVALID_PACKAGE".to_string())?;
    let errors = manifest.validate(package_root);
    if !errors.is_empty() {
        return Err("INVALID_PACKAGE".to_string());
    }

    let target = registry::apps_root().join(app_id);
    let is_new = !target.is_dir();
    if !is_new {
        registry::backup_current(&target)?;
        registry::clear_dir(&target, &["backup", "pending"])?;
    }
    registry::copy_package(package_root, &target)?;

    let mut meta = std::fs::read_to_string(package_root.join("meta.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<registry::AppMeta>(&text).ok())
        .unwrap_or_default();
    meta.app_id = app_id.to_string();
    meta.source = registry::SOURCE_APP.to_string();
    meta.builtin = false;
    if meta.submitted_at.is_empty() {
        meta.submitted_at = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    registry::write_meta(&target, &meta)?;
    Ok(is_new)
}

pub async fn admin_backup_all(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<BackupAllRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let root = match get_user_root_path(&http_req, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let dir = match selected_user_path(&root, &body.dir) {
        Some(path) => path,
        None => return fail_response("INVALID_PATH"),
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return fail_response("BACKUP_FAILED");
    }
    let apps: Vec<_> = registry::scan().into_iter().filter(|record| !record.is_builtin()).collect();
    if apps.is_empty() {
        return fail_response("NO_APPS");
    }

    let mut buffer = Vec::new();
    if let Err(error) = zip_apps(&apps, &mut buffer) {
        return crate::handlers::response::internal_error_response("/api/ai/admin/apps/backup_all", &error);
    }

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = format!("apps-backup-{}.zip", stamp);
    let mut target = dir.join(&name);
    let mut index = 2;
    while target.exists() {
        name = format!("apps-backup-{}-{}.zip", stamp, index);
        target = dir.join(&name);
        index += 1;
    }
    if std::fs::write(&target, &buffer).is_err() {
        return fail_response("BACKUP_FAILED");
    }
    ok(json!({
        "file": name,
        "count": apps.len(),
        "size": buffer.len(),
    }))
}

pub async fn admin_backup_inspect(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<BackupInspectRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let root = match get_user_root_path(&http_req, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let path = match selected_user_path(&root, &body.path) {
        Some(path) => path,
        None => return fail_response("INVALID_PATH"),
    };
    if !path.is_file() || path.extension().and_then(|ext| ext.to_str()).map(|ext| !ext.eq_ignore_ascii_case("zip")).unwrap_or(true) {
        return fail_response("INVALID_PACKAGE");
    }

    let temp = temp_restore_dir();
    let result = (|| -> Result<Vec<Value>, String> {
        registry::extract_zip(&path, &temp)?;
        let mut roots = Vec::new();
        collect_package_roots(&temp, 0, &mut roots);
        inspect_package_roots(&roots)
    })();
    let _ = std::fs::remove_dir_all(&temp);
    match result {
        Ok(apps) if !apps.is_empty() => ok(json!({
            "file": path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            "apps": apps,
        })),
        Ok(_) => fail_response("NO_APPS"),
        Err(error) => fail_response(if error == "PACKAGE_TOO_LARGE" { "PACKAGE_TOO_LARGE" } else { "INVALID_PACKAGE" }),
    }
}

pub async fn admin_restore_apps(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<RestoreAppsRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let root = match get_user_root_path(&http_req, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let path = match selected_user_path(&root, &body.path) {
        Some(path) => path,
        None => return fail_response("INVALID_PATH"),
    };
    let ids: Vec<String> = body.ids.iter().cloned().filter(|id| registry::valid_app_id(id)).collect();
    if ids.is_empty() || ids.len() != body.ids.len() {
        return fail_response("INVALID_PARAMETER");
    }
    if !path.is_file() || path.extension().and_then(|ext| ext.to_str()).map(|ext| !ext.eq_ignore_ascii_case("zip")).unwrap_or(true) {
        return fail_response("INVALID_PACKAGE");
    }

    let temp = temp_restore_dir();
    let result = (|| -> Result<Vec<Value>, String> {
        registry::extract_zip(&path, &temp)?;
        let mut roots = Vec::new();
        collect_package_roots(&temp, 0, &mut roots);
        let mut by_id = std::collections::HashMap::new();
        for root in roots {
            if let Some(id) = package_app_id(&root) {
                by_id.insert(id, root);
            }
        }
        let mut restored = Vec::new();
        let mut pending = Vec::new();
        for id in ids {
            if registry::is_builtin_id(&id) {
                return Err("BUILTIN_APP_PROTECTED".to_string());
            }
            let package_root = by_id.get(&id).ok_or_else(|| "APP_NOT_FOUND".to_string())?;
            let target = registry::apps_root().join(&id);
            if target.is_dir() && !body.overwrite {
                return Err("APP_ID_TAKEN".to_string());
            }
            let is_new = install_package_root(package_root, &id)?;
            state.apps.stop_all_background_for(&id);
            restored.push(json!({ "id": id }));
            if is_new {
                pending.push(id);
            }
        }
        Ok(vec![
            json!({ "restored": restored, "pending": pending }),
        ])
    })();
    let _ = std::fs::remove_dir_all(&temp);
    match result {
        Ok(mut values) if !values.is_empty() => {
            refresh_states(&state);
            let value = values.remove(0);
            ok(value)
        }
        Ok(_) => fail_response("APP_NOT_FOUND"),
        Err(error) => fail_response(&error),
    }
}

fn find_package_root(root: &std::path::Path) -> PathBuf {
    if root.join("app.json").is_file() {
        return root.to_path_buf();
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        let dirs: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if dirs.len() == 1 && dirs[0].join("app.json").is_file() {
            return dirs[0].clone();
        }
    }
    root.to_path_buf()
}

// ---------- 日志 ----------

#[derive(Deserialize)]
pub struct LogsListRequest {
    id: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    keyword: String,
    #[serde(default)]
    page: i64,
    #[serde(default = "default_page_size")]
    page_size: i64,
}

fn default_page_size() -> i64 {
    20
}

pub async fn logs_list(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LogsListRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let page = body.page.max(1);
    let page_size = body.page_size.clamp(1, 100);
    let offset = (page - 1) * page_size;
    let rows = match state.ai.models.app_log_model.list(
        &body.id,
        Some(&user_id),
        if body.level.is_empty() { None } else { Some(body.level.as_str()) },
        if body.source.is_empty() { None } else { Some(body.source.as_str()) },
        if body.keyword.trim().is_empty() { None } else { Some(body.keyword.trim()) },
        page_size,
        offset,
    ) {
        Ok(rows) => rows,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/logs/list", &e),
    };
    let items: Vec<Value> = rows
        .into_iter()
        .map(|log| {
            let detail = log.detail.and_then(|d| serde_json::from_str::<Value>(&d).ok());
            json!({
                "id": log.id,
                "time": format_time(log.created_at),
                "source": log.source,
                "sourceName": log.source_name.unwrap_or_default(),
                "level": log.level,
                "message": log.message,
                "duration": log.duration_ms.unwrap_or(0),
                "detail": detail,
            })
        })
        .collect();
    let total = state
        .ai
        .models
        .app_log_model
        .count(&body.id, Some(&user_id), if body.level.is_empty() { None } else { Some(body.level.as_str()) }, if body.source.is_empty() { None } else { Some(body.source.as_str()) }, if body.keyword.trim().is_empty() { None } else { Some(body.keyword.trim()) })
        .unwrap_or(0);
    ok(json!({ "items": items, "total": total }))
}

pub async fn logs_clear(
    state: web::Data<AppState>,
    body: web::Json<AppIdRequest>,
    http_req: HttpRequest,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.app_log_model.clear(&body.id, Some(&user_id)) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/logs/clear", &e),
    }
}

// ---------- 通知 ----------

#[derive(Deserialize)]
pub struct NoticeListRequest {
    #[serde(default)]
    unread_only: bool,
    #[serde(default = "default_notice_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}

fn default_notice_limit() -> i64 {
    30
}

pub async fn notices_list(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<NoticeListRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let rows = match state
        .ai
        .models
        .notice_model
        .list(&user_id, body.unread_only, body.limit.clamp(1, 200), body.offset)
    {
        Ok(rows) => rows,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/notices/list", &e),
    };
    let items: Vec<Value> = rows
        .into_iter()
        .map(|n| {
            json!({
                "id": n.id,
                "client": n.source_name,
                "sourceKind": n.source_kind,
                "title": n.title,
                "body": n.body,
                "level": n.level,
                "link": n.link,
                "time": format_time(n.created_at),
                "read": n.read_at.is_some(),
            })
        })
        .collect();
    let unread = state.ai.models.notice_model.count(&user_id, true).unwrap_or(0);
    ok(json!({ "items": items, "unread": unread }))
}

pub async fn notices_stream(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(_) => return HttpResponse::NoContent().finish(),
    };
    let mut rx = state.ai.notify.subscribe();
    let stream = async_stream::stream! {
        yield Ok::<web::Bytes, actix_web::Error>(web::Bytes::from_static(b"retry: 5000\n\n"));
        let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                result = rx.recv() => {
                    match result {
                        Ok(event) => {
                            if event.user_id == user_id {
                                let data = serde_json::to_string(&event.payload).unwrap_or_else(|_| "{}".to_string());
                                yield Ok(web::Bytes::from(format!("event: notice\ndata: {}\n\n", data)));
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            yield Ok(web::Bytes::from_static(b"event: resync\ndata: {}\n\n"));
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
                _ = heartbeat.tick() => {
                    yield Ok(web::Bytes::from_static(b": keep-alive\n\n"));
                }
            }
        }
    };
    HttpResponse::Ok()
        .content_type("text/event-stream")
        .insert_header(("Cache-Control", "no-cache"))
        .insert_header(("X-Accel-Buffering", "no"))
        .streaming(stream)
}

pub async fn notices_unread(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let count = state.ai.models.notice_model.count(&user_id, true).unwrap_or(0);
    ok(json!({ "count": count }))
}

#[derive(Deserialize)]
pub struct NoticeIdRequest {
    id: String,
}

pub async fn notices_read(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<NoticeIdRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.notice_model.mark_read(&body.id, &user_id) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/notices/read", &e),
    }
}

pub async fn notices_read_all(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.notice_model.mark_all_read(&user_id) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/notices/read_all", &e),
    }
}

pub async fn notices_delete(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<NoticeIdRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.notice_model.delete(&body.id, &user_id) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/notices/delete", &e),
    }
}

// ---------- 活动记录 ----------

#[derive(Deserialize)]
pub struct ActivityListRequest {
    #[serde(default)]
    client: String,
    #[serde(default)]
    action: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    page: i64,
    #[serde(default = "default_page_size")]
    page_size: i64,
}

pub async fn activities_list(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<ActivityListRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let page = body.page.max(1);
    let page_size = body.page_size.clamp(1, 100);
    let offset = (page - 1) * page_size;
    let client = if body.client.is_empty() { None } else { Some(body.client.as_str()) };
    let action = if body.action.is_empty() { None } else { Some(body.action.as_str()) };
    let path = if body.path.trim().is_empty() { None } else { Some(body.path.trim()) };
    let rows = match state
        .ai
        .models
        .activity_model
        .list(&user_id, client, action, path, page_size, offset)
    {
        Ok(rows) => rows,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/activities/list", &e),
    };
    let items: Vec<Value> = rows
        .into_iter()
        .map(|a| {
            json!({
                "id": a.id,
                "time": format_time(a.created_at),
                "client": a.client_name.unwrap_or_else(|| "—".to_string()),
                "action": a.action,
                "path": a.path.unwrap_or_else(|| "—".to_string()),
                "result": if a.result == "success" { "success" } else { "denied" },
                "reason": a.reason,
                "appId": a.app_id,
            })
        })
        .collect();
    let total = state
        .ai
        .models
        .activity_model
        .count(&user_id, client, action, path)
        .unwrap_or(0);
    let clients = state.ai.models.activity_model.client_names(&user_id).unwrap_or_default();
    ok(json!({ "items": items, "total": total, "clients": clients }))
}

// ---------- 邮件 ----------

pub async fn mail_config_get(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let config = state.ai.notify.mail_config();
    ok(json!({
        "sender": config.from_address,
        "host": config.host,
        "port": config.port,
        "security": config.security,
        "account": config.account,
        "password": config.password,
        "fromName": config.from_name,
        "configured": config.is_configured(),
    }))
}

#[derive(Deserialize)]
pub struct MailConfigRequest {
    #[serde(default)]
    sender: String,
    #[serde(default)]
    host: String,
    #[serde(default = "default_mail_port")]
    port: u16,
    #[serde(default = "default_mail_security")]
    security: String,
    #[serde(default)]
    account: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    from_name: Option<String>,
}

fn default_mail_port() -> u16 {
    465
}

fn default_mail_security() -> String {
    "ssl".to_string()
}

impl MailConfigRequest {
    fn to_config(&self) -> MailConfig {
        MailConfig {
            host: self.host.trim().to_string(),
            port: self.port,
            security: if matches!(self.security.as_str(), "ssl" | "starttls" | "none") {
                self.security.clone()
            } else {
                "ssl".to_string()
            },
            account: self.account.trim().to_string(),
            password: self.password.clone(),
            from_name: self.from_name.clone().unwrap_or_else(|| "网盘通知".to_string()),
            from_address: self.sender.trim().to_string(),
        }
    }
}

pub async fn mail_config_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<MailConfigRequest>,
) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let config = body.to_config();
    for (key, value) in [
        ("mail_smtp_host", config.host.clone()),
        ("mail_smtp_port", config.port.to_string()),
        ("mail_smtp_security", config.security.clone()),
        ("mail_smtp_user", config.account.clone()),
        ("mail_smtp_password", config.password.clone()),
        ("mail_from_name", config.from_name.clone()),
        ("mail_from_address", config.from_address.clone()),
    ] {
        if let Err(e) = state.ai.models.sys_config.set_config(key, &value) {
            return crate::handlers::response::internal_error_response("/api/ai/mail/config/save", &e);
        }
    }
    ok(json!({ "ok": true }))
}

pub async fn mail_test(state: web::Data<AppState>, body: web::Json<MailConfigRequest>, http_req: HttpRequest) -> HttpResponse {
    let _ = match check_admin(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.notify.test_mail(&body.to_config()) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => {
            crate::error_logger::log_error("MAIL_TEST", &e);
            fail_response("MAIL_TEST_FAILED")
        }
    }
}

fn format_push_time(raw: &str) -> String {
    let naive = match chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };
    let today = chrono::Local::now().date_naive();
    if naive.date() == today {
        format!("今天 {}", naive.format("%H:%M"))
    } else if naive.date() == today.pred_opt().unwrap_or(today) {
        format!("昨天 {}", naive.format("%H:%M"))
    } else {
        naive.format("%m-%d %H:%M").to_string()
    }
}

fn push_record_items(records: Vec<crate::ai::notify::PushRecord>) -> Vec<Value> {
    records
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id,
                "time": format_push_time(&r.time),
                "channel": r.channel,
                "status": r.status,
            })
        })
        .collect()
}

fn valid_email(address: &str) -> bool {
    let address = address.trim();
    if address.is_empty() || address.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    let mut parts = address.split('@');
    let local = match parts.next() {
        Some(v) if !v.is_empty() => v,
        _ => return false,
    };
    let domain = match parts.next() {
        Some(v) if !v.is_empty() => v,
        _ => return false,
    };
    if parts.next().is_some() || local.is_empty() {
        return false;
    }
    domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

pub async fn mail_history(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    push_history(http_req, state).await
}

pub async fn push_history(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let items = push_record_items(state.ai.notify.history(&user_id));
    ok(json!({ "items": items }))
}

pub async fn mail_user_get(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let (address, enabled) = match state.ai.models.user_model.get_push_settings(&user_id) {
        Ok(settings) => (settings.mail_address, settings.active_channel == "mail"),
        Err(_) => (None, false),
    };
    let configured = state.ai.notify.mail_config().is_configured();
    ok(json!({ "address": address, "enabled": enabled, "configured": configured }))
}

#[derive(Deserialize)]
pub struct UserMailRequest {
    #[serde(default)]
    address: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Deserialize)]
pub struct UserMailTestRequest {
    #[serde(default)]
    address: String,
}

fn default_true() -> bool {
    true
}

pub async fn mail_user_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<UserMailRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let address = body.address.trim();
    if !address.is_empty() && !address.contains('@') {
        return fail_response("MAIL_ADDRESS_INVALID");
    }
    match state
        .ai
        .models
        .user_model
        .update_mail_settings(&user_id, Some(address), Some(body.enabled))
    {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/mail/user/save", &e),
    }
}

async fn handle_mail_user_test(
    http_req: &HttpRequest,
    state: &web::Data<AppState>,
    address: &str,
) -> HttpResponse {
    let user_id = match get_current_user_id(http_req, state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let address = address.trim();
    if address.is_empty() {
        return fail_response("MAIL_ADDRESS_EMPTY");
    }
    if !valid_email(address) {
        return fail_response("MAIL_ADDRESS_INVALID");
    }
    let config = state.ai.notify.mail_config();
    match state.ai.notify.send_test_mail(&user_id, &config, address) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(code) if code == "MAIL_NOT_CONFIGURED" => fail_response("MAIL_NOT_CONFIGURED"),
        Err(e) => {
            crate::error_logger::log_error("MAIL_TEST", &e);
            fail_response("MAIL_SEND_FAILED")
        }
    }
}

pub async fn mail_user_test(
    body: web::Json<UserMailTestRequest>,
    http_req: HttpRequest,
    state: web::Data<AppState>,
) -> HttpResponse {
    handle_mail_user_test(&http_req, &state, &body.address).await
}

pub async fn push_mail_test(
    body: web::Json<UserMailTestRequest>,
    http_req: HttpRequest,
    state: web::Data<AppState>,
) -> HttpResponse {
    handle_mail_user_test(&http_req, &state, &body.address).await
}

pub async fn push_settings_get(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    state.ai.qq.cancel_pending(&user_id);
    let settings = match state.ai.models.user_model.get_push_settings(&user_id) {
        Ok(v) => v,
        Err(e) => return crate::handlers::response::internal_error_response("/api/ai/push/settings/get", &e),
    };
    let configured = state.ai.notify.mail_config().is_configured();
    let active_channel = settings.active_channel;
    let mail_address = settings.mail_address.unwrap_or_default();
    let qq_app_id = settings.qq_app_id.unwrap_or_default();
    let has_secret = settings
        .qq_app_secret
        .as_deref()
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let qq_push_id = settings.qq_push_id.unwrap_or_default();
    let has_credentials = !qq_app_id.trim().is_empty() && has_secret;
    let bound = has_credentials && !qq_push_id.trim().is_empty();
    let recent = push_record_items(state.ai.notify.history(&user_id));
    ok(json!({
        "activeChannel": active_channel,
        "mail": {
            "address": mail_address,
            "configured": configured,
        },
        "qq": {
            "appId": qq_app_id,
            "hasSecret": has_secret,
            "hasCredentials": has_credentials,
            "pushId": qq_push_id,
            "bound": bound,
            "paused": active_channel == "qq" && !bound,
        },
        "recent": recent,
    }))
}

#[derive(Deserialize)]
pub struct PushMailSaveRequest {
    #[serde(default)]
    address: String,
}

pub async fn push_mail_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<PushMailSaveRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let address = body.address.trim();
    if address.is_empty() {
        return fail_response("MAIL_ADDRESS_EMPTY");
    }
    if !valid_email(address) {
        return fail_response("MAIL_ADDRESS_INVALID");
    }
    match state.ai.models.user_model.save_push_mail(&user_id, address) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/push/mail/save", &e),
    }
}

pub async fn push_off_save(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.user_model.set_active_push_channel(&user_id, "off") {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/push/off/save", &e),
    }
}

#[derive(Deserialize)]
pub struct QqTestRequest {
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    app_secret: String,
    #[serde(default)]
    client_token: String,
}

pub async fn push_qq_test(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<QqTestRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let client_token = body.client_token.trim().to_string();
    if client_token.is_empty() {
        return fail_response("QQ_CLIENT_TOKEN_REQUIRED");
    }
    let app_id = body.app_id.trim().to_string();
    if app_id.is_empty() {
        return fail_response("QQ_APP_ID_REQUIRED");
    }
    let mut app_secret = body.app_secret.trim().to_string();
    if app_secret.is_empty() {
        let saved = match state.ai.models.user_model.get_push_settings(&user_id) {
            Ok(v) => v,
            Err(e) => return crate::handlers::response::internal_error_response("/api/ai/push/qq/test", &e),
        };
        let saved_id = saved.qq_app_id.unwrap_or_default();
        let saved_secret = saved.qq_app_secret.unwrap_or_default();
        if saved_id.trim() == app_id && !saved_secret.trim().is_empty() {
            app_secret = saved_secret;
        }
    }
    if app_secret.is_empty() {
        return fail_response("QQ_APP_SECRET_REQUIRED");
    }
    let creds = crate::ai::qq::QqCredentials { app_id, app_secret };
    match state.ai.qq.test_connection(&user_id, &client_token, creds).await {
        Ok(_) => ok(json!({ "ok": true, "state": "waiting" })),
        Err(code) => fail_response(code),
    }
}

#[derive(Deserialize)]
pub struct QqStatusRequest {
    #[serde(default)]
    client_token: String,
}

pub async fn push_qq_status(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<QqStatusRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let client_token = body.client_token.trim();
    if client_token.is_empty() {
        return ok(json!({ "state": "none", "pushId": "" }));
    }
    match state.ai.qq.pending_status(&user_id, client_token) {
        Some(status) => ok(json!({
            "state": status.state.as_str(),
            "pushId": status.push_id.unwrap_or_default(),
        })),
        None => ok(json!({ "state": "none", "pushId": "" })),
    }
}

#[derive(Deserialize)]
pub struct QqModeRequest {
    #[serde(default)]
    client_token: String,
    #[serde(default)]
    mode: String,
}

fn resolve_qq_target(
    state: &web::Data<AppState>,
    user_id: &str,
    client_token: &str,
    mode: &str,
) -> Result<(crate::ai::qq::QqCredentials, String), &'static str> {
    if mode == "saved" {
        let settings = state
            .ai
            .models
            .user_model
            .get_push_settings(user_id)
            .map_err(|_| "QQ_PUSH_ID_REQUIRED")?;
        let app_id = settings.qq_app_id.unwrap_or_default();
        let app_secret = settings.qq_app_secret.unwrap_or_default();
        let push_id = settings.qq_push_id.unwrap_or_default();
        if app_id.trim().is_empty() || app_secret.trim().is_empty() || push_id.trim().is_empty() {
            return Err("QQ_PUSH_ID_REQUIRED");
        }
        return Ok((
            crate::ai::qq::QqCredentials {
                app_id,
                app_secret,
            },
            push_id,
        ));
    }
    if mode == "pending" {
        let bound = state
            .ai
            .qq
            .pending_bound(user_id, client_token)
            .ok_or("QQ_PUSH_ID_REQUIRED")?;
        return Ok((
            crate::ai::qq::QqCredentials {
                app_id: bound.app_id,
                app_secret: bound.app_secret,
            },
            bound.push_id,
        ));
    }
    Err("QQ_PUSH_ID_REQUIRED")
}

pub async fn push_qq_send_test(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<QqModeRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let (creds, push_id) = match resolve_qq_target(&state, &user_id, body.client_token.trim(), body.mode.trim()) {
        Ok(v) => v,
        Err(code) => return fail_response(code),
    };
    let handle = state.ai.notify.begin_record(&user_id, "qq");
    let sent = state
        .ai
        .qq
        .send_text(&creds, &push_id, "这是一条来自 BrookFile 的测试消息，收到即表示 QQ 机器人通道可用。")
        .await;
    handle.finish(sent);
    if sent {
        ok(json!({ "ok": true }))
    } else {
        fail_response("QQ_SEND_FAILED")
    }
}

pub async fn push_qq_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<QqModeRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let mode = body.mode.trim();
    let result = if mode == "saved" {
        match state.ai.models.user_model.get_push_settings(&user_id) {
            Ok(settings) => {
                let app_id = settings.qq_app_id.unwrap_or_default();
                let has_secret = settings
                    .qq_app_secret
                    .as_deref()
                    .map(|v| !v.trim().is_empty())
                    .unwrap_or(false);
                let push_id = settings.qq_push_id.unwrap_or_default();
                if app_id.trim().is_empty() || !has_secret || push_id.trim().is_empty() {
                    Err("QQ_SAVE_NOT_READY".to_string())
                } else {
                    state
                        .ai
                        .models
                        .user_model
                        .set_active_push_channel(&user_id, "qq")
                        .map_err(|e| e)
                }
            }
            Err(e) => Err(e),
        }
    } else if mode == "pending" {
        match state.ai.qq.pending_bound(&user_id, body.client_token.trim()) {
            Some(bound) => state
                .ai
                .models
                .user_model
                .save_push_qq(&user_id, &bound.app_id, &bound.app_secret, &bound.push_id),
            None => Err("QQ_SAVE_NOT_READY".to_string()),
        }
    } else {
        Err("QQ_SAVE_NOT_READY".to_string())
    };
    match result {
        Ok(_) => {
            state.ai.qq.cancel_pending(&user_id);
            ok(json!({ "ok": true }))
        }
        Err(code) if code == "QQ_SAVE_NOT_READY" => fail_response("QQ_SAVE_NOT_READY"),
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/push/qq/save", &e),
    }
}

pub async fn push_qq_rebind(http_req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&http_req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.user_model.clear_qq_push_id(&user_id) {
        Ok(_) => {
            state.ai.qq.cancel_pending(&user_id);
            ok(json!({ "ok": true }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/ai/push/qq/rebind", &e),
    }
}

// ---------- AI 设置 ----------

pub async fn settings_get(state: web::Data<AppState>) -> HttpResponse {
    let notice = state
        .ai
        .models
        .sys_config
        .get_config("notice_retention_days")
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(30);
    let activity = state
        .ai
        .models
        .sys_config
        .get_config("ai_activity_retention_days")
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(30);
    ok(json!({ "noticeRetentionDays": notice, "activityRetentionDays": activity }))
}

#[derive(Deserialize)]
pub struct SettingsSaveRequest {
    notice_retention_days: i64,
    activity_retention_days: i64,
}

pub async fn settings_save(
    http_req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<SettingsSaveRequest>,
) -> HttpResponse {
    if check_admin(&http_req, &state).is_err() {
        return fail_response("PERMISSION_DENIED");
    }
    if body.notice_retention_days < 1 || body.activity_retention_days < 1 {
        return fail_response("PARAM_INVALID");
    }
    let _ = state
        .ai
        .models
        .sys_config
        .set_config("notice_retention_days", &body.notice_retention_days.to_string());
    let _ = state
        .ai
        .models
        .sys_config
        .set_config("ai_activity_retention_days", &body.activity_retention_days.to_string());
    ok(json!({ "ok": true }))
}
