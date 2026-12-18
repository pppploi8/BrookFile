use crate::ai::extract_bearer;
use crate::app_state::AppState;
use crate::handlers::response::{check_admin, get_user_root_path};
use crate::handlers::security::{is_path_under_root, is_safe_path};
use crate::skins::{self, SkinManifest, SkinMeta};
use actix_web::{web, HttpRequest, HttpResponse};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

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

#[derive(Deserialize)]
pub struct BackupAllRequest {
    dir: String,
}

#[derive(Deserialize)]
pub struct BackupInspectRequest {
    path: String,
}

#[derive(Deserialize)]
pub struct RestoreSkinsRequest {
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

fn archive_error(error: String) -> String {
    if error == "PACKAGE_TOO_LARGE" {
        "SKIN_PACKAGE_TOO_LARGE".to_string()
    } else {
        "SKIN_IMPORT_FAILED".to_string()
    }
}

fn temp_archive_dir() -> PathBuf {
    std::env::temp_dir().join(format!("brookfile-skin-archive-{}", uuid::Uuid::new_v4().simple()))
}

fn collect_skin_roots(dir: &Path, depth: usize, roots: &mut Vec<PathBuf>) {
    if dir.join("skin.json").is_file() {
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
        if name == "pending" || name == "backup" || name.starts_with('.') {
            continue;
        }
        collect_skin_roots(&path, depth + 1, roots);
    }
}

fn zip_skins(records: &[skins::SkinRecord], output: &mut Vec<u8>) -> Result<(), String> {
    use std::io::Write;
    use zip::write::FileOptions;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(output));
    let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for record in records {
        for (rel, path) in skins::package_entries(&record.dir) {
            let data = std::fs::read(&path).map_err(|e| e.to_string())?;
            let name = format!("{}/{}", record.id, rel);
            writer.start_file(name, options).map_err(|e| e.to_string())?;
            writer.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn inspect_skin_roots(roots: &[PathBuf]) -> Vec<Value> {
    let mut by_id = std::collections::BTreeMap::new();
    for root in roots {
        let manifest = match skins::package_manifest(root) {
            Some(manifest) => manifest,
            None => continue,
        };
        let id = match skins::package_skin_id(root) {
            Some(id) => id,
            None => continue,
        };
        if !manifest.validate(root).is_empty() {
            continue;
        }
        let exists = skins::skins_root().join(&id).is_dir();
        by_id.insert(
            id.clone(),
            json!({
                "id": id,
                "name": manifest.name,
                "version": manifest.version,
                "author": manifest.author,
                "description": manifest.description,
                "exists": exists,
            }),
        );
    }
    let mut items: Vec<Value> = by_id.into_values().collect();
    items.sort_by(|a, b| {
        let a = a.get("name").and_then(Value::as_str).unwrap_or("");
        let b = b.get("name").and_then(Value::as_str).unwrap_or("");
        a.cmp(b)
    });
    items
}

pub async fn export(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    let records: Vec<_> = skins::scan().into_iter().filter(|record| record.active.is_some()).collect();
    let mut buffer = Vec::new();
    if let Err(error) = zip_skins(&records, &mut buffer) {
        return crate::handlers::response::internal_error_response("/api/skins/export", &error);
    }
    HttpResponse::Ok()
        .content_type("application/zip")
        .insert_header(("Content-Disposition", "attachment; filename=\"skins.zip\""))
        .body(buffer)
}

pub async fn import(
    req: HttpRequest,
    state: web::Data<AppState>,
    mut payload: actix_multipart::Multipart,
) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    use futures_util::StreamExt;
    let staging = temp_archive_dir();
    if std::fs::create_dir_all(&staging).is_err() {
        return fail("SKIN_IMPORT_FAILED");
    }
    let zip_path = staging.join("package.zip");
    let mut written = false;
    while let Some(field) = payload.next().await {
        let mut field = match field {
            Ok(field) => field,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return fail("SKIN_IMPORT_FAILED");
            }
        };
        let filename = field
            .content_disposition()
            .get_filename()
            .map(|name| name.to_string())
            .unwrap_or_default();
        if filename.is_empty() {
            while let Some(chunk) = field.next().await {
                if chunk.is_err() {
                    let _ = std::fs::remove_dir_all(&staging);
                    return fail("SKIN_IMPORT_FAILED");
                }
            }
            continue;
        }
        let mut file = match std::fs::File::create(&zip_path) {
            Ok(file) => file,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&staging);
                return fail("SKIN_IMPORT_FAILED");
            }
        };
        use std::io::Write;
        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(bytes) => {
                    if file.write_all(&bytes).is_err() {
                        let _ = std::fs::remove_dir_all(&staging);
                        return fail("SKIN_IMPORT_FAILED");
                    }
                }
                Err(_) => {
                    let _ = std::fs::remove_dir_all(&staging);
                    return fail("SKIN_IMPORT_FAILED");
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
    let result = (|| -> Result<Value, String> {
        let extract_dir = staging.join("extract");
        std::fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        crate::apps::registry::extract_zip(&zip_path, &extract_dir).map_err(archive_error)?;
        let mut roots = Vec::new();
        collect_skin_roots(&extract_dir, 0, &mut roots);
        let mut packages: Vec<(String, PathBuf, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for root in roots {
            let manifest = skins::package_manifest(&root).ok_or_else(|| "SKIN_JSON_INVALID".to_string())?;
            let id = manifest.id.clone();
            if !skins::valid_skin_id(&id) || !manifest.validate(&root).is_empty() {
                return Err("SKIN_JSON_INVALID".to_string());
            }
            if !seen.insert(id.clone()) {
                return Err("DUPLICATE_SKIN_ID".to_string());
            }
            if skins::skins_root().join(&id).is_dir() {
                return Err("SKIN_ID_TAKEN".to_string());
            }
            packages.push((id, root, manifest.name));
        }
        if packages.is_empty() {
            return Err("SKIN_IMPORT_FAILED".to_string());
        }
        let mut imported = Vec::new();
        for (id, root, name) in packages {
            skins::install_package(&root, &id, false)?;
            imported.push(json!({ "id": id, "name": name }));
        }
        Ok(json!({ "imported": imported, "count": imported.len() }))
    })();
    let _ = std::fs::remove_dir_all(&staging);
    match result {
        Ok(data) => ok(data),
        Err(code) => fail(&code),
    }
}

pub async fn backup_all(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<BackupAllRequest>,
) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    let root = match get_user_root_path(&req, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let dir = match selected_user_path(&root, &body.dir) {
        Some(path) => path,
        None => return fail("INVALID_PATH"),
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return fail("BACKUP_FAILED");
    }
    let records: Vec<_> = skins::scan().into_iter().filter(|record| record.active.is_some()).collect();
    if records.is_empty() {
        return fail("NO_SKINS");
    }
    let mut buffer = Vec::new();
    if let Err(error) = zip_skins(&records, &mut buffer) {
        return crate::handlers::response::internal_error_response("/api/skins/backup_all", &error);
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = format!("skins-backup-{}.zip", stamp);
    let mut target = dir.join(&name);
    let mut index = 2;
    while target.exists() {
        name = format!("skins-backup-{}-{}.zip", stamp, index);
        target = dir.join(&name);
        index += 1;
    }
    if std::fs::write(&target, &buffer).is_err() {
        return fail("BACKUP_FAILED");
    }
    ok(json!({
        "file": name,
        "count": records.len(),
        "size": buffer.len(),
    }))
}

pub async fn backup_inspect(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<BackupInspectRequest>,
) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    let root = match get_user_root_path(&req, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let path = match selected_user_path(&root, &body.path) {
        Some(path) => path,
        None => return fail("INVALID_PATH"),
    };
    if !path.is_file() || path.extension().and_then(|ext| ext.to_str()).map(|ext| !ext.eq_ignore_ascii_case("zip")).unwrap_or(true) {
        return fail("SKIN_IMPORT_FAILED");
    }
    let temp = temp_archive_dir();
    let result = (|| -> Result<Vec<Value>, String> {
        let extract_dir = temp.join("extract");
        std::fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        crate::apps::registry::extract_zip(&path, &extract_dir).map_err(archive_error)?;
        let mut roots = Vec::new();
        collect_skin_roots(&extract_dir, 0, &mut roots);
        Ok(inspect_skin_roots(&roots))
    })();
    let _ = std::fs::remove_dir_all(&temp);
    match result {
        Ok(skins_found) if !skins_found.is_empty() => ok(json!({
            "file": path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            "skins": skins_found,
        })),
        Ok(_) => fail("NO_SKINS"),
        Err(code) => fail(&code),
    }
}

pub async fn restore(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<RestoreSkinsRequest>,
) -> HttpResponse {
    if let Err(resp) = check_admin(&req, &state) {
        return resp;
    }
    let root = match get_user_root_path(&req, &state) {
        Ok(root) => root,
        Err(resp) => return resp,
    };
    let path = match selected_user_path(&root, &body.path) {
        Some(path) => path,
        None => return fail("INVALID_PATH"),
    };
    let ids: Vec<String> = body.ids.iter().map(|id| id.trim().to_string()).collect();
    let mut unique = std::collections::HashSet::new();
    if ids.is_empty() || ids.iter().any(|id| !skins::valid_skin_id(id) || !unique.insert(id.clone())) {
        return fail("INVALID_PARAMETER");
    }
    if !path.is_file() || path.extension().and_then(|ext| ext.to_str()).map(|ext| !ext.eq_ignore_ascii_case("zip")).unwrap_or(true) {
        return fail("SKIN_IMPORT_FAILED");
    }
    let temp = temp_archive_dir();
    let result = (|| -> Result<Value, String> {
        let extract_dir = temp.join("extract");
        std::fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        crate::apps::registry::extract_zip(&path, &extract_dir).map_err(archive_error)?;
        let mut roots = Vec::new();
        collect_skin_roots(&extract_dir, 0, &mut roots);
        let mut by_id = std::collections::HashMap::new();
        for root in roots {
            if let Some(id) = skins::package_skin_id(&root) {
                by_id.insert(id, root);
            }
        }
        for id in &ids {
            let package_root = by_id.get(id).ok_or_else(|| "SKIN_NOT_FOUND".to_string())?;
            let manifest = skins::package_manifest(package_root).ok_or_else(|| "SKIN_JSON_INVALID".to_string())?;
            if manifest.id != *id || !manifest.validate(package_root).is_empty() {
                return Err("SKIN_JSON_INVALID".to_string());
            }
            if skins::skins_root().join(id).is_dir() && !body.overwrite {
                return Err("SKIN_ID_TAKEN".to_string());
            }
        }
        let mut restored = Vec::new();
        for id in &ids {
            let package_root = by_id.get(id).expect("validated package root");
            skins::install_package(package_root, id, body.overwrite)?;
            restored.push(json!({ "id": id }));
        }
        Ok(json!({ "restored": restored }))
    })();
    let _ = std::fs::remove_dir_all(&temp);
    match result {
        Ok(data) => ok(data),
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
        .route("/api/skins/export", web::post().to(export))
        .route("/api/skins/import", web::post().to(import))
        .route("/api/skins/backup_all", web::post().to(backup_all))
        .route("/api/skins/backup_inspect", web::post().to(backup_inspect))
        .route("/api/skins/restore", web::post().to(restore))
        .route("/api/skins/files/{skin_id}/{target}", web::get().to(files_root))
        .route("/api/skins/files/{skin_id}/{target}/{tail:.*}", web::get().to(files_tail))
        .route("/api/skill/skin/list", web::post().to(skill_list))
        .route("/api/skill/skin/status", web::post().to(skill_status))
        .route("/api/skill/skin/submit", web::post().to(skill_submit));
}