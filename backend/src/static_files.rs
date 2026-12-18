use actix_web::{HttpRequest, HttpResponse};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../frontend/dist/"]
struct Asset;

fn mime_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "webp" => "image/webp",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

pub async fn serve_static(req: HttpRequest) -> HttpResponse {
    let path = req.path().trim_start_matches('/');

    if path == "manifest.webmanifest" {
        if let Some(file) = Asset::get(path) {
            return crate::pwa_icons::serve_manifest(&req, &file.data);
        }
    }

    if let Some(response) = crate::pwa_icons::serve_icon(path) {
        return response;
    }

    if !path.is_empty() {
        if let Some(file) = Asset::get(path) {
            // Vite 产物带内容哈希，可长期缓存；入口 HTML 与未哈希文件必须每次回源，
            // 否则浏览器/后台标签页恢复时会继续使用旧版 SPA。
            if path.starts_with("assets/") {
                return HttpResponse::Ok()
                    .content_type(mime_type(path))
                    .insert_header(("Cache-Control", "public, max-age=31536000, immutable"))
                    .body(file.data.into_owned());
            }
            return no_cache(
                HttpResponse::Ok()
                    .content_type(mime_type(path))
                    .body(file.data.into_owned()),
            );
        }
    }

    if let Some(file) = Asset::get("index.html") {
        return no_cache(
            HttpResponse::Ok()
                .content_type("text/html; charset=utf-8")
                .body(file.data.into_owned()),
        );
    }

    HttpResponse::NotFound().finish()
}

fn no_cache(mut response: HttpResponse) -> HttpResponse {
    response.headers_mut().insert(
        actix_web::http::header::CACHE_CONTROL,
        actix_web::http::header::HeaderValue::from_static(
            "no-store, no-cache, must-revalidate, max-age=0",
        ),
    );
    response.headers_mut().insert(
        actix_web::http::header::PRAGMA,
        actix_web::http::header::HeaderValue::from_static("no-cache"),
    );
    response.headers_mut().insert(
        actix_web::http::header::EXPIRES,
        actix_web::http::header::HeaderValue::from_static("0"),
    );
    response
}
