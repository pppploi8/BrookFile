use actix_web::body::{to_bytes, BoxBody, EitherBody, MessageBody};
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::header::{self, HeaderName, HeaderValue};
use actix_web::middleware::Next;
use actix_web::Error;
use serde_json::Value;

use crate::handlers::skill::SKILL_CLI_VERSION;

const VERSION_HEADER: &str = "x-bf-cli-version";
const UPDATE_HEADER: &str = "x-bf-cli-update";
const NOTICE_HEADER: &str = "x-bf-cli-notice";
const NOTICE_TEXT: &str = "CLI script update available; redownload /ai/skill/cli.py";

pub async fn skill_cli_version<B>(
    req: ServiceRequest,
    next: Next<B>,
) -> Result<ServiceResponse<EitherBody<B>>, Error>
where
    B: MessageBody + 'static,
{
    let path = req.path();
    let applies = path.starts_with("/api/skill/") || path.starts_with("/api/dev-apps/");
    let version = req
        .request()
        .headers()
        .get(VERSION_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string());
    let outdated = applies
        && match version.as_deref() {
            Some(value) => value != SKILL_CLI_VERSION,
            None => true,
        };
    let mut res = next.call(req).await?;
    if !outdated {
        return Ok(res.map_into_left_body());
    }

    let tips = match version.as_deref() {
        Some(value) if !value.is_empty() => format!(
            "CLI 脚本有更新（本地版本 {}，服务端版本 {}），请重新下载 /ai/skill/cli.py 覆盖当前脚本。",
            value, SKILL_CLI_VERSION
        ),
        _ => format!(
            "旧版 CLI 脚本未携带版本号，请重新下载 /ai/skill/cli.py 覆盖当前脚本（服务端版本 {}）。",
            SKILL_CLI_VERSION
        ),
    };

    res.headers_mut().insert(
        HeaderName::from_static(UPDATE_HEADER),
        HeaderValue::from_static(SKILL_CLI_VERSION),
    );
    res.headers_mut().insert(
        HeaderName::from_static(NOTICE_HEADER),
        HeaderValue::from_static(NOTICE_TEXT),
    );

    let is_json = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_ascii_lowercase().starts_with("application/json"))
        .unwrap_or(false);
    if !is_json {
        return Ok(res.map_into_left_body());
    }

    let (http_req, http_res) = res.into_parts();
    let (mut head, body) = http_res.into_parts();
    let bytes = to_bytes(body).await.map_err(|e| {
        let error: Box<dyn std::error::Error> = e.into();
        Error::from(actix_web::error::ErrorInternalServerError(error.to_string()))
    })?;
    let mut output = bytes.to_vec();
    if let Ok(Value::Object(mut object)) = serde_json::from_slice::<Value>(&bytes) {
        object.insert("tips".to_string(), Value::String(tips));
        if let Ok(encoded) = serde_json::to_vec(&Value::Object(object)) {
            output = encoded;
        }
    }
    head.headers_mut().remove(header::CONTENT_LENGTH);
    let response = head.set_body(BoxBody::new(output));
    Ok(ServiceResponse::new(http_req, response).map_into_right_body::<B>())
}