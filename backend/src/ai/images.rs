//! 工具产出图片的落盘与读回。
//!
//! 工具（如电子书的页面截图）产出的是 data URL，落盘后再由工具桥读回成
//! data URL 交给 Agent——中间落一次盘是为了避免大图长时间占内存，也便于排查。

use std::fs;
use std::path::{Path, PathBuf};

const MAX_IMAGE_BYTES: usize = 1024 * 1024;

/// 把 data URL 写入 `dir`，返回文件名。
pub fn save_image(dir: &Path, name_prefix: &str, data_url: &str) -> Result<String, String> {
    let (meta, encoded) = data_url
        .split_once(',')
        .ok_or("IMAGE_INVALID")
        .and_then(|(m, d)| {
            if m.starts_with("data:") && m.ends_with(";base64") {
                Ok((m, d))
            } else {
                Err("IMAGE_INVALID")
            }
        })?;
    let ext = match meta {
        "data:image/png;base64" => "png",
        "data:image/jpeg;base64" | "data:image/jpg;base64" => "jpg",
        "data:image/webp;base64" => "webp",
        "data:image/gif;base64" => "gif",
        _ => return Err("IMAGE_INVALID".to_string()),
    };
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "IMAGE_INVALID".to_string())?;
    save_image_bytes(dir, name_prefix, ext, &bytes)
}

/// 把已在磁盘上的图片字节写入 `dir`，返回文件名。
///
/// 供「图片不在内存里、而是别处已有文件」的工具使用（如阅读笔记里的截图）。
pub fn save_image_bytes(
    dir: &Path,
    name_prefix: &str,
    ext: &str,
    bytes: &[u8],
) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("IMAGE_INVALID".to_string());
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("IMAGE_TOO_LARGE".to_string());
    }
    let ext = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        _ => "png",
    };
    let prefix: String = name_prefix
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    let prefix = if prefix.is_empty() {
        "img".to_string()
    } else {
        prefix
    };
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut index = 0;
    loop {
        let filename = format!("{}_{}.{}", prefix, index, ext);
        let target = dir.join(&filename);
        if !target.exists() {
            fs::write(&target, bytes).map_err(|e| e.to_string())?;
            return Ok(filename);
        }
        index += 1;
        if index > 9999 {
            return Err("IMAGE_TOO_MANY".to_string());
        }
    }
}

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/png",
    }
}

/// 把落盘的图片读回成 data URL。文件不存在时返回 None。
pub fn read_image_data_url(dir: &Path, name: &str) -> Option<String> {
    // 只接受纯文件名，避免路径穿越
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    let path: PathBuf = dir.join(name);
    let bytes = fs::read(&path).ok()?;
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{};base64,{}", mime_of(&path), encoded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_png() {
        let dir = std::env::temp_dir().join("bf-image-test");
        let _ = fs::remove_dir_all(&dir);
        let url = "data:image/png;base64,iVBORw0KGgo=";
        let name = save_image(&dir, "shot", url).unwrap();
        assert!(name.ends_with(".png"));
        assert_eq!(read_image_data_url(&dir, &name).unwrap(), url);
        assert!(read_image_data_url(&dir, "../secret").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bytes_are_capped_and_ext_normalized() {
        let dir = std::env::temp_dir().join("bf-image-bytes-test");
        let _ = fs::remove_dir_all(&dir);

        // jpeg 归一成 jpg，且与 data URL 那条路径产出的命名规则一致
        let name = save_image_bytes(&dir, "note_b1", "JPEG", &[0xFF, 0xD8, 0xFF]).unwrap();
        assert!(name.starts_with("note_b1_"), "{}", name);
        assert!(name.ends_with(".jpg"), "{}", name);
        // 同名前缀再存一次要另起一个文件，不覆盖
        let second = save_image_bytes(&dir, "note_b1", "png", &[0x89, b'P', b'N', b'G']).unwrap();
        assert_ne!(name, second);

        assert_eq!(
            save_image_bytes(&dir, "empty", "png", &[]).unwrap_err(),
            "IMAGE_INVALID"
        );
        let oversized = vec![0u8; MAX_IMAGE_BYTES + 1];
        assert_eq!(
            save_image_bytes(&dir, "big", "png", &oversized).unwrap_err(),
            "IMAGE_TOO_LARGE"
        );
        // 前缀里的非法字符被过滤，全非法时退回 img
        let odd = save_image_bytes(&dir, "../..", "png", &[1]).unwrap();
        assert!(odd.starts_with("img_"), "{}", odd);

        let _ = fs::remove_dir_all(&dir);
    }
}
