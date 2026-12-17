use crate::apps::package::normalize_rel;
use crate::apps::registry::AppRecord;
use std::hash::{Hash, Hasher};
use std::path::Path;

pub const APPKIT_VERSION: &str = "1";
pub const BF_JS: &str = include_str!("sdk/bf.js");
pub const UI_JS: &str = include_str!("../../assets/appkit/v1/ui.js");
pub const UI_CSS: &str = include_str!("../../assets/appkit/v1/ui.css");
pub const TOKENS_CSS: &str = include_str!("../../assets/appkit/v1/tokens.css");


pub fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "txt" | "md" => "text/plain; charset=utf-8",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "pdf" => "application/pdf",
        "epub" => "application/epub+zip",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// 页面根路径：`page` 所在目录，`page` 本身映射为站点首页。
pub fn page_root(record: &AppRecord) -> Option<String> {
    if record.manifest.page.is_empty() {
        return None;
    }
    let page = normalize_rel(&record.manifest.page)?;
    let root = page.rsplit_once('/').map(|(root, _)| root.to_string()).unwrap_or_default();
    Some(root)
}

pub fn resolve(record: &AppRecord, relative: &str) -> Option<String> {
    let page = normalize_rel(&record.manifest.page)?;
    let root = page_root(record)?;
    let rel = normalize_rel(relative)?;
    let candidate = if rel.is_empty() {
        page.clone()
    } else if root.is_empty() {
        rel.clone()
    } else {
        format!("{}/{}", root, rel)
    };
    if record.package.exists(&candidate) {
        return Some(candidate);
    }
    let index = if candidate.is_empty() {
        "index.html".to_string()
    } else {
        format!("{}/index.html", candidate)
    };
    if record.package.exists(&index) {
        return Some(index);
    }
    None
}

pub fn inject_sdk(html: &str, app_id: &str, app_name: &str, version: &str, revision: u64, tunnels: &[(String, String)]) -> String {
    inject_sdk_inner(html, app_id, app_name, version, revision, tunnels, "/api/apps", "http")
}

pub fn inject_widget_sdk(html: &str, app_id: &str, app_name: &str, version: &str, revision: u64, tunnels: &[(String, String)]) -> String {
    inject_sdk_inner(html, app_id, app_name, version, revision, tunnels, "/api/apps", "widget")
}

pub fn inject_sdk_at(
    html: &str,
    app_id: &str,
    app_name: &str,
    version: &str,
    revision: u64,
    tunnels: &[(String, String)],
    api_base: &str,
) -> String {
    inject_sdk_inner(html, app_id, app_name, version, revision, tunnels, api_base, "http")
}

fn inject_sdk_inner(
    html: &str,
    app_id: &str,
    app_name: &str,
    version: &str,
    revision: u64,
    tunnels: &[(String, String)],
    api_base: &str,
    mode: &str,
) -> String {
    let tunnel_json = serde_json::to_string(
        &tunnels
            .iter()
            .map(|(name, kind)| serde_json::json!({ "name": name, "type": kind }))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_string());
    let config = format!(
        "<script>window.BF_APP={{id:{},appId:{},name:{},version:{},revision:{},api:{},mode:{},tunnels:{}}};</script>",
        serde_json::to_string(app_id).unwrap_or_else(|_| "\"\"".to_string()),
        serde_json::to_string(app_id).unwrap_or_else(|_| "\"\"".to_string()),
        serde_json::to_string(app_name).unwrap_or_else(|_| "\"\"".to_string()),
        serde_json::to_string(version).unwrap_or_else(|_| "\"\"".to_string()),
        revision,
        serde_json::to_string(api_base).unwrap_or_else(|_| "\"/api/apps\"".to_string()),
        serde_json::to_string(mode).unwrap_or_else(|_| "\"http\"".to_string()),
        tunnel_json,
    );
    let mut sdk_hasher = std::collections::hash_map::DefaultHasher::new();
    BF_JS.hash(&mut sdk_hasher);
    let sdk_revision = sdk_hasher.finish();
    let sdk = format!(
        "{config}<script src=\"/_appkit/{}/bf.js?v={:x}\"></script>",
        APPKIT_VERSION, sdk_revision
    );
    if let Some(position) = html.find("</head>") {
        let mut output = String::with_capacity(html.len() + sdk.len());
        output.push_str(&html[..position]);
        output.push_str(&sdk);
        output.push_str(&html[position..]);
        output
    } else {
        format!("{}{}", sdk, html)
    }
}

pub fn page_url(app_id: &str) -> String {
    format!("/api/apps/{}/site/", app_id)
}

pub fn page_url_for(record: &AppRecord) -> String {
    if record.is_builtin() {
        page_url(&record.app_id)
    } else {
        format!("/api/apps/{}/site/v{}/", record.app_id, record.revision())
    }
}

pub fn is_hashed_asset(path: &Path) -> bool {
    let stem = match path.file_stem().and_then(|s| s.to_str()) {
        Some(stem) => stem,
        None => return false,
    };
    stem.match_indices('-').any(|(index, _)| {
        let suffix = &stem[index + 1..];
        suffix.len() >= 8
            && suffix.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && suffix.chars().any(|c| c.is_ascii_alphabetic())
    })
}
