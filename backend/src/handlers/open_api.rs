use crate::ai::notify::NotifyInput;
use crate::ai::{extract_bearer, hash_token, new_token};
use crate::app_state::AppState;
use crate::apps::registry;
use crate::handlers::{fail_response, get_current_user_id, internal_error_response};
use crate::models::{OpenApiKey, OpenApiScope};
use actix_web::{web, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize)]
pub struct OpenEndpoint {
    pub kind: String,
    pub app_id: Option<String>,
    pub app_name: String,
    pub method: String,
    pub name: String,
    pub description: String,
    pub input: String,
    pub path: String,
    pub available: bool,
}

impl OpenEndpoint {
    pub fn key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.kind,
            self.app_id.as_deref().unwrap_or(""),
            self.method
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScopeRequest {
    pub kind: String,
    #[serde(default)]
    pub app_id: Option<String>,
    pub method: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateKeyRequest {
    pub name: String,
    pub scopes: Vec<ScopeRequest>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateKeyRequest {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub scopes: Option<Vec<ScopeRequest>>,
}

#[derive(Debug, Deserialize)]
pub struct KeyIdRequest {
    pub id: String,
}

#[derive(Debug, Deserialize)]
pub struct NotifyRequest {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub link: Option<String>,
}

pub fn system_endpoints() -> Vec<OpenEndpoint> {
    vec![OpenEndpoint {
        kind: "system".to_string(),
        app_id: None,
        app_name: "系统能力".to_string(),
        method: "notify".to_string(),
        name: "消息推送".to_string(),
        description: "接收外部 Webhook，写入站内通知并按配置发送邮件".to_string(),
        input: "{title, body, level?: info|warn|error, link?}".to_string(),
        path: "/api/open/v1/system/notify".to_string(),
        available: true,
    }]
}

pub fn all_endpoints(state: &AppState) -> Vec<OpenEndpoint> {
    let mut out = system_endpoints();
    for record in registry::scan() {
        if record.manifest.openapi.is_empty() {
            continue;
        }
        let available = state.apps.is_active(&record.app_id);
        for decl in &record.manifest.openapi {
            let display_name = if decl.title.trim().is_empty() {
                decl.name.clone()
            } else {
                decl.title.trim().to_string()
            };
            out.push(OpenEndpoint {
                kind: "app".to_string(),
                app_id: Some(record.app_id.clone()),
                app_name: record.manifest.name.clone(),
                method: decl.name.clone(),
                name: display_name,
                description: decl.description.clone(),
                input: decl.input.clone(),
                path: format!("/api/open/v1/apps/{}/{}", record.app_id, decl.name),
                available,
            });
        }
    }
    out
}

fn endpoint_map(endpoints: &[OpenEndpoint]) -> HashMap<String, OpenEndpoint> {
    endpoints
        .iter()
        .cloned()
        .map(|endpoint| (endpoint.key(), endpoint))
        .collect()
}

fn normalize_scopes(state: &AppState, scopes: &[ScopeRequest]) -> Result<Vec<OpenApiScope>, String> {
    if scopes.is_empty() {
        return Err("OPEN_API_SCOPE_REQUIRED".to_string());
    }
    if scopes.len() > 64 {
        return Err("OPEN_API_SCOPE_TOO_MANY".to_string());
    }
    let map = endpoint_map(&all_endpoints(state));
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for scope in scopes {
        let kind = scope.kind.trim();
        let method = scope.method.trim();
        if method.is_empty() {
            return Err("OPEN_API_SCOPE_INVALID".to_string());
        }
        let app_id = if kind == "app" {
            let id = scope.app_id.as_deref().unwrap_or("").trim();
            if id.is_empty() {
                return Err("OPEN_API_SCOPE_INVALID".to_string());
            }
            Some(id.to_string())
        } else {
            None
        };
        if !matches!(kind, "app" | "system") {
            return Err("OPEN_API_SCOPE_INVALID".to_string());
        }
        let key = format!("{}:{}:{}", kind, app_id.as_deref().unwrap_or(""), method);
        if !seen.insert(key.clone()) {
            continue;
        }
        if !map.contains_key(&key) {
            return Err("OPEN_API_SCOPE_UNKNOWN".to_string());
        }
        out.push(OpenApiScope {
            kind: kind.to_string(),
            app_id,
            method: method.to_string(),
        });
    }
    if out.is_empty() {
        return Err("OPEN_API_SCOPE_REQUIRED".to_string());
    }
    Ok(out)
}

fn valid_scope_set(state: &AppState) -> HashSet<String> {
    all_endpoints(state)
        .iter()
        .map(|endpoint| endpoint.key())
        .collect()
}

fn endpoint_for_scope<'a>(
    map: &'a HashMap<String, OpenEndpoint>,
    scope: &OpenApiScope,
) -> Option<&'a OpenEndpoint> {
    let key = format!(
        "{}:{}:{}",
        scope.kind,
        scope.app_id.as_deref().unwrap_or(""),
        scope.method
    );
    map.get(&key)
}

fn key_view(
    key: &OpenApiKey,
    scopes: &[OpenApiScope],
    endpoints: &HashMap<String, OpenEndpoint>,
) -> Value {
    let scope_views: Vec<Value> = scopes
        .iter()
        .map(|scope| {
            let endpoint = endpoint_for_scope(endpoints, scope);
            json!({
                "kind": scope.kind,
                "app_id": scope.app_id,
                "method": scope.method,
                "app_name": endpoint.map(|e| e.app_name.clone()).unwrap_or_else(|| "-".to_string()),
                "name": endpoint.map(|e| e.name.clone()).unwrap_or_else(|| scope.method.clone()),
                "description": endpoint.map(|e| e.description.clone()).unwrap_or_default(),
                "path": endpoint.map(|e| e.path.clone()).unwrap_or_default(),
                "available": endpoint.map(|e| e.available).unwrap_or(false),
            })
        })
        .collect();
    json!({
        "id": key.id,
        "name": key.name,
        "token_prefix": key.token_prefix,
        "enabled": key.enabled,
        "last_used_at": key.last_used_at,
        "generated_at": key.generated_at,
        "created_at": key.created_at,
        "scopes": scope_views,
    })
}

fn token_prefix(token: &str) -> String {
    token.chars().take(12).collect()
}

fn make_token() -> (String, String, String) {
    let token = format!("bfk_{}", new_token());
    let hash = hash_token(&token);
    let prefix = token_prefix(&token);
    (token, hash, prefix)
}

fn auth_key(req: &HttpRequest, state: &AppState) -> Result<OpenApiKey, HttpResponse> {
    let token = extract_bearer(req.headers().get("Authorization").and_then(|v| v.to_str().ok()));
    if token.trim().is_empty() {
        return Err(fail_response("OPEN_API_KEY_MISSING"));
    }
    let key = match state.ai.models.open_api_model.get_by_token_hash(&hash_token(&token)) {
        Ok(Some(key)) => key,
        Ok(None) => return Err(fail_response("OPEN_API_KEY_INVALID")),
        Err(e) => return Err(internal_error_response("OPEN_API_AUTH", &e)),
    };
    if !key.enabled {
        return Err(fail_response("OPEN_API_KEY_DISABLED"));
    }
    Ok(key)
}

fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err("OPEN_API_KEY_NAME_INVALID".to_string());
    }
    Ok(name.to_string())
}

pub async fn endpoints(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    if get_current_user_id(&req, &state).is_err() {
        return fail_response("NOT_LOGGED_IN");
    }
    HttpResponse::Ok().json(json!({
        "success": true,
        "data": { "items": all_endpoints(&state) }
    }))
}

pub async fn list_keys(req: HttpRequest, state: web::Data<AppState>) -> HttpResponse {
    let user_id = match get_current_user_id(&req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let valid = valid_scope_set(&state);
    let _ = state.ai.models.open_api_model.prune_invalid_scopes(&valid);
    let endpoints = endpoint_map(&all_endpoints(&state));
    match state.ai.models.open_api_model.list(&user_id) {
        Ok(items) => {
            let items: Vec<Value> = items
                .iter()
                .map(|(key, scopes)| key_view(key, scopes, &endpoints))
                .collect();
            HttpResponse::Ok().json(json!({ "success": true, "data": { "items": items } }))
        }
        Err(e) => internal_error_response("OPEN_API_KEYS_LIST", &e),
    }
}

pub async fn create_key(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<CreateKeyRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let name = match validate_name(&body.name) {
        Ok(name) => name,
        Err(code) => return fail_response(&code),
    };
    let scopes = match normalize_scopes(&state, &body.scopes) {
        Ok(scopes) => scopes,
        Err(code) => return fail_response(&code),
    };
    let (token, hash, prefix) = make_token();
    let key_id = match state
        .ai
        .models
        .open_api_model
        .create(&user_id, &name, &hash, &prefix, &scopes)
    {
        Ok(id) => id,
        Err(e) => return internal_error_response("OPEN_API_KEY_CREATE", &e),
    };
    let key = match state.ai.models.open_api_model.get(&key_id, &user_id) {
        Ok(Some(key)) => key,
        _ => return fail_response("INTERNAL_ERROR"),
    };
    let endpoints = endpoint_map(&all_endpoints(&state));
    HttpResponse::Ok().json(json!({
        "success": true,
        "data": {
            "key": key_view(&key, &scopes, &endpoints),
            "token": token
        }
    }))
}

pub async fn update_key(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<UpdateKeyRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let key = match state.ai.models.open_api_model.get(&body.id, &user_id) {
        Ok(Some(key)) => key,
        Ok(None) => return fail_response("OPEN_API_KEY_NOT_FOUND"),
        Err(e) => return internal_error_response("OPEN_API_KEY_GET", &e),
    };
    if let Some(name) = &body.name {
        let name = match validate_name(name) {
            Ok(name) => name,
            Err(code) => return fail_response(&code),
        };
        if let Err(e) = state.ai.models.open_api_model.update_name(&key.id, &user_id, &name) {
            return internal_error_response("OPEN_API_KEY_RENAME", &e);
        }
    }
    if let Some(enabled) = body.enabled {
        if let Err(e) = state.ai.models.open_api_model.set_enabled(&key.id, &user_id, enabled) {
            return internal_error_response("OPEN_API_KEY_TOGGLE", &e);
        }
    }
    if let Some(raw_scopes) = &body.scopes {
        let scopes = match normalize_scopes(&state, raw_scopes) {
            Ok(scopes) => scopes,
            Err(code) => return fail_response(&code),
        };
        if let Err(e) = state
            .ai
            .models
            .open_api_model
            .replace_scopes(&key.id, &user_id, &scopes)
        {
            return internal_error_response("OPEN_API_KEY_SCOPES", &e);
        }
    }
    let key = match state.ai.models.open_api_model.get(&key.id, &user_id) {
        Ok(Some(key)) => key,
        _ => return fail_response("OPEN_API_KEY_NOT_FOUND"),
    };
    let scopes = state
        .ai
        .models
        .open_api_model
        .list_scopes(&key.id)
        .unwrap_or_default();
    let endpoints = endpoint_map(&all_endpoints(&state));
    HttpResponse::Ok().json(json!({
        "success": true,
        "data": { "key": key_view(&key, &scopes, &endpoints) }
    }))
}

pub async fn rotate_key(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<KeyIdRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let key = match state.ai.models.open_api_model.get(&body.id, &user_id) {
        Ok(Some(key)) => key,
        Ok(None) => return fail_response("OPEN_API_KEY_NOT_FOUND"),
        Err(e) => return internal_error_response("OPEN_API_KEY_GET", &e),
    };
    let (token, hash, prefix) = make_token();
    if let Err(e) = state
        .ai
        .models
        .open_api_model
        .rotate(&key.id, &user_id, &hash, &prefix)
    {
        return internal_error_response("OPEN_API_KEY_ROTATE", &e);
    }
    HttpResponse::Ok().json(json!({
        "success": true,
        "data": { "id": key.id, "name": key.name, "token": token, "token_prefix": prefix }
    }))
}

pub async fn delete_key(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<KeyIdRequest>,
) -> HttpResponse {
    let user_id = match get_current_user_id(&req, &state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match state.ai.models.open_api_model.delete(&body.id, &user_id) {
        Ok(()) => HttpResponse::Ok().json(json!({ "success": true, "data": { "id": body.id } })),
        Err(code) if code == "OPEN_API_KEY_NOT_FOUND" => fail_response("OPEN_API_KEY_NOT_FOUND"),
        Err(e) => internal_error_response("OPEN_API_KEY_DELETE", &e),
    }
}

pub async fn app_call(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    body: web::Json<Value>,
) -> HttpResponse {
    let key = match auth_key(&req, &state) {
        Ok(key) => key,
        Err(resp) => return resp,
    };
    let (app_id, method) = path.into_inner();
    let app_id = app_id.trim().to_string();
    let method = method.trim().to_string();
    if app_id.is_empty() || method.is_empty() {
        return fail_response("APP_NOT_FOUND");
    }
    let record = match registry::load(&app_id) {
        Some(record) => record,
        None => return fail_response("APP_NOT_FOUND"),
    };
    if !record.manifest.openapi.iter().any(|decl| decl.name == method) {
        return fail_response("APP_METHOD_INVALID");
    }
    match state
        .ai
        .models
        .open_api_model
        .scope_allowed(&key.id, "app", Some(&app_id), &method)
    {
        Ok(true) => {}
        Ok(false) => return fail_response("OPEN_API_SCOPE_DENIED"),
        Err(e) => return internal_error_response("OPEN_API_SCOPE_CHECK", &e),
    }
    let _ = state.ai.models.open_api_model.touch(&key.id);
    if !state.apps.is_active(&app_id) {
        return fail_response("APP_NOT_AVAILABLE");
    }
    let enabled = state
        .ai
        .models
        .pref_model
        .list(&key.user_id)
        .unwrap_or_default()
        .iter()
        .find(|p| p.app_id == app_id)
        .map(|p| p.enabled)
        .unwrap_or_else(|| record.is_builtin());
    if !enabled {
        return fail_response("APP_NOT_ENABLED");
    }
    let mut dirs = state.apps.bindings_for(&key.user_id, &app_id);
    dirs.retain(|dir_key, _| record.manifest.dirs.iter().any(|d| &d.key == dir_key));
    let missing: Vec<String> = record
        .manifest
        .dirs
        .iter()
        .filter(|d| d.required && !dirs.contains_key(&d.key))
        .map(|d| d.key.clone())
        .collect();
    if !missing.is_empty() {
        return fail_response("APP_NO_DATA_DIR");
    }
    crate::handlers::apps::execute_app_method(
        &state,
        &app_id,
        &key.user_id,
        &method,
        &record,
        dirs,
        body.into_inner(),
        false,
        None,
    )
    .await
}

pub async fn system_notify(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<NotifyRequest>,
) -> HttpResponse {
    let key = match auth_key(&req, &state) {
        Ok(key) => key,
        Err(resp) => return resp,
    };
    match state
        .ai
        .models
        .open_api_model
        .scope_allowed(&key.id, "system", None, "notify")
    {
        Ok(true) => {}
        Ok(false) => return fail_response("OPEN_API_SCOPE_DENIED"),
        Err(e) => return internal_error_response("OPEN_API_SCOPE_CHECK", &e),
    }
    let _ = state.ai.models.open_api_model.touch(&key.id);

    let title = body.title.trim();
    let message = body.body.trim();
    if title.is_empty() || title.chars().count() > 120 {
        return fail_response("NOTIFY_TITLE_INVALID");
    }
    if message.is_empty() || message.chars().count() > 2000 {
        return fail_response("NOTIFY_BODY_INVALID");
    }
    let level = if body.level.trim().is_empty() {
        "info"
    } else {
        body.level.trim()
    };
    if !matches!(level, "info" | "warn" | "error") {
        return fail_response("NOTIFY_LEVEL_INVALID");
    }
    let link = body.link.as_deref().map(str::trim).filter(|v| !v.is_empty());
    if let Some(link) = link {
        if !link.starts_with('/') || link.starts_with("//") || link.chars().any(|c| c.is_control()) {
            return fail_response("NOTIFY_LINK_INVALID");
        }
    }
    let source_name = format!("Webhook · {}", key.name);
    match state.ai.notify.push(NotifyInput {
        user_id: &key.user_id,
        source_kind: "client",
        source_id: Some(key.id.as_str()),
        source_name: &source_name,
        level,
        title,
        body: message,
        link,
    }) {
        Ok(id) => HttpResponse::Ok().json(json!({
            "success": true,
            "data": { "id": id, "source": "webhook" }
        })),
        Err(code) if code == "NOTIFY_RATE_LIMITED" => fail_response("NOTIFY_RATE_LIMITED"),
        Err(e) => internal_error_response("OPEN_API_NOTIFY", &e),
    }
}
