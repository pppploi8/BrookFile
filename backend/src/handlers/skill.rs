use crate::ai::access::{AccessScope, Need};
use crate::ai::{extract_bearer, hash_token};
use crate::app_state::AppState;
use crate::apps::registry;
use actix_web::{web, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const SKILL_INSTALL_DOC: &str = include_str!("../../skill/INSTALL.md");
pub const SKILL_PACKAGE_DOC: &str = include_str!("../../skill/SKILL.md");
pub const SKILL_APP_DOC: &str = include_str!("../../../api/apps.md");
pub const SKILL_SKIN_DOC: &str = include_str!("../../../api/skins.md");
pub const SKILL_CLI: &str = include_str!("../../skill/cli.py");
pub const SKILL_CLI_VERSION: &str = "2";

fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "success": true, "data": data }))
}

fn fail(code: &str) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "success": false, "fail_code": code }))
}

fn fail_detail(code: &str, detail: &str) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "success": false, "fail_code": code, "detail": detail }))
}

fn unauthorized() -> HttpResponse {
    HttpResponse::Unauthorized().json(json!({ "success": false, "fail_code": "NOT_LOGGED_IN" }))
}

pub struct SkillSession {
    pub conn: crate::models::AiConnection,
    pub scope: AccessScope,
}

impl SkillSession {
    fn load(req: &HttpRequest, state: &AppState, token_override: Option<&str>) -> Result<Self, HttpResponse> {
        let token = token_override
            .map(|v| v.to_string())
            .unwrap_or_else(|| extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok())));
        let conn = match state.ai.authenticate(&token) {
            Some(c) => c,
            None => return Err(unauthorized()),
        };
        let scope = match AccessScope::load(&state.ai.models, &conn.user_id) {
            Ok(Some(scope)) => scope,
            Ok(None) => return Err(fail("NO_ROOT_PATH")),
            Err(e) => return Err(crate::handlers::response::internal_error_response("/api/skill", &e)),
        };
        Ok(SkillSession { conn, scope })
    }

    fn deny(&self, state: &AppState, action: &str, path: &str, reason: &str) -> HttpResponse {
        state.ai.models.activity_model.insert(
            &self.conn.user_id,
            Some(&self.conn.id),
            None,
            action,
            Some(path),
            "denied",
            Some(reason),
        );
        let code = match reason {
            "NOT_AUTHORIZED" | "INSUFFICIENT_PERMISSION" => "PERMISSION_DENIED",
            other => other,
        };
        fail(code)
    }

    fn is_admin(&self, state: &AppState) -> bool {
        user_is_admin(state, &self.conn.user_id)
    }

    fn require_admin(&self, state: &AppState) -> Option<HttpResponse> {
        if self.is_admin(state) {
            None
        } else {
            Some(fail("APP_FORBIDDEN"))
        }
    }

    fn record(&self, state: &AppState, action: &str, path: &str) {
        state.ai.models.activity_model.insert(
            &self.conn.user_id,
            Some(&self.conn.id),
            None,
            action,
            Some(path),
            "success",
            None,
        );
    }

    fn resolve(&self, state: &AppState, action: &str, raw_path: &str, need: Need) -> Result<(String, PathBuf), HttpResponse> {
        let rel = match AccessScope::normalize_rel(raw_path) {
            Ok(v) => v,
            Err(code) => return Err(self.deny(state, action, raw_path, &code)),
        };
        let display = AccessScope::display_path(&rel);
        if let Err(reason) = self.scope.authorize(&rel, need) {
            return Err(self.deny(state, action, &display, &reason));
        }
        let abs = self.scope.abs(&rel);
        if let Err(reason) = self.scope.ensure_real_under_root(&abs) {
            return Err(self.deny(state, action, &display, &reason));
        }
        Ok((display, abs))
    }
}

fn file_item(base: &Path, path: &Path) -> Value {
    let meta = std::fs::metadata(path).ok();
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let rel = path
        .strip_prefix(base)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| name.clone());
    json!({
        "name": name,
        "path": rel,
        "type": if path.is_dir() { "dir" } else { "file" },
        "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
        "mtime": meta.as_ref().and_then(|m| m.modified().ok())
            .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default(),
    })
}

pub fn verify_url(req: &HttpRequest, code: &str) -> String {
    let info = req.connection_info();
    let scheme = req
        .headers()
        .get("X-Forwarded-Proto")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').next().unwrap_or("https").trim().to_string())
        .unwrap_or_else(|| info.scheme().to_string());
    let host = req
        .headers()
        .get("X-Forwarded-Host")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').next().unwrap_or("").trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| info.host().to_string());
    format!("{}://{}/ai/authorize?code={}", scheme, host, code)
}

// ---------- 授权 ----------

#[derive(Deserialize)]
pub struct AuthStartRequest {
    client_name: String,
}

pub async fn auth_start(req: HttpRequest, state: web::Data<AppState>, body: web::Json<AuthStartRequest>) -> HttpResponse {
    let name = body.client_name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return fail("CLIENT_NAME_INVALID");
    }
    let code = state.ai.device.start(name);
    let url = verify_url(&req, &code);
    HttpResponse::Created().json(json!({
        "success": true,
        "data": {
            "code": code,
            "verify_url": url,
            "expires_in": crate::ai::device::DEVICE_CODE_TTL,
        }
    }))
}

#[derive(Deserialize)]
pub struct AuthPollRequest {
    code: String,
}

pub async fn auth_poll(state: web::Data<AppState>, body: web::Json<AuthPollRequest>) -> HttpResponse {
    let entry = match state.ai.device.get(&body.code) {
        Some(e) => e,
        None => return fail("DEVICE_CODE_EXPIRED"),
    };
    if entry.rejected {
        return fail("DEVICE_CODE_REJECTED");
    }
    match (&entry.token, &entry.connection_id) {
        (Some(token), Some(connection_id)) => {
            let conn = state.ai.models.conn_model.get_by_id(connection_id).ok().flatten();
            ok(json!({
                "status": "approved",
                "token": token,
                "expires_at": conn.and_then(|c| c.expires_at),
                "client_name": entry.client_name,
            }))
        }
        _ => ok(json!({ "status": "pending" })),
    }
}

pub async fn auth_logout(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let token = extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    let conn = match state.ai.models.conn_model.get_by_token_hash(&hash_token(&token)).ok().flatten() {
        Some(c) => c,
        None => return unauthorized(),
    };
    match state.ai.models.conn_model.delete(&conn.id, &conn.user_id) {
        Ok(_) => ok(json!({ "ok": true })),
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/auth/logout", &e),
    }
}

// ---------- 文件系统 ----------

pub async fn fs_roots(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let roots: Vec<Value> = session
        .scope
        .dirs
        .iter()
        .map(|d| json!({ "path": AccessScope::display_path(d.path.trim_matches('/')), "permission": d.permission }))
        .collect();
    ok(json!({ "roots": roots, "client": session.conn.client_name }))
}

#[derive(Deserialize)]
pub struct PathRequest {
    #[serde(default)]
    path: String,
}

pub async fn fs_list(req: HttpRequest, state: web::Data<AppState>, body: web::Json<PathRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (display, abs) = match session.resolve(&state, "list", &body.path, Need::Read) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !abs.is_dir() {
        return fail("NOT_A_DIRECTORY");
    }
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&abs) {
        for entry in entries.flatten() {
            if crate::handlers::is_partial_name(&entry.file_name().to_string_lossy()) {
                continue;
            }
            items.push(file_item(&abs, &entry.path()));
        }
    }
    items.sort_by(|a, b| {
        let a_dir = a.get("type").and_then(|v| v.as_str()) == Some("dir");
        let b_dir = b.get("type").and_then(|v| v.as_str()) == Some("dir");
        b_dir.cmp(&a_dir).then_with(|| {
            a.get("name").and_then(|v| v.as_str()).unwrap_or("")
                .cmp(b.get("name").and_then(|v| v.as_str()).unwrap_or(""))
        })
    });
    session.record(&state, "list", &display);
    ok(json!({ "path": display, "items": items, "count": items.len() }))
}

pub async fn fs_stat(req: HttpRequest, state: web::Data<AppState>, body: web::Json<PathRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (display, abs) = match session.resolve(&state, "list", &body.path, Need::Read) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !abs.exists() {
        return fail("PATH_NOT_FOUND");
    }
    let parent = abs.parent().unwrap_or(&session.scope.root);
    let mut item = file_item(parent, &abs);
    if let Some(obj) = item.as_object_mut() {
        obj.insert("path".to_string(), Value::String(display));
    }
    ok(item)
}

pub async fn fs_read(req: HttpRequest, state: web::Data<AppState>, body: web::Json<PathRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (display, abs) = match session.resolve(&state, "download", &body.path, Need::Read) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !abs.is_file() {
        return fail("NOT_A_FILE");
    }
    session.record(&state, "download", &display);
    let name = abs.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
    let bytes = match std::fs::read(&abs) {
        Ok(b) => b,
        Err(e) => return crate::handlers::response::internal_error_response("/api/skill/fs/read", &e.to_string()),
    };
    HttpResponse::Ok()
        .content_type("application/octet-stream")
        .insert_header(("X-BF-Name", name))
        .body(bytes)
}

#[derive(Deserialize)]
pub struct SearchRequest {
    keyword: String,
    #[serde(default)]
    path: String,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    50
}

pub async fn fs_search(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SearchRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let keyword = body.keyword.trim().to_lowercase();
    if keyword.is_empty() {
        return fail("PARAM_INVALID");
    }
    let start_rel = match AccessScope::normalize_rel(&body.path) {
        Ok(v) => v,
        Err(code) => return fail(&code),
    };
    let start = session.scope.abs(&start_rel);
    if let Err(reason) = session.scope.authorize(&start_rel, Need::Read) {
        return session.deny(&state, "search", &AccessScope::display_path(&start_rel), &reason);
    }

    let limit = body.limit.clamp(1, 200) as usize;
    let mut results: Vec<Value> = Vec::new();
    let mut stack = vec![start.clone()];
    while let Some(current) = stack.pop() {
        if results.len() >= limit {
            break;
        }
        if let Ok(entries) = std::fs::read_dir(&current) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = match path.file_name().and_then(|n| n.to_str()) {
                    Some(n) => n,
                    None => continue,
                };
                if crate::handlers::is_partial_name(name) {
                    continue;
                }
                if name.to_lowercase().contains(&keyword) {
                    results.push(file_item(&session.scope.root, &path));
                    if results.len() >= limit {
                        break;
                    }
                }
                if path.is_dir() && stack.len() < 4096 {
                    stack.push(path);
                }
            }
        }
    }
    session.record(&state, "search", &body.keyword);
    ok(json!({ "items": results, "count": results.len() }))
}

#[derive(Deserialize)]
pub struct WriteRequest {
    path: String,
    #[serde(default)]
    data: String,
    #[serde(default)]
    encoding: String,
}

pub async fn fs_write(req: HttpRequest, state: web::Data<AppState>, body: web::Json<WriteRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    if body.encoding == "base64" {
        // 大文件走分块上传接口
        if body.data.len() > 32 * 1024 * 1024 {
            return fail("FILE_TOO_LARGE");
        }
    }
    let (display, abs) = match session.resolve(&state, "upload", &body.path, Need::Write) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Some(parent) = abs.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return crate::handlers::response::internal_error_response("/api/skill/fs/write", &e.to_string());
        }
    }
    let bytes = if body.encoding == "base64" {
        use base64::Engine;
        match base64::engine::general_purpose::STANDARD.decode(body.data.as_bytes()) {
            Ok(b) => b,
            Err(_) => return fail("INVALID_FILE_DATA"),
        }
    } else {
        body.data.as_bytes().to_vec()
    };
    match std::fs::write(&abs, bytes) {
        Ok(_) => {
            session.record(&state, "upload", &display);
            ok(json!({ "path": display, "ok": true }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/fs/write", &e.to_string()),
    }
}

pub async fn fs_mkdir(req: HttpRequest, state: web::Data<AppState>, body: web::Json<PathRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (display, abs) = match session.resolve(&state, "upload", &body.path, Need::Write) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match std::fs::create_dir_all(&abs) {
        Ok(_) => {
            session.record(&state, "upload", &display);
            ok(json!({ "path": display, "ok": true }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/fs/mkdir", &e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct RenameRequest {
    path: String,
    name: String,
}

pub async fn fs_rename(req: HttpRequest, state: web::Data<AppState>, body: web::Json<RenameRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let name = body.name.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return fail("INVALID_FILE_NAME");
    }
    let (display, abs) = match session.resolve(&state, "rename", &body.path, Need::Write) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let target = match abs.parent() {
        Some(p) => p.join(name),
        None => return fail("PATH_INVALID"),
    };
    if target.exists() {
        return fail("TARGET_ALREADY_EXISTS");
    }
    match std::fs::rename(&abs, &target) {
        Ok(_) => {
            session.record(&state, "rename", &display);
            ok(json!({ "path": display, "name": name, "ok": true }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/fs/rename", &e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct MoveRequest {
    from: String,
    to: String,
}

pub async fn fs_move(req: HttpRequest, state: web::Data<AppState>, body: web::Json<MoveRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (_, from_abs) = match session.resolve(&state, "rename", &body.from, Need::Write) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let (to_display, to_abs) = match session.resolve(&state, "upload", &body.to, Need::Write) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !to_abs.is_dir() {
        return fail("TARGET_PATH_NOT_FOUND");
    }
    let name = match from_abs.file_name() {
        Some(n) => n.to_owned(),
        None => return fail("PATH_INVALID"),
    };
    let target = to_abs.join(&name);
    if target.exists() {
        return fail("TARGET_ALREADY_EXISTS");
    }
    if from_abs.is_dir() && target.starts_with(&from_abs) {
        return fail("CANNOT_MOVE_INTO_SUBDIR");
    }
    match std::fs::rename(&from_abs, &target) {
        Ok(_) => {
            session.record(&state, "rename", &body.from);
            ok(json!({ "from": body.from, "to": format!("{}/{}", to_display.trim_end_matches('/'), name.to_string_lossy()), "ok": true }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/fs/move", &e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct DeleteRequest {
    paths: Vec<String>,
}

pub async fn fs_delete(req: HttpRequest, state: web::Data<AppState>, body: web::Json<DeleteRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    if body.paths.is_empty() {
        return fail("NO_FILES_SPECIFIED");
    }
    let mut deleted = Vec::new();
    let recycle_bin_path = state
        .user_model
        .get_recycle_bin_path(&session.conn.user_id)
        .ok()
        .flatten();
    for raw in &body.paths {
        let (display, abs) = match session.resolve(&state, "delete", raw, Need::Delete) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if !abs.exists() {
            return fail("PATH_NOT_FOUND");
        }
        if let Err(code) = crate::handlers::file::delete_file_with_recycle(
            &abs,
            &display,
            &session.conn.user_id,
            recycle_bin_path.as_deref(),
            &state,
        ) {
            return fail(&code);
        }
        session.record(&state, "delete", &display);
        deleted.push(display);
    }
    ok(json!({ "deleted": deleted }))
}

// ---------- 分块上传 ----------

pub struct UploadState {
    user_id: String,
    target: PathBuf,
    temp: PathBuf,
    offset: i64,
    total: i64,
}

fn upload_store() -> &'static Mutex<HashMap<String, UploadState>> {
    static STORE: OnceLock<Mutex<HashMap<String, UploadState>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Deserialize)]
pub struct UploadStartRequest {
    path: String,
    #[serde(default)]
    size: i64,
}

pub async fn fs_upload_start(req: HttpRequest, state: web::Data<AppState>, body: web::Json<UploadStartRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (display, abs) = match session.resolve(&state, "upload", &body.path, Need::Write) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let id = uuid::Uuid::new_v4().to_string();
    let temp = match crate::handlers::partial_path(&abs) {
        Some(path) => path,
        None => return fail("INVALID_FILE_PATH"),
    };
    if let Some(parent) = temp.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return fail("CREATE_TEMP_FILE_FAILED");
        }
    }
    if std::fs::File::create(&temp).is_err() {
        return fail("CREATE_TEMP_FILE_FAILED");
    }
    let mut guard = upload_store().lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(
        id.clone(),
        UploadState {
            user_id: session.conn.user_id.clone(),
            target: abs.clone(),
            temp,
            offset: 0,
            total: body.size.max(0),
        },
    );
    ok(json!({ "upload_id": id, "path": display, "offset": 0 }))
}

#[derive(Deserialize)]
pub struct UploadChunkRequest {
    upload_id: String,
    #[serde(default)]
    offset: i64,
    data: String,
}

pub async fn fs_upload_chunk(req: HttpRequest, state: web::Data<AppState>, body: web::Json<UploadChunkRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let (temp, current, target) = {
        let guard = upload_store().lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(&body.upload_id) {
            Some(upload) if upload.user_id == session.conn.user_id => {
                (upload.temp.clone(), upload.offset, upload.target.clone())
            }
            _ => return fail("UPLOAD_NOT_FOUND"),
        }
    };
    if body.offset != current {
        return fail("INVALID_OFFSET");
    }
    use base64::Engine;
    let bytes = match base64::engine::general_purpose::STANDARD.decode(body.data.as_bytes()) {
        Ok(b) => b,
        Err(_) => return fail("INVALID_FILE_DATA"),
    };
    use std::io::Write;
    let mut file = match std::fs::OpenOptions::new().append(true).open(&temp) {
        Ok(f) => f,
        Err(_) => return fail("FILE_WRITE_ERROR"),
    };
    if file.write_all(&bytes).is_err() {
        return fail("FILE_WRITE_ERROR");
    }
    let mut guard = upload_store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(upload) = guard.get_mut(&body.upload_id) {
        upload.offset += bytes.len() as i64;
        ok(json!({ "offset": upload.offset, "target": target.to_string_lossy() }))
    } else {
        fail("UPLOAD_NOT_FOUND")
    }
}

#[derive(Deserialize)]
pub struct UploadIdRequest {
    upload_id: String,
}

pub async fn fs_upload_complete(req: HttpRequest, state: web::Data<AppState>, body: web::Json<UploadIdRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let upload = {
        let mut guard = upload_store().lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(&body.upload_id) {
            Some(u) if u.user_id == session.conn.user_id => guard.remove(&body.upload_id),
            _ => None,
        }
    };
    let upload = match upload {
        Some(u) => u,
        None => return fail("UPLOAD_NOT_FOUND"),
    };
    if upload.total > 0 && upload.offset != upload.total {
        let _ = std::fs::remove_file(&upload.temp);
        return fail("UPLOAD_INCOMPLETE");
    }
    if let Some(parent) = upload.target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::rename(&upload.temp, &upload.target).is_err() {
        let _ = std::fs::remove_file(&upload.temp);
        return fail("FILE_MOVE_ERROR");
    }
    let display = AccessScope::display_path(
        &upload
            .target
            .strip_prefix(&session.scope.root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default(),
    );
    session.record(&state, "upload", &display);
    ok(json!({ "path": display, "size": upload.offset }))
}

// ---------- 记忆 ----------

static MEMORY_LOCK: Mutex<()> = Mutex::new(());

fn memory_dir(session: &SkillSession, state: &AppState) -> Result<String, HttpResponse> {
    match state.ai.models.config_model.get_memory_dir(&session.conn.user_id) {
        Ok(Some(dir)) if !dir.trim().is_empty() => Ok(dir),
        _ => Err(fail("MEMORY_NOT_CONFIGURED")),
    }
}

fn memory_root(session: &SkillSession, state: &AppState) -> Result<PathBuf, HttpResponse> {
    let dir = memory_dir(session, state)?;
    let abs = session.scope.abs(&dir);
    let root = match std::fs::canonicalize(&session.scope.root) {
        Ok(p) => p,
        Err(_) => return Err(fail("ROOT_NOT_FOUND")),
    };
    let real = match std::fs::canonicalize(&abs) {
        Ok(p) => p,
        Err(_) => return Err(fail("MEMORY_NOT_CONFIGURED")),
    };
    if !real.starts_with(&root) {
        return Err(fail("PATH_INVALID"));
    }
    Ok(real)
}

fn memory_index_items(session: &SkillSession, state: &AppState, root: &Path) -> Vec<Value> {
    let index_path = root.join("index.json");
    if let Ok(text) = std::fs::read_to_string(&index_path) {
        if let Ok(data) = serde_json::from_str::<Value>(&text) {
            if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
                return items.clone();
            }
        }
    }
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.file_name().and_then(|n| n.to_str()) == Some("index.json") {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let data: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if title.is_empty() {
                continue;
            }
            let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            items.push(json!({
                "title": title,
                "file": file,
                "updated_at": data.get("updated_at").cloned().unwrap_or(Value::Null),
            }));
        }
    }
    let _ = memory_save_index(root, &items);
    let _ = session;
    let _ = state;
    items
}

fn memory_save_index(root: &Path, items: &[Value]) -> Result<(), String> {
    let index_path = root.join("index.json");
    let payload = json!({ "items": items });
    let text = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    memory_write_atomic(&index_path, &text).map_err(|e| e.to_string())
}

fn memory_find(items: &[Value], title: &str) -> Option<usize> {
    items.iter().position(|item| item.get("title").and_then(|v| v.as_str()) == Some(title))
}

fn memory_content_path(root: &Path, item: &Value) -> PathBuf {
    let file = item.get("file").and_then(|v| v.as_str()).unwrap_or("");
    root.join(file)
}

const MEMORY_CONTENT_MAX_CHARS: usize = 10_000;

fn memory_title(value: &str) -> Result<String, HttpResponse> {
    let title = value.trim();
    if title.is_empty() || title.chars().count() > 100 || title.contains('\n') || title.contains('\r') {
        return Err(fail("PARAM_INVALID"));
    }
    Ok(title.to_string())
}

fn memory_content(value: &str) -> Result<String, HttpResponse> {
    let chars = value.chars().count();
    if chars > MEMORY_CONTENT_MAX_CHARS {
        return Err(fail_detail(
            "MEMORY_CONTENT_TOO_LARGE",
            &format!(
                "内容过长：当前 {} 字符，上限 {} 字符。未写入，请精简或拆分后重试。",
                chars, MEMORY_CONTENT_MAX_CHARS
            ),
        ));
    }
    Ok(value.to_string())
}

fn memory_write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stamp = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0);
    let tmp = parent.join(format!(".memory-{}-{}.tmp", std::process::id(), stamp));
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    if cfg!(windows) && path.exists() {
        std::fs::remove_file(path)?;
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = std::fs::remove_file(&tmp);
            Err(err)
        }
    }
}

fn memory_file_name(root: &Path, title: &str) -> String {
    let hash = hash_token(title);
    let mut name = format!("mem_{}.json", &hash[..12]);
    let mut n = 1;
    while root.join(&name).exists() {
        name = format!("mem_{}_{}.json", &hash[..12], n);
        n += 1;
    }
    name
}

pub async fn memory_list(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let root = match memory_root(&session, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let items = memory_index_items(&session, &state, &root);
    let out: Vec<Value> = items
        .iter()
        .map(|item| json!({
            "title": item.get("title").cloned().unwrap_or(Value::Null),
            "updated_at": item.get("updated_at").cloned().unwrap_or(Value::Null),
        }))
        .collect();
    ok(json!({ "items": out }))
}

#[derive(Deserialize)]
pub struct MemoryTitleRequest {
    title: String,
}

pub async fn memory_read(req: HttpRequest, state: web::Data<AppState>, body: web::Json<MemoryTitleRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let title = match memory_title(&body.title) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let root = match memory_root(&session, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let items = memory_index_items(&session, &state, &root);
    let index = match memory_find(&items, &title) {
        Some(i) => i,
        None => return fail("MEMORY_NOT_FOUND"),
    };
    let path = memory_content_path(&root, &items[index]);
    let data = match std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        Some(data) => data,
        None => return fail("MEMORY_NOT_FOUND"),
    };
    session.record(&state, "read", &format!("{}/{}", memory_dir(&session, &state).unwrap_or_default(), title));
    let content = data.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let chars = content.chars().count();
    ok(json!({
        "title": title,
        "content": content,
        "chars": chars,
        "limit": MEMORY_CONTENT_MAX_CHARS,
        "over_limit": chars > MEMORY_CONTENT_MAX_CHARS,
        "updated_at": data.get("updated_at").cloned().unwrap_or(Value::Null),
    }))
}

#[derive(Deserialize)]
pub struct MemoryWriteRequest {
    title: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    content: String,
}

pub async fn memory_write(req: HttpRequest, state: web::Data<AppState>, body: web::Json<MemoryWriteRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let title = match memory_title(&body.title) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let content = match memory_content(&body.content) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let chars = content.chars().count();
    let root = match memory_root(&session, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = memory_index_items(&session, &state, &root);
    if memory_find(&items, &title).is_some() {
        return fail("MEMORY_TITLE_EXISTS");
    }
    if items.len() >= 50 {
        return fail("MEMORY_LIMIT_EXCEEDED");
    }
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let file = memory_file_name(&root, &title);
    let payload = json!({
        "title": title,
        "tags": body.tags,
        "content": content,
        "created_at": now,
        "updated_at": now,
    });
    if let Err(e) = memory_write_atomic(&root.join(&file), &serde_json::to_string_pretty(&payload).unwrap_or_default()) {
        return crate::handlers::response::internal_error_response("/api/skill/memory/write", &e.to_string());
    }
    items.push(json!({ "title": title, "file": file, "updated_at": now }));
    if let Err(e) = memory_save_index(&root, &items) {
        let _ = std::fs::remove_file(root.join(&file));
        return crate::handlers::response::internal_error_response("/api/skill/memory/write", &e);
    }
    session.record(&state, "upload", &format!("{}/{}", memory_dir(&session, &state).unwrap_or_default(), title));
    ok(json!({ "ok": true, "chars": chars, "limit": MEMORY_CONTENT_MAX_CHARS }))
}

pub async fn memory_edit(req: HttpRequest, state: web::Data<AppState>, body: web::Json<MemoryWriteRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let title = match memory_title(&body.title) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let content = match memory_content(&body.content) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let chars = content.chars().count();
    let root = match memory_root(&session, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = memory_index_items(&session, &state, &root);
    let index = match memory_find(&items, &title) {
        Some(i) => i,
        None => return fail("MEMORY_NOT_FOUND"),
    };
    let path = memory_content_path(&root, &items[index]);
    let mut data = match std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        Some(data) => data,
        None => return fail("MEMORY_NOT_FOUND"),
    };
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    if let Some(obj) = data.as_object_mut() {
        obj.insert("content".to_string(), json!(content));
        obj.insert("tags".to_string(), json!(body.tags));
        obj.insert("updated_at".to_string(), json!(now));
    }
    if let Err(e) = memory_write_atomic(&path, &serde_json::to_string_pretty(&data).unwrap_or_default()) {
        return crate::handlers::response::internal_error_response("/api/skill/memory/edit", &e.to_string());
    }
    if let Some(obj) = items[index].as_object_mut() {
        obj.insert("updated_at".to_string(), json!(now));
    }
    if let Err(e) = memory_save_index(&root, &items) {
        return crate::handlers::response::internal_error_response("/api/skill/memory/edit", &e);
    }
    session.record(&state, "upload", &format!("{}/{}", memory_dir(&session, &state).unwrap_or_default(), title));
    ok(json!({ "ok": true, "chars": chars, "limit": MEMORY_CONTENT_MAX_CHARS }))
}

pub async fn memory_delete(req: HttpRequest, state: web::Data<AppState>, body: web::Json<MemoryTitleRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let title = match memory_title(&body.title) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let root = match memory_root(&session, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = memory_index_items(&session, &state, &root);
    let index = match memory_find(&items, &title) {
        Some(i) => i,
        None => return fail("MEMORY_NOT_FOUND"),
    };
    let path = memory_content_path(&root, &items[index]);
    if std::fs::remove_file(&path).is_err() {
        return fail("MEMORY_NOT_FOUND");
    }
    items.remove(index);
    if let Err(e) = memory_save_index(&root, &items) {
        return crate::handlers::response::internal_error_response("/api/skill/memory/delete", &e);
    }
    session.record(&state, "delete", &format!("{}/{}", memory_dir(&session, &state).unwrap_or_default(), title));
    ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
pub struct MemorySearchRequest {
    keyword: String,
}

pub async fn memory_search(req: HttpRequest, state: web::Data<AppState>, body: web::Json<MemorySearchRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let root = match memory_root(&session, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let items = memory_index_items(&session, &state, &root);
    let keyword = body.keyword.trim().to_lowercase();
    let mut hits = Vec::new();
    for item in &items {
        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let path = memory_content_path(&root, item);
        let text = std::fs::read_to_string(path).unwrap_or_default().to_lowercase();
        if keyword.is_empty() || title.to_lowercase().contains(&keyword) || text.contains(&keyword) {
            hits.push(json!({
                "title": title,
                "updated_at": item.get("updated_at").cloned().unwrap_or(Value::Null),
                "summary": text.chars().take(120).collect::<String>(),
            }));
        }
        if hits.len() >= 50 {
            break;
        }
    }
    ok(json!({ "items": hits }))
}
// ---------- 通知 ----------

#[derive(Deserialize)]
pub struct NotifyRequest {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    level: String,
}

pub async fn notify(req: HttpRequest, state: web::Data<AppState>, body: web::Json<NotifyRequest>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let title = body.title.trim();
    if title.is_empty() {
        return fail("PARAM_INVALID");
    }
    let level = match body.level.as_str() {
        "warn" => "warn",
        "error" => "error",
        _ => "info",
    };
    match state.ai.notify.push(crate::ai::notify::NotifyInput {
        user_id: &session.conn.user_id,
        source_kind: "client",
        source_id: Some(&session.conn.id),
        source_name: &session.conn.client_name,
        level,
        title,
        body: &body.body,
        link: None,
    }) {
        Ok(id) => {
            session.record(&state, "notify", title);
            ok(json!({ "id": id }))
        }
        Err(e) if e == "NOTIFY_RATE_LIMITED" => fail("NOTIFY_RATE_LIMITED"),
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/notify", &e),
    }
}

// ---------- 应用提交 ----------

fn read_meta(dir: &Path) -> Option<registry::AppMeta> {
    std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

pub struct PreparedPackage {
    root: PathBuf,
    staging: PathBuf,
    manifest: crate::apps::manifest::Manifest,
    meta: registry::AppMeta,
}

async fn read_zip_fields(req: &HttpRequest, state: &AppState, payload: &mut actix_multipart::Multipart) -> Result<PreparedPackage, HttpResponse> {
    use futures_util::StreamExt;
    let token = extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    if state.ai.authenticate(&token).is_none() {
        return Err(unauthorized());
    }
    let _ = state;

    let staging = registry::work_root().join(".bf-tmp").join(uuid::Uuid::new_v4().to_string());
    if std::fs::create_dir_all(&staging).is_err() {
        return Err(fail("CREATE_TEMP_FILE_FAILED"));
    }
    let zip_path = staging.join("package.zip");
    let mut written = false;
    while let Some(field) = payload.next().await {
        let mut field = match field {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(fail("MULTIPART_PARSE_ERROR"));
            }
        };
        use std::io::Write;
        let mut file = match std::fs::File::create(&zip_path) {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(fail("CREATE_TEMP_FILE_FAILED"));
            }
        };
        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(bytes) => {
                    if file.write_all(&bytes).is_err() {
                        let _ = std::fs::remove_dir_all(&staging);
                        return Err(fail("FILE_WRITE_ERROR"));
                    }
                }
                Err(_) => {
                    let _ = std::fs::remove_dir_all(&staging);
                    return Err(fail("MULTIPART_PARSE_ERROR"));
                }
            }
        }
        written = true;
        break;
    }
    if !written {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(fail("NO_FILE_UPLOADED"));
    }

    let extract = staging.join("extract");
    if registry::extract_zip(&zip_path, &extract).is_err() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(fail("INVALID_FILE_DATA"));
    }
    let root = if extract.join("app.json").is_file() {
        extract.clone()
    } else {
        let mut found = None;
        if let Ok(entries) = std::fs::read_dir(&extract) {
            for entry in entries.flatten() {
                if entry.path().is_dir() && entry.path().join("app.json").is_file() {
                    found = Some(entry.path());
                    break;
                }
            }
        }
        match found {
            Some(p) => p,
            None => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(fail("APP_JSON_MISSING"));
            }
        }
    };
    let manifest = std::fs::read_to_string(root.join("app.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<crate::apps::manifest::Manifest>(&t).ok());
    let manifest = match manifest {
        Some(m) => m,
        None => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(fail("APP_JSON_INVALID"));
        }
    };
    let errors = manifest.validate(&root);
    if !errors.is_empty() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(HttpResponse::Ok().json(json!({ "success": false, "fail_code": "APP_JSON_INVALID", "errors": errors })));
    }
    let meta = read_meta(&root).unwrap_or_default();
    Ok(PreparedPackage { root, staging, manifest, meta })
}

fn user_is_admin(state: &AppState, user_id: &str) -> bool {
    state
        .ai
        .models
        .user_model
        .get_user_full(user_id)
        .ok()
        .flatten()
        .map(|user| user.is_admin)
        .unwrap_or(false)
}

fn new_meta(app_id: &str, version: &str, revision: u64, conn: &crate::models::AiConnection) -> registry::AppMeta {
    registry::AppMeta {
        app_id: app_id.to_string(),
        version: version.to_string(),
        revision,
        submitted_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        source: registry::SOURCE_APP.to_string(),
        connection_id: Some(conn.id.clone()),
        client_name: Some(conn.client_name.clone()),
        builtin: false,
    }
}

fn dev_flag(query: &HashMap<String, String>) -> bool {
    query.get("dev").map(|v| v == "1" || v == "true").unwrap_or(false)
}

fn start_dev_session(
    state: &AppState,
    conn: &crate::models::AiConnection,
    app_id: &str,
    target: &str,
) -> Result<(), String> {
    let package = crate::handlers::apps::dev_package(app_id, target)?;
    crate::handlers::apps::ensure_dev_dirs(app_id, &package.record.manifest.dirs)?;
    let revision = format!("{}", chrono::Utc::now().timestamp_millis());
    state
        .ai
        .models
        .dev_session_model
        .upsert(app_id, &conn.user_id, Some(&conn.id), target, &revision)?;
    let _ = state.ai.models.dev_data_model.touch(app_id);
    state.apps.stop_dev_runtime(app_id, &conn.user_id);
    state.ai.models.dev_session_model.set_running(app_id, false)?;
    Ok(())
}

pub async fn app_submit(
    req: HttpRequest,
    state: web::Data<AppState>,
    query: web::Query<HashMap<String, String>>,
    mut payload: actix_multipart::Multipart,
) -> HttpResponse {
    let token = extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    let conn = match state.ai.authenticate(&token) {
        Some(c) => c,
        None => return unauthorized(),
    };
    if !user_is_admin(&state, &conn.user_id) {
        return fail("APP_FORBIDDEN");
    }
    let dev = dev_flag(&query);
    let prepared = match read_zip_fields(&req, &state, &mut payload).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let app_id = if prepared.meta.app_id.is_empty() {
        prepared
            .manifest
            .name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string()
    } else {
        prepared.meta.app_id.clone()
    };
    let app_id = if registry::valid_app_id(&app_id) {
        app_id
    } else {
        format!("app-{}", uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect::<String>())
    };

    let existing = registry::load(&app_id);
    let mut final_app_id = app_id.clone();

    if let Some(record) = existing {
        let owner = record.meta.connection_id.clone();
        if owner.as_deref() != Some(conn.id.as_str()) {
            let occupying = record
                .meta
                .client_name
                .clone()
                .unwrap_or_else(|| "未知客户端".to_string());
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return fail_detail("APP_ID_TAKEN", &format!("app_id 已被 {} 占用", occupying));
        }
        if record.is_builtin() {
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return fail("BUILTIN_APP_PROTECTED");
        }
        if state.apps.status_of(&record.app_id) == "active" {
            let pending_dir = record.dir.join("pending");
            let _ = std::fs::remove_dir_all(&pending_dir);
            if let Err(e) = registry::copy_package(&prepared.root, &pending_dir) {
                let _ = std::fs::remove_dir_all(&prepared.staging);
                return crate::handlers::response::internal_error_response("/api/skill/app/submit", &e);
            }
            let meta = new_meta(&record.app_id, &prepared.manifest.version, record.revision().saturating_add(1), &conn);
            let _ = registry::write_meta(&pending_dir, &meta);
            let _ = std::fs::remove_dir_all(&prepared.staging);
            if dev {
                if let Err(code) = start_dev_session(&state, &conn, &record.app_id, "pending") {
                    return fail(&code);
                }
            }
            state.ai.models.activity_model.insert(
                &conn.user_id,
                Some(&conn.id),
                Some(&record.app_id),
                "submitApp",
                Some(&record.app_id),
                "success",
                None,
            );
            return HttpResponse::Created().json(json!({
                "success": true,
                "data": { "app_id": record.app_id, "status": if dev { "dev" } else { "update_pending" } }
            }));
        }
        let _ = registry::backup_current(&record.dir);
        let _ = registry::clear_dir(&record.dir, &["pending", "backup"]);
        if let Err(e) = registry::copy_package(&prepared.root, &record.dir) {
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return crate::handlers::response::internal_error_response("/api/skill/app/submit", &e);
        }
        let meta = new_meta(&record.app_id, &prepared.manifest.version, record.revision().saturating_add(1), &conn);
        let _ = registry::write_meta(&record.dir, &meta);
        let _ = std::fs::remove_dir_all(&prepared.staging);
        if dev {
            if let Err(code) = start_dev_session(&state, &conn, &record.app_id, "root") {
                return fail(&code);
            }
        }
        state.ai.models.activity_model.insert(
            &conn.user_id,
            Some(&conn.id),
            Some(&record.app_id),
            "submitApp",
            Some(&record.app_id),
            "success",
            None,
        );
        return HttpResponse::Created().json(json!({
            "success": true,
            "data": { "app_id": record.app_id, "status": if dev { "dev" } else { "pending" } }
        }));
    }

    let target = registry::apps_root().join(&final_app_id);
    if let Err(e) = registry::copy_package(&prepared.root, &target) {
        let _ = std::fs::remove_dir_all(&prepared.staging);
        return crate::handlers::response::internal_error_response("/api/skill/app/submit", &e);
    }
    let meta = new_meta(&final_app_id, &prepared.manifest.version, 1, &conn);
    let _ = registry::write_meta(&target, &meta);
    let _ = std::fs::remove_dir_all(&prepared.staging);
    if dev {
        if let Err(code) = start_dev_session(&state, &conn, &final_app_id, "root") {
            return fail(&code);
        }
    }
    state.ai.models.activity_model.insert(
        &conn.user_id,
        Some(&conn.id),
        Some(&final_app_id),
        "submitApp",
        Some(&final_app_id),
        "success",
        None,
    );
    if !registry::valid_app_id(&final_app_id) {
        final_app_id = app_id;
    }
    HttpResponse::Created().json(json!({
        "success": true,
        "data": { "app_id": final_app_id, "status": if dev { "dev" } else { "pending" } }
    }))
}

#[derive(Deserialize)]
pub struct AppIdReq {
    app_id: String,
}

pub async fn app_list(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let records = registry::scan();
    let prefs = state.ai.models.pref_model.list(&session.conn.user_id).unwrap_or_default();
    let mut items = Vec::new();

    for record in &records {
        if state.apps.status_of(&record.app_id) != "active" {
            continue;
        }
        let pref = prefs.iter().find(|p| p.app_id == record.app_id);
        let enabled = match pref {
            Some(p) => p.enabled,
            None => false,
        };
        let bindings = state
            .ai
            .models
            .binding_model
            .list(&session.conn.user_id, &record.app_id)
            .unwrap_or_default();
        let dirs: Vec<Value> = record
            .manifest
            .dirs
            .iter()
            .map(|d| json!({ "key": d.key, "name": d.name, "required": d.required }))
            .collect();
        let bound_dirs: Vec<Value> = bindings
            .iter()
            .map(|b| json!({ "key": b.dir_key, "path": b.path }))
            .collect();
        let dir_ready = record
            .manifest
            .dirs
            .iter()
            .filter(|d| d.required)
            .all(|d| bindings.iter().any(|b| b.dir_key == d.key && !b.path.trim().is_empty()));

        items.push(json!({
            "app_id": record.app_id,
            "name": record.manifest.name,
            "description": record.manifest.description,
            "version": record.effective_version(),
            "form": record.manifest.form,
            "render": record.manifest.render_mode(),
            "cli": record.manifest.cli.iter().map(|c| json!({
                "name": c.name,
                "description": c.description,
                "input": c.input,
            })).collect::<Vec<_>>(),
            "origin": if record.is_builtin() { "builtin" } else { "custom" },
            "enabled": enabled,
            "update_pending": record.pending.is_some(),
            "dirs": dirs,
            "bound_dirs": bound_dirs,
            "dir_ready": dir_ready,
            "page": if record.manifest.form == "static" { json!(crate::apps::pages::page_url_for(&record)) } else { Value::Null },
        }));
    }

    ok(json!({ "items": items }))
}

#[derive(Deserialize)]
pub struct AppCallRequest {
    pub app_id: String,
    pub method: String,
    #[serde(default)]
    pub payload: Value,
}

/// `POST /api/skill/app/call`：让 Agent 用 CLI 调用已启用应用的导出函数。
pub async fn app_call(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<AppCallRequest>,
) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let app_id = body.app_id.trim();
    let method = body.method.trim();
    if app_id.is_empty() {
        return fail("APP_NOT_FOUND");
    }
    if method.is_empty()
        || !method.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
        || !method.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return fail("APP_METHOD_INVALID");
    }
    let record = match registry::load(app_id) {
        Some(r) => r,
        None => return fail("APP_NOT_FOUND"),
    };
    if !state.apps.is_active(app_id) {
        return fail("APP_NOT_AVAILABLE");
    }
    let enabled = state
        .ai
        .models
        .pref_model
        .list(&session.conn.user_id)
        .unwrap_or_default()
        .iter()
        .find(|p| p.app_id == app_id)
        .map(|p| p.enabled)
        .unwrap_or(false);
    if !enabled {
        return fail("APP_NOT_ENABLED");
    }
    if !record.manifest.cli.is_empty()
        && !record.manifest.cli.iter().any(|decl| decl.name == method)
    {
        return fail("APP_METHOD_INVALID");
    }
    let mut dirs = state.apps.bindings_for(&session.conn.user_id, app_id);
    dirs.retain(|key, _| record.manifest.dirs.iter().any(|d| &d.key == key));
    let missing: Vec<String> = record
        .manifest
        .dirs
        .iter()
        .filter(|d| d.required && !dirs.contains_key(&d.key))
        .map(|d| d.key.clone())
        .collect();
    if !missing.is_empty() {
        return fail("APP_NO_DATA_DIR");
    }
    crate::handlers::apps::execute_app_method(
        &state,
        app_id,
        &session.conn.user_id,
        method,
        &record,
        dirs,
        body.payload.clone(),
        false,
        None,
    )
    .await
}

pub async fn app_status(req: HttpRequest, state: web::Data<AppState>, body: web::Json<AppIdReq>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let record = match registry::load(&body.app_id) {
        Some(r) => r,
        None => return fail("APP_NOT_FOUND"),
    };
    let status = state.apps.status_of(&record.app_id);
    let status = if status == "active" || status == "offline" { status } else { "pending".to_string() };
    let dev = state.ai.models.dev_session_model.get(&record.app_id).ok().flatten();
    let page = if dev.is_some() {
        format!("/api/dev-apps/{}/site/", record.app_id)
    } else if record.manifest.form == "static" {
        crate::apps::pages::page_url_for(&record)
    } else {
        String::new()
    };
    let status = if let Some(_session) = &dev {
        if status == "active" { status } else { "dev".to_string() }
    } else {
        status
    };
    let dev_json = dev.map(|s| json!({
        "running": s.running,
        "available": state.ai.models.dev_session_model.is_available(&record.app_id).unwrap_or(false),
        "target": s.target,
        "ttl_minutes": s.ttl_minutes,
        "last_access_at": s.last_access_at,
    }));
    ok(json!({
        "app_id": record.app_id,
        "name": record.manifest.name,
        "version": record.effective_version(),
        "status": status,
        "form": record.manifest.form,
        "update_pending": record.pending.is_some(),
        "dev": dev_json,
        "cli": record.manifest.cli.iter().map(|c| json!({
            "name": c.name,
            "description": c.description,
            "input": c.input,
        })).collect::<Vec<_>>(),
        "dirs": record.manifest.dirs.iter().map(|d| json!({ "key": d.key, "name": d.name })).collect::<Vec<_>>(),
        "bound_dirs": state.ai.models.binding_model.list(&session.conn.user_id, &record.app_id).unwrap_or_default().iter().map(|b| json!({ "key": b.dir_key, "path": b.path })).collect::<Vec<_>>(),
        "page": if page.is_empty() { Value::Null } else { json!(page) },
        "tunnels": record.manifest.tunnels.iter().map(|t| json!({ "name": t.name, "type": t.r#type, "online": state.apps.tunnels.is_online(&record.app_id, &t.name, false) })).collect::<Vec<_>>(),
    }))
}

pub async fn app_update(
    req: HttpRequest,
    state: web::Data<AppState>,
    query: web::Query<HashMap<String, String>>,
    mut payload: actix_multipart::Multipart,
) -> HttpResponse {
    let token = extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    let conn = match state.ai.authenticate(&token) {
        Some(c) => c,
        None => return unauthorized(),
    };
    if !user_is_admin(&state, &conn.user_id) {
        return fail("APP_FORBIDDEN");
    }
    let dev = dev_flag(&query);
    let prepared = match read_zip_fields(&req, &state, &mut payload).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let app_id = if prepared.meta.app_id.is_empty() {
        prepared.manifest.name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>()
    } else {
        prepared.meta.app_id.clone()
    };
    let record = match registry::load(&app_id) {
        Some(r) => r,
        None => {
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return fail("APP_NOT_FOUND");
        }
    };
    if record.is_builtin() {
        let _ = std::fs::remove_dir_all(&prepared.staging);
        return fail("BUILTIN_APP_PROTECTED");
    }
    let is_active = state.apps.is_active(&record.app_id);
    let dev_root = dev && !is_active;
    let pending_dir = record.dir.join("pending");
    if dev_root {
        let _ = std::fs::remove_dir_all(&pending_dir);
        if let Err(e) = registry::clear_dir(&record.dir, &["meta.json", "backup", "pending"]) {
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return crate::handlers::response::internal_error_response("/api/skill/app/update", &e);
        }
        if let Err(e) = registry::copy_package(&prepared.root, &record.dir) {
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return crate::handlers::response::internal_error_response("/api/skill/app/update", &e);
        }
        let meta = new_meta(&record.app_id, &prepared.manifest.version, record.revision().saturating_add(1), &conn);
        let _ = registry::write_meta(&record.dir, &meta);
        let _ = std::fs::remove_dir_all(&prepared.staging);
        if let Err(code) = start_dev_session(&state, &conn, &record.app_id, "root") {
            return fail(&code);
        }
    } else {
        let _ = std::fs::remove_dir_all(&pending_dir);
        if let Err(e) = registry::copy_package(&prepared.root, &pending_dir) {
            let _ = std::fs::remove_dir_all(&prepared.staging);
            return crate::handlers::response::internal_error_response("/api/skill/app/update", &e);
        }
        let meta = new_meta(&record.app_id, &prepared.manifest.version, record.revision().saturating_add(1), &conn);
        let _ = registry::write_meta(&pending_dir, &meta);
        let _ = std::fs::remove_dir_all(&prepared.staging);
        if dev {
            if let Err(code) = start_dev_session(&state, &conn, &record.app_id, "pending") {
                return fail(&code);
            }
        }
    }

    state.ai.models.activity_model.insert(
        &conn.user_id,
        Some(&conn.id),
        Some(&record.app_id),
        "submitApp",
        Some(&record.app_id),
        "success",
        None,
    );
    HttpResponse::Created().json(json!({
        "success": true,
        "data": { "app_id": record.app_id, "status": if dev { "dev" } else { "update_pending" } }
    }))
}

pub async fn app_source(req: HttpRequest, state: web::Data<AppState>, body: web::Json<AppIdReq>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    if let Some(resp) = session.require_admin(&state) {
        return resp;
    }
    let record = match registry::load(&body.app_id) {
        Some(r) => r,
        None => return fail("APP_NOT_FOUND"),
    };
    if record.is_builtin() {
        return fail("BUILTIN_APP_PROTECTED");
    }
    let mut buffer: Vec<u8> = Vec::new();
    {
        use std::io::Write;
        use zip::write::FileOptions;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buffer));
        let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (rel, path) in registry::package_entries(&record.dir) {
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            if writer.start_file(rel, options).is_err() {
                continue;
            }
            let _ = writer.write_all(&data);
        }
        let _ = writer.finish();
    }
    HttpResponse::Ok()
        .content_type("application/zip")
        .insert_header(("Content-Disposition", format!("attachment; filename=\"{}.zip\"", record.app_id)))
        .body(buffer)
}

#[derive(Deserialize)]
pub struct AppLogsReq {
    app_id: String,
    #[serde(default)]
    user: String,
    #[serde(default)]
    limit: i64,
    #[serde(default)]
    cursor: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    source: String,
}

pub async fn app_logs(req: HttpRequest, state: web::Data<AppState>, body: web::Json<AppLogsReq>) -> HttpResponse {
    let session = match SkillSession::load(&req, &state, None) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let limit = if body.limit <= 0 { 50 } else { body.limit.min(200) };
    let offset = body.cursor.parse::<i64>().unwrap_or(0);
    let is_admin = session.is_admin(&state);
    if !is_admin && !body.user.trim().is_empty() {
        return fail("APP_FORBIDDEN");
    }
    let user_filter = if is_admin && !body.user.trim().is_empty() {
        Some(body.user.trim())
    } else if is_admin {
        None
    } else {
        Some(session.conn.user_id.as_str())
    };
    let rows = state.ai.models.app_log_model.list(
        &body.app_id,
        user_filter,
        if body.level.is_empty() { None } else { Some(body.level.as_str()) },
        if body.source.is_empty() { None } else { Some(body.source.as_str()) },
        None,
        limit,
        offset,
    );
    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .map(|l| {
                    json!({
                        "id": l.id,
                        "app_id": body.app_id,
                        "time": l.created_at,
                        "source": l.source,
                        "source_name": l.source_name,
                        "level": l.level,
                        "message": l.message,
                        "duration_ms": l.duration_ms,
                        "detail": l.detail,
                    })
                })
                .collect();
            let next_cursor = if items.len() as i64 == limit { (offset + limit).to_string() } else { String::new() };
            ok(json!({ "items": items, "next_cursor": next_cursor }))
        }
        Err(e) => crate::handlers::response::internal_error_response("/api/skill/app/logs", &e),
    }
}

// ---------- 文档 ----------

pub async fn docs_install() -> HttpResponse {
    HttpResponse::Ok().content_type("text/markdown; charset=utf-8").body(SKILL_INSTALL_DOC)
}

pub async fn docs_skill() -> HttpResponse {
    HttpResponse::Ok().content_type("text/markdown; charset=utf-8").body(SKILL_PACKAGE_DOC)
}

pub async fn docs_app() -> HttpResponse {
    HttpResponse::Ok().content_type("text/markdown; charset=utf-8").body(SKILL_APP_DOC)
}

pub async fn docs_skin() -> HttpResponse {
    HttpResponse::Ok().content_type("text/markdown; charset=utf-8").body(SKILL_SKIN_DOC)
}

pub async fn docs_cli() -> HttpResponse {
    HttpResponse::Ok().content_type("text/x-python; charset=utf-8").body(SKILL_CLI)
}

pub async fn docs_cli_download() -> HttpResponse {
    HttpResponse::Ok()
        .content_type("application/octet-stream")
        .insert_header(("Content-Disposition", "attachment; filename=\"cli.py\""))
        .body(SKILL_CLI)
}
