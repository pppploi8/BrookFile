use actix_web::{HttpRequest, HttpResponse};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Value};
use std::io::Cursor;

const DEFAULT_FAVICON: &[u8] = include_bytes!("../../frontend/public/favicon.png");
const FAVICON_FILE: &str = "system_favicon.png";

// Main color used by the current BrookFile logo/favicon (#4168EA).
const LOGO_BLUE: [u8; 3] = [65, 104, 234];
const WHITE: [u8; 3] = [255, 255, 255];

fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory(bytes)
        .map(|img| img.to_rgba8())
        .map_err(|e| format!("decode png: {e}"))
}

fn load_source_image() -> RgbaImage {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let path = parent.join(FAVICON_FILE);
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(img) = decode_png(&bytes) {
                    return img;
                }
            }
        }
    }

    decode_png(DEFAULT_FAVICON).expect("embedded default favicon must be a valid PNG")
}

/// A white-only icon (with transparent surroundings) would become invisible on
/// Firefox's adaptive white background. Detect that special case so we can put
/// it on the logo blue instead.
fn is_transparent_or_white_only(img: &RgbaImage) -> bool {
    let mut has_visible_pixel = false;
    for pixel in img.pixels() {
        let [r, g, b, a] = pixel.0;
        if a <= 8 {
            continue;
        }
        has_visible_pixel = true;
        if r < 250 || g < 250 || b < 250 {
            return false;
        }
    }
    has_visible_pixel
}

/// Resize RGBA with premultiplied alpha to avoid dark halos around transparent
/// edges.
fn resize_rgba(src: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if src.width() == width && src.height() == height {
        return src.clone();
    }

    let mut premultiplied = RgbaImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        let a = p[3] as u32;
        premultiplied.put_pixel(
            x,
            y,
            Rgba([
                ((p[0] as u32 * a + 127) / 255) as u8,
                ((p[1] as u32 * a + 127) / 255) as u8,
                ((p[2] as u32 * a + 127) / 255) as u8,
                p[3],
            ]),
        );
    }

    let resized = image::imageops::resize(&premultiplied, width, height, FilterType::Lanczos3);
    let mut out = RgbaImage::new(width, height);
    for (x, y, p) in resized.enumerate_pixels() {
        let a = p[3] as u32;
        if a == 0 {
            out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        } else {
            out.put_pixel(
                x,
                y,
                Rgba([
                    ((p[0] as u32 * 255 + a / 2) / a).min(255) as u8,
                    ((p[1] as u32 * 255 + a / 2) / a).min(255) as u8,
                    ((p[2] as u32 * 255 + a / 2) / a).min(255) as u8,
                    p[3],
                ]),
            );
        }
    }
    out
}

fn square_fit(src: &RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = (src.width().max(1), src.height().max(1));
    let scale = (size as f64 / w as f64).min(size as f64 / h as f64);
    let draw_w = ((w as f64 * scale).round() as u32).clamp(1, size);
    let draw_h = ((h as f64 * scale).round() as u32).clamp(1, size);
    let resized = resize_rgba(src, draw_w, draw_h);

    let mut canvas = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    image::imageops::overlay(
        &mut canvas,
        &resized,
        ((size - draw_w) / 2) as i64,
        ((size - draw_h) / 2) as i64,
    );
    canvas
}

fn composite_on_color(src: &RgbaImage, bg: [u8; 3]) -> RgbaImage {
    let mut out = RgbaImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        let a = p[3] as u32;
        let inv = 255 - a;
        out.put_pixel(
            x,
            y,
            Rgba([
                ((p[0] as u32 * a + bg[0] as u32 * inv + 127) / 255) as u8,
                ((p[1] as u32 * a + bg[1] as u32 * inv + 127) / 255) as u8,
                ((p[2] as u32 * a + bg[2] as u32 * inv + 127) / 255) as u8,
                255,
            ]),
        );
    }
    out
}

/// Chrome/Edge fallback path receives the raw configured icon as a non-maskable
/// `any` icon (`Icon.createWithBitmap`), which preserves transparency and does
/// not crop. No extra padding is applied here.
fn generate_chromium_icon(source: &RgbaImage, size: u32) -> RgbaImage {
    square_fit(source, size)
}

/// Firefox renders every web-app shortcut through AdaptiveIconProcessor.
/// For a maskable icon it adds 17/110 padding per side, then Android displays
/// the central 72/108 of that padded layer. Its visible source fraction is:
///   (size + 2*floor(17/110*size)) * 72/108 / size  (~= 0.873 at 512px)
/// Pre-shrink the full icon into that visible window so Firefox displays the
/// same apparent icon size as Chrome's raw bitmap.
fn firefox_visible_inner_size(size: u32) -> u32 {
    let padding = ((17.0 / 110.0) * size as f64).floor() as u32;
    let padded_size = size + padding * 2;
    ((padded_size as f64) * 72.0 / 108.0).round() as u32
}

fn generate_firefox_icon(source: &RgbaImage, size: u32) -> RgbaImage {
    let bg = if is_transparent_or_white_only(source) {
        LOGO_BLUE
    } else {
        WHITE
    };

    let raw_canvas = square_fit(source, size);
    let opaque = composite_on_color(&raw_canvas, bg);

    let inner = firefox_visible_inner_size(size).clamp(1, size);
    let resized = resize_rgba(&opaque, inner, inner);

    let mut out = RgbaImage::from_pixel(size, size, Rgba([bg[0], bg[1], bg[2], 255]));
    image::imageops::overlay(
        &mut out,
        &resized,
        ((size - inner) / 2) as i64,
        ((size - inner) / 2) as i64,
    );
    out
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut cursor = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| format!("encode png: {e}"))?;
    Ok(cursor.into_inner())
}

fn parse_icon_path(path: &str) -> Option<(&'static str, u32)> {
    let rest = path.strip_prefix("pwa-icons/")?;
    let (variant, size_part) = rest.split_once('-')?;
    let size_str = size_part.strip_suffix(".png")?;
    let size: u32 = size_str.parse().ok()?;
    if size != 192 && size != 512 {
        return None;
    }
    match variant {
        "chromium" => Some(("chromium", size)),
        "firefox" => Some(("firefox", size)),
        _ => None,
    }
}

pub fn serve_icon(path: &str) -> Option<HttpResponse> {
    let (variant, size) = parse_icon_path(path)?;
    let source = load_source_image();
    let icon = match variant {
        "chromium" => generate_chromium_icon(&source, size),
        "firefox" => generate_firefox_icon(&source, size),
        _ => return None,
    };
    let png = match encode_png(&icon) {
        Ok(data) => data,
        Err(e) => {
            eprintln!("[pwa-icons] generate {variant}-{size} failed: {e}");
            return Some(HttpResponse::InternalServerError().finish());
        }
    };

    Some(
        HttpResponse::Ok()
            .content_type("image/png")
            .insert_header((
                actix_web::http::header::CACHE_CONTROL,
                "no-store, no-cache, must-revalidate, max-age=0",
            ))
            .insert_header((actix_web::http::header::PRAGMA, "no-cache"))
            .insert_header((actix_web::http::header::EXPIRES, "0"))
            .body(png),
    )
}

fn is_firefox(ua: &str) -> bool {
    ua.to_ascii_lowercase().contains("firefox/")
}

pub fn serve_manifest(req: &HttpRequest, base_manifest: &[u8]) -> HttpResponse {
    let ua = req
        .headers()
        .get(actix_web::http::header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    let mut manifest: Value = match serde_json::from_slice(base_manifest) {
        Ok(value) => value,
        Err(_) => return HttpResponse::InternalServerError().finish(),
    };

    let icons = if is_firefox(ua) {
        json!([
            {
                "src": "/pwa-icons/firefox-192.png",
                "sizes": "192x192",
                "type": "image/png",
                "purpose": "maskable"
            },
            {
                "src": "/pwa-icons/firefox-512.png",
                "sizes": "512x512",
                "type": "image/png",
                "purpose": "maskable"
            }
        ])
    } else {
        json!([
            {
                "src": "/pwa-icons/chromium-192.png",
                "sizes": "192x192",
                "type": "image/png",
                "purpose": "any"
            },
            {
                "src": "/pwa-icons/chromium-512.png",
                "sizes": "512x512",
                "type": "image/png",
                "purpose": "any"
            }
        ])
    };
    manifest["icons"] = icons;

    let body = match serde_json::to_vec(&manifest) {
        Ok(body) => body,
        Err(_) => return HttpResponse::InternalServerError().finish(),
    };

    HttpResponse::Ok()
        .content_type("application/manifest+json; charset=utf-8")
        .insert_header((
            actix_web::http::header::CACHE_CONTROL,
            "no-store, no-cache, must-revalidate, max-age=0",
        ))
        .insert_header((actix_web::http::header::PRAGMA, "no-cache"))
        .insert_header((actix_web::http::header::EXPIRES, "0"))
        .insert_header((actix_web::http::header::VARY, "User-Agent"))
        .body(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_favicon_is_blue_not_white_only() {
        let img = decode_png(DEFAULT_FAVICON).unwrap();
        assert!(!is_transparent_or_white_only(&img));
    }

    #[test]
    fn white_transparent_icon_uses_blue_background() {
        let mut img = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        for y in 4..12 {
            for x in 4..12 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        assert!(is_transparent_or_white_only(&img));
        let out = generate_firefox_icon(&img, 192);
        // Corner is background-filled and opaque.
        assert_eq!(out.get_pixel(0, 0).0[3], 255);
        assert_eq!(&out.get_pixel(0, 0).0[0..3], &LOGO_BLUE);
        // Center remains white.
        assert_eq!(out.get_pixel(96, 96).0, [255, 255, 255, 255]);
    }

    #[test]
    fn multicolor_icon_uses_white_background() {
        let mut img = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        img.put_pixel(8, 8, Rgba([10, 200, 30, 255]));
        assert!(!is_transparent_or_white_only(&img));
        let out = generate_firefox_icon(&img, 192);
        assert_eq!(out.get_pixel(0, 0).0[3], 255);
        assert_eq!(&out.get_pixel(0, 0).0[0..3], &WHITE);
    }

    #[test]
    fn firefox_visible_inner_size_matches_processor() {
        assert_eq!(firefox_visible_inner_size(512), 447);
        assert_eq!(firefox_visible_inner_size(192), 167);
    }

    #[test]
    fn chromium_icon_preserves_transparency() {
        let img = decode_png(DEFAULT_FAVICON).unwrap();
        let out = generate_chromium_icon(&img, 512);
        assert_eq!(out.dimensions(), (512, 512));
        assert_eq!(out.get_pixel(0, 0).0[3], 0);
        let fb = generate_firefox_icon(&img, 512);
        assert_eq!(fb.get_pixel(0, 0).0[3], 255);
        assert_eq!(&fb.get_pixel(0, 0).0[0..3], &WHITE);
    }
}