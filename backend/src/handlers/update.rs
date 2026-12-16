use actix_web::{web, HttpRequest, HttpResponse};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::app_state::AppState;
use crate::handlers::response::{check_admin, internal_error_response};
use crate::handlers::{fail_response, ApiResponse};
use crate::update::{
    self, mask_proxy_url, resolve_proxy_url, validate_proxy_url, CheckedUpdate, ProxyConfig,
    UpdateStatusSnapshot,
};

#[derive(Serialize)]
pub struct HealthResponse {
    pub success: bool,
    pub version: String,
    pub platform: String,
}

pub async fn health() -> HttpResponse {
    HttpResponse::Ok().json(HealthResponse {
        success: true,
        version: update::VERSION.to_string(),
        platform: update::platform_id().to_string(),
    })
}

fn load_proxy_config(app_state: &web::Data<AppState>) -> Result<ProxyConfig, String> {
    let enabled = app_state
        .system_config_model
        .get_config("update_proxy_enabled")?
        .map(|value| value == "true")
        .unwrap_or(false);
    let url = app_state
        .system_config_model
        .get_config("update_proxy_url")?
        .unwrap_or_default();
    Ok(ProxyConfig { enabled, url })
}

#[derive(Serialize)]
pub struct UpdateCheckResponse {
    pub success: bool,
    #[serde(flatten)]
    pub checked: CheckedUpdate,
}

pub async fn check_update(http_req: HttpRequest, app_state: web::Data<AppState>) -> HttpResponse {
    if let Err(response) = check_admin(&http_req, &app_state) {
        return response;
    }
    let proxy = match load_proxy_config(&app_state) {
        Ok(proxy) => proxy,
        Err(e) => return internal_error_response("/api/system/update/check", &e),
    };
    match update::check_update(&proxy).await {
        Ok(check) => HttpResponse::Ok().json(UpdateCheckResponse {
            success: true,
            checked: check.checked,
        }),
        Err(code) => fail_response(code),
    }
}

pub async fn start_update(http_req: HttpRequest, app_state: web::Data<AppState>) -> HttpResponse {
    if let Err(response) = check_admin(&http_req, &app_state) {
        return response;
    }
    let Some(cancel_rx) = app_state.update.try_begin() else {
        return fail_response("UPDATE_IN_PROGRESS");
    };
    let proxy = match load_proxy_config(&app_state) {
        Ok(proxy) => proxy,
        Err(e) => {
            app_state.update.cancel();
            return internal_error_response("/api/system/update/start", &e);
        }
    };
    let check = match update::check_update(&proxy).await {
        Ok(check) => check,
        Err(code) => {
            app_state.update.cancel();
            return fail_response(code);
        }
    };
    if !check.checked.has_update {
        app_state.update.cancel();
        return fail_response("UPDATE_NOT_AVAILABLE");
    }
    let target_version = check.manifest.version.clone();
    let log_path = update::new_update_log_path();
    if let Err(detail) = update::check_permissions() {
        update::append_log(&log_path, &format!("permission precheck failed: {}", detail));
        update::write_failure_result(
            Some(target_version),
            "UPDATE_PERMISSION_DENIED",
            &detail,
            Some(&log_path),
        );
        app_state.update.finish_failed("UPDATE_PERMISSION_DENIED", &log_path);
        return fail_response("UPDATE_PERMISSION_DENIED");
    }
    app_state.update.set_target(&target_version);
    app_state.update.set_log_file(&log_path);
    update::spawn_update_task(Arc::clone(&app_state.update), check, proxy, log_path, cancel_rx);
    HttpResponse::Ok().json(ApiResponse {
        success: true,
        fail_code: None,
    })
}

pub async fn cancel_update(http_req: HttpRequest, app_state: web::Data<AppState>) -> HttpResponse {
    if let Err(response) = check_admin(&http_req, &app_state) {
        return response;
    }
    match app_state.update.request_cancel() {
        Ok(()) => HttpResponse::Ok().json(ApiResponse {
            success: true,
            fail_code: None,
        }),
        Err(code) => fail_response(code),
    }
}

#[derive(Serialize)]
pub struct UpdateStatusResponse {
    pub success: bool,
    #[serde(flatten)]
    pub snapshot: UpdateStatusSnapshot,
}

pub async fn update_status(http_req: HttpRequest, app_state: web::Data<AppState>) -> HttpResponse {
    if let Err(response) = check_admin(&http_req, &app_state) {
        return response;
    }
    HttpResponse::Ok().json(UpdateStatusResponse {
        success: true,
        snapshot: app_state.update.snapshot(),
    })
}

#[derive(Serialize)]
pub struct UpdateProxyResponse {
    pub success: bool,
    pub enabled: bool,
    pub proxy_url: String,
}

pub async fn proxy_get(http_req: HttpRequest, app_state: web::Data<AppState>) -> HttpResponse {
    if let Err(response) = check_admin(&http_req, &app_state) {
        return response;
    }
    let proxy = match load_proxy_config(&app_state) {
        Ok(proxy) => proxy,
        Err(e) => return internal_error_response("/api/system/update/proxy/get", &e),
    };
    HttpResponse::Ok().json(UpdateProxyResponse {
        success: true,
        enabled: proxy.enabled,
        proxy_url: mask_proxy_url(&proxy.url),
    })
}

#[derive(Deserialize)]
pub struct UpdateProxySaveRequest {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub proxy_url: String,
}

pub async fn proxy_save(
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
    body: web::Json<UpdateProxySaveRequest>,
) -> HttpResponse {
    if let Err(response) = check_admin(&http_req, &app_state) {
        return response;
    }
    let existing = match app_state.system_config_model.get_config("update_proxy_url") {
        Ok(value) => value.unwrap_or_default(),
        Err(e) => return internal_error_response("/api/system/update/proxy/save", &e),
    };
    let submitted = body.proxy_url.trim();
    let resolved = if submitted.is_empty() {
        if body.enabled {
            return fail_response("UPDATE_PROXY_INVALID");
        }
        String::new()
    } else {
        if body.enabled && !validate_proxy_url(submitted) && !submitted.contains("***") {
            return fail_response("UPDATE_PROXY_INVALID");
        }
        match resolve_proxy_url(&existing, submitted) {
            Ok(value) => value,
            Err(_) => return fail_response("UPDATE_PROXY_INVALID"),
        }
    };
    if body.enabled && !validate_proxy_url(&resolved) {
        return fail_response("UPDATE_PROXY_INVALID");
    }
    if let Err(e) = app_state
        .system_config_model
        .set_config("update_proxy_enabled", if body.enabled { "true" } else { "false" })
    {
        return internal_error_response("/api/system/update/proxy/save", &e);
    }
    if let Err(e) = app_state.system_config_model.set_config("update_proxy_url", &resolved) {
        return internal_error_response("/api/system/update/proxy/save", &e);
    }
    HttpResponse::Ok().json(UpdateProxyResponse {
        success: true,
        enabled: body.enabled,
        proxy_url: mask_proxy_url(&resolved),
    })
}