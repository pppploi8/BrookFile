use crate::ai::extract_bearer;
use crate::app_state::AppState;
use crate::handlers::response::check_admin;
use crate::skins::{self, SkinManifest, SkinMeta};
use actix_web::{web, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

fn ok(data: Value) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "success": true, "data": data }))
}

fn fail(code: &str) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "success": false, "fail_code": code }))
}

fn revision_of(meta: &SkinMeta) -> u64 {
    meta.revision.max(1)
}

fn package_json(skin_id: &str, target: &str, manifest: &SkinManifest, meta: &SkinMeta, has_active: bool, has_pending: bool, is_active: bool) -> Value {
    let base_url = format!("/api/skins/files/{}/{}", skin_id, target);
    let rev = revision_of(meta);
    let style = manifest.style.trim_start_matches("./");
    let style_url = format!("{}/{}?v={}", base_url, style, rev);
    let script_urls: Vec<String> = manifest
        .scripts
        .iter()
        .map(|script| format!("{}/{}?v={}", base_url, script.trim_start_matches("./"), rev))
        .collect();
    json!({
        "id": skin_id,
        "target": target,
        "name": manifest.name,
        "version": manifest.version,
        "description": manifest.description,
        "author": manifest.author,
        "style": manifest.style,
        "scripts": manifest.scripts,
        "revision": rev,
        "base_url": base_url,
        "style_url": style_url,
        "script_urls": script_urls,
        "submitted_at": meta.submitted_at,
        "client_name": meta.client_name,
        "has_active": has_active,
        "has_pending": has_pending,
        "is_active": is_active,
    })
}

fn package_brief(manifest: &SkinManifest, meta: &SkinMeta) -> Value {
    json!({
        "name": manifest.name,
        "version": manifest.version,
        "description": manifest.description,
        "author": manifest.author,
        "revision": revision_of(meta),
        "submitted_at": meta.submitted_at,
        "client_name": meta.client_name,
    })
}

fn list_payload() -> Value {
    let current = skins::active_skin_id();
    let records = skins::scan();
    let items: Vec<Value> = records
        .iter()
        .map(|record| {
            let is_active = current.as_deref() == Some(record.id.as_str());
            let display = record
                .pending
                .as_ref()
                .or(record.active.as_ref())
                .expect("skin package exists");
            json!({
                "id": record.id,
                "name": display.manifest.name,
                "description": display.manifest.description,
                "author": display.manifest.author,
                "is_active": is_active,
                "has_active": record.active.is_some(),
                "has_pending": record.pending.is_some(),
                "active": record.active.as_ref().map(|pkg| package_brief(&pkg.manifest, &pkg.meta)),
                "pending": record.pending.as_ref().map(|pkg| package_brief(&pkg.manifest, &pkg.meta)),
                "preview_url": format!(
                    "/skins/preview/{}?target={}",
                    record.id,
                    if record.pending.is_some() { "pending" } else { "active" }
                ),
            })
        })
        .collect();
    json!({ "items": items, "current": current })
}

pub async fn list(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    if let Err(resp) = crate::handlers::response::get_current_user_id(&req, &state) {
        return resp;
    }
    ok(list_payload())
}

pub async fn state(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    if let Err(resp) = crate::handlers::response::get_current_user_id(&req, &state) {
        return resp;
    }
    let current = skins::active_skin_id();
    let skin = current.as_deref().and_then(|id| skins::load(id)).and_then(|record| {
        let active = record.active?;
        Some(package_json(&record.id, "active", &active.manifest, &active.meta, true, record.pending.is_some(), true))
    });
    ok(json!({ "active": current, "skin": skin }))
}

#[derive(Deserialize)]
pub struct SkinReq {
    #[serde(default, alias = "id")]
    skin_id: String,
    #[serde(default)]
    target: String,
}

pub async fn detail(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SkinReq>) -> HttpResponse {
    if let Err(resp) = crate::handlers::response::get_current_user_id(&req, &state) {
        return resp;
    }
    let skin_id = body.skin_id.trim();
    let record = match skins::load(skin_id) {
        Some(r) => r,
        None => return fail("SKIN_NOT_FOUND"),
    };
    let want_pending = if body.target.is_empty() {
        record.pending.is_some()
    } else {
        body.target == "pending"
    };
    let (target, pkg) = if want_pending {
        match record.pending.as_ref() {
            Some(pkg) => ("pending", pkg),
            None => return fail("SKIN_TARGET_NOT_FOUND"),
        }
    } else {
        match record.active.as_ref() {
            Some(pkg) => ("active", pkg),
            None => return fail("SKIN_TARGET_NOT_FOUND"),
        }
    };
    let is_active = target == "active" && skins::active_skin_id().as_deref() == Some(record.id.as_str());
    ok(package_json(
        &record.id,
        target,
        &pkg.manifest,
        &pkg.meta,
        record.active.is_some(),
        record.pending.is_some(),
        is_active,
    ))
}

pub async fn accept(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SkinReq>) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    match skins::accept_pending(body.skin_id.trim()) {
        Ok(()) => ok(json!({ "accepted": true })),
        Err(code) => fail(&code),
    }
}

pub async fn reject(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SkinReq>) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    match skins::reject_pending(body.skin_id.trim()) {
        Ok(()) => ok(json!({ "rejected": true })),
        Err(code) => fail(&code),
    }
}

pub async fn activate(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SkinReq>) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    let skin_id = body.skin_id.trim();
    let target = if skin_id.is_empty() { None } else { Some(skin_id) };
    match skins::set_active_skin(target) {
        Ok(()) => ok(json!({ "active": target })),
        Err(code) => fail(&code),
    }
}

pub async fn delete(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SkinReq>) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    match skins::delete_skin(body.skin_id.trim()) {
        Ok(()) => ok(json!({ "deleted": true })),
        Err(code) => fail(&code),
    }
}

fn mime_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

fn serve_file(skin_id: &str, target: &str, tail: &str) -> HttpResponse {
    if target != "active" && target != "pending" {
        return HttpResponse::NotFound().finish();
    }
    let package = match skins::package_dir(skin_id, target) {
        Some(dir) => dir,
        None => return HttpResponse::NotFound().finish(),
    };
    let relative = if tail.trim().is_empty() { "skin.json" } else { tail };
    let normalized = relative.replace('\\', "/");
    let first_segment = normalized.split('/').find(|s| !s.is_empty() && *s != ".").unwrap_or("");
    if matches!(first_segment, "backup" | "pending" | "meta.json") {
        return HttpResponse::NotFound().finish();
    }
    let file = match skins::safe_join(&package, relative) {
        Some(path) if path.is_file() => path,
        _ => return HttpResponse::NotFound().finish(),
    };
    match std::fs::read(&file) {
        Ok(bytes) => HttpResponse::Ok()
            .content_type(mime_type(relative))
            .insert_header(("Cache-Control", "no-store"))
            .body(bytes),
        Err(_) => HttpResponse::NotFound().finish(),
    }
}

pub async fn files_root(path: web::Path<(String, String)>) -> HttpResponse {
    let (skin_id, target) = path.into_inner();
    serve_file(&skin_id, &target, "")
}

pub async fn files_tail(path: web::Path<(String, String, String)>) -> HttpResponse {
    let (skin_id, target, tail) = path.into_inner();
    serve_file(&skin_id, &target, &tail)
}

fn skill_conn(req: &HttpRequest, state: &AppState) -> Result<crate::models::AiConnection, HttpResponse> {
    let token = extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    state.ai.authenticate(&token).ok_or_else(|| {
        HttpResponse::Unauthorized().json(json!({ "success": false, "fail_code": "NOT_LOGGED_IN" }))
    })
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

pub async fn skill_list(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    if let Err(resp) = skill_conn(&req, &state) {
        return resp;
    }
    ok(list_payload())
}

pub async fn skill_status(req: HttpRequest, state: web::Data<AppState>, body: web::Json<SkinReq>) -> HttpResponse {
    if let Err(resp) = skill_conn(&req, &state) {
        return resp;
    }
    let skin_id = body.skin_id.trim();
    let record = match skins::load(skin_id) {
        Some(r) => r,
        None => return fail("SKIN_NOT_FOUND"),
    };
    let payload = json!({
        "skin_id": record.id,
        "has_active": record.active.is_some(),
        "has_pending": record.pending.is_some(),
        "is_active": skins::active_skin_id().as_deref() == Some(record.id.as_str()),
        "active": record.active.as_ref().map(|pkg| package_json(&record.id, "active", &pkg.manifest, &pkg.meta, true, record.pending.is_some(), false)),
        "pending": record.pending.as_ref().map(|pkg| package_json(&record.id, "pending", &pkg.manifest, &pkg.meta, record.active.is_some(), true, false)),
    });
    ok(payload)
}

fn find_skin_root(extract: &Path) -> Option<std::path::PathBuf> {
    if extract.join("skin.json").is_file() {
        return Some(extract.to_path_buf());
    }
    if let Ok(entries) = std::fs::read_dir(extract) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("skin.json").is_file() {
                return Some(path);
            }
        }
    }
    None
}

pub async fn skill_submit(
    req: HttpRequest,
    state: web::Data<AppState>,
    mut payload: actix_multipart::Multipart,
) -> HttpResponse {
    let conn = match skill_conn(&req, &state) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    if !user_is_admin(&state, &conn.user_id) {
        return fail("SKIN_FORBIDDEN");
    }
    use futures_util::StreamExt;
    use std::io::Write;

    let staging = crate::apps::registry::work_root()
        .join(".bf-tmp")
        .join(uuid::Uuid::new_v4().to_string());
    if std::fs::create_dir_all(&staging).is_err() {
        return fail("CREATE_TEMP_FILE_FAILED");
    }
    let zip_path = staging.join("package.zip");
    let mut written = false;
    while let Some(field) = payload.next().await {
        let mut field = match field {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return fail("MULTIPART_PARSE_ERROR");
            }
        };
        let mut file = match std::fs::File::create(&zip_path) {
            Ok(f) => f,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return fail("CREATE_TEMP_FILE_FAILED");
            }
        };
        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(bytes) => {
                    if file.write_all(&bytes).is_err() {
                        let _ = std::fs::remove_dir_all(&staging);
                        return fail("FILE_WRITE_ERROR");
                    }
                }
                Err(_) => {
                    let _ = std::fs::remove_dir_all(&staging);
                    return fail("MULTIPART_PARSE_ERROR");
                }
            }
        }
        written = true;
        break;
    }
    if !written {
        let _ = std::fs::remove_dir_all(&staging);
        return fail("NO_FILE_UPLOADED");
    }
    let extract = staging.join("extract");
    if let Err(code) = crate::apps::registry::extract_zip(&zip_path, &extract) {
        let _ = std::fs::remove_dir_all(&staging);
        return fail(if code == "PACKAGE_TOO_LARGE" { "SKIN_PACKAGE_TOO_LARGE" } else { "INVALID_FILE_DATA" });
    }
    let root = match find_skin_root(&extract) {
        Some(p) => p,
        None => {
            let _ = std::fs::remove_dir_all(&staging);
            return fail("SKIN_JSON_MISSING");
        }
    };
    let manifest = std::fs::read_to_string(root.join("skin.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<SkinManifest>(&text).ok());
    let manifest = match manifest {
        Some(m) => m,
        None => {
            let _ = std::fs::remove_dir_all(&staging);
            return fail("SKIN_JSON_INVALID");
        }
    };
    let errors = manifest.validate(&root);
    if !errors.is_empty() {
        let _ = std::fs::remove_dir_all(&staging);
        return HttpResponse::Ok().json(json!({
            "success": false,
            "fail_code": "SKIN_JSON_INVALID",
            "errors": errors,
        }));
    }
    let skin_id = manifest.id.clone();
    let existing = skins::load(&skin_id);
    let had_active = existing.as_ref().map(|r| r.active.is_some()).unwrap_or(false);
    let revision = existing
        .as_ref()
        .and_then(|r| r.active.as_ref().or(r.pending.as_ref()))
        .map(|pkg| pkg.meta.revision)
        .unwrap_or(0)
        .saturating_add(1);
    let meta = SkinMeta {
        skin_id: skin_id.clone(),
        version: manifest.version.clone(),
        revision,
        submitted_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        connection_id: Some(conn.id.clone()),
        client_name: Some(conn.client_name.clone()),
    };
    if let Err(e) = skins::write_pending(&skin_id, &root, &meta) {
        let _ = std::fs::remove_dir_all(&staging);
        return crate::handlers::response::internal_error_response("/api/skill/skin/submit", &e);
    }
    let _ = std::fs::remove_dir_all(&staging);
    state.ai.models.activity_model.insert(
        &conn.user_id,
        Some(&conn.id),
        Some(&skin_id),
        "submitSkin",
        Some(&skin_id),
        "success",
        None,
    );
    HttpResponse::Created().json(json!({
        "success": true,
        "data": {
            "skin_id": skin_id,
            "status": if had_active { "update_pending" } else { "pending" },
            "target": "pending",
            "preview_url": format!("/skins/preview/{}?target=pending", skin_id),
        }
    }))
}

pub fn register(cfg: &mut web::ServiceConfig) {
    cfg.route("/api/skins/list", web::post().to(list))
        .route("/api/skins/state", web::post().to(state))
        .route("/api/skins/detail", web::post().to(detail))
        .route("/api/skins/accept", web::post().to(accept))
        .route("/api/skins/reject", web::post().to(reject))
        .route("/api/skins/activate", web::post().to(activate))
        .route("/api/skins/delete", web::post().to(delete))
        .route("/api/skins/files/{skin_id}/{target}", web::get().to(files_root))
        .route("/api/skins/files/{skin_id}/{target}/{tail:.*}", web::get().to(files_tail))
        .route("/api/skill/skin/list", web::post().to(skill_list))
        .route("/api/skill/skin/status", web::post().to(skill_status))
        .route("/api/skill/skin/submit", web::post().to(skill_submit));
}