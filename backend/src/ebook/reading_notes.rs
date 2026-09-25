//! 阅读笔记的存储布局与截图回收。
//!
//! 布局（`{root}/{ebook_path}/` 下）：
//!
//! ```text
//! notes/{book_id}/
//!   ├── 人物关系.md          ← 一篇笔记 = 一个 md；标题取文件名（去 .md）
//!   ├── 人物关系.yjs         ← 实时同步的快照伴随文件（同目录同基名）
//!   └── assets/{sha256前16位}.png
//! ```
//!
//! 列表 = 目录内 `*.md` 按 mtime 倒序，不建索引也不进数据库；正文里的截图只留短引用
//! `assets/{名}`，实体文件按内容寻址落在 `assets/` 下，无引用的由 [`cleanup_orphaned_note_assets`]
//! 定期回收。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const NOTES_DIR: &str = "notes";
pub const ASSETS_DIR: &str = "assets";
/// 笔记名（不含 .md）长度上限，字符数
pub const NOTE_NAME_MAX_CHARS: usize = 80;
/// 资产文件名固定为 sha256 前 16 位十六进制
pub const ASSET_STEM_LEN: usize = 16;
/// 孤儿截图的宽限期：覆盖「上传成功 → 正文落盘」的防抖窗口，以及「误删笔记后立刻从回收站恢复」
pub const ORPHAN_GRACE: Duration = Duration::from_secs(24 * 60 * 60);

/// 一本书的笔记目录
pub fn book_notes_dir(root_path: &Path, ebook_path: &str, book_id: &str) -> PathBuf {
    root_path.join(ebook_path).join(NOTES_DIR).join(book_id)
}

/// 一本书的截图目录
pub fn book_assets_dir(root_path: &Path, ebook_path: &str, book_id: &str) -> PathBuf {
    book_notes_dir(root_path, ebook_path, book_id).join(ASSETS_DIR)
}

/// 笔记文件在用户根目录下的相对路径（删除走回收站时要按这个记录原位）
pub fn note_relative_path(ebook_path: &str, book_id: &str, file_name: &str) -> String {
    format!("{}/{}/{}/{}", ebook_path, NOTES_DIR, book_id, file_name)
}

pub fn asset_relative_path(ebook_path: &str, book_id: &str, asset_name: &str) -> String {
    format!(
        "{}/{}/{}/{}/{}",
        ebook_path, NOTES_DIR, book_id, ASSETS_DIR, asset_name
    )
}

/// 文件名 → 标题
pub fn note_title(file_name: &str) -> String {
    match file_name.strip_suffix(".md") {
        Some(stem) => stem.to_string(),
        None => file_name.to_string(),
    }
}

/// 笔记名（用户输入或既有标题）→ 文件名。只去掉尾部 .md，不做任何改写
/// （修剪会让「a 」与「a」撞成同一个文件，而用户看到的名字又和自己输入的不一样）
pub fn note_file_name(name: &str) -> String {
    let stem = name.strip_suffix(".md").unwrap_or(name);
    format!("{}.md", stem)
}

/// 用户输入的笔记名是否可用（去掉 .md 后的词干参与校验）。
/// 首尾空格与点是**拒绝**而不是静默修剪：静默修剪会让文件名与用户输入不一致。
pub fn is_valid_note_name(name: &str) -> bool {
    let stem = name.strip_suffix(".md").unwrap_or(name);
    if stem.is_empty() || stem.chars().count() > NOTE_NAME_MAX_CHARS {
        return false;
    }
    if stem.chars().any(|c| c.is_control() || c == '\0') {
        return false;
    }
    if stem.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return false;
    }
    let first = stem.chars().next().unwrap_or(' ');
    let last = stem.chars().last().unwrap_or(' ');
    if first == ' ' || first == '.' || last == ' ' || last == '.' {
        return false;
    }
    true
}

/// 资产文件名白名单：`[0-9a-f]{16}.(png|jpg|jpeg|webp)`
pub fn is_valid_asset_name(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    if stem.len() != ASSET_STEM_LEN {
        return false;
    }
    if !stem
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return false;
    }
    matches!(ext, "png" | "jpg" | "jpeg" | "webp")
}

/// 按文件头判断图片类型；前端压缩只产出 png / jpeg，识别不出时按 png 存
pub fn detect_image_ext(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "png"
    }
}

pub fn asset_content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e).unwrap_or("") {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    }
}

/// 从正文里抽出 `assets/{名}` 引用。只认合法资产名，避免把说明性文字当成引用。
pub fn extract_asset_refs(content: &str) -> Vec<String> {
    const PREFIX: &str = "assets/";
    let mut out = Vec::new();
    for line in content.lines() {
        let mut from = 0usize;
        while let Some(idx) = line[from..].find(PREFIX) {
            let start = from + idx + PREFIX.len();
            let rest = &line[start..];
            let end = rest
                .find(|c: char| {
                    !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
                })
                .unwrap_or(rest.len());
            let name = &rest[..end];
            if is_valid_asset_name(name) {
                out.push(name.to_string());
            }
            from = start;
        }
    }
    out
}

/// 收集一本书全部笔记正文里被引用的资产名
pub fn collect_referenced_assets(notes_dir: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(entries) = std::fs::read_dir(notes_dir) else {
        return set;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_markdown(&path) {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&path) {
            set.extend(extract_asset_refs(&content));
        }
    }
    set
}

/// 除指定笔记外，其余笔记引用的资产名（用于判断「独占引用」）
pub fn collect_referenced_assets_except(notes_dir: &Path, exclude_file_name: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    let Ok(entries) = std::fs::read_dir(notes_dir) else {
        return set;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_markdown(&path) {
            continue;
        }
        if path.file_name().and_then(|n| n.to_str()) == Some(exclude_file_name) {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&path) {
            set.extend(extract_asset_refs(&content));
        }
    }
    set
}

/// 列出目录内的笔记文件名与修改时间（毫秒时间戳），按 mtime 倒序
pub fn list_note_files(notes_dir: &Path) -> Vec<(String, u64)> {
    let mut items: Vec<(String, u64)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(notes_dir) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_markdown(&path) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        items.push((name.to_string(), mtime));
    }
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items
}

/// 待回收的孤儿截图：未被任何笔记引用，且修改时间早于宽限期。
/// 抽成纯函数是为了能直接单测（入参只有目录、引用集合、宽限期与"当前时间"）。
pub fn find_orphan_assets(
    assets_dir: &Path,
    referenced: &HashSet<String>,
    grace: Duration,
    now: SystemTime,
) -> Vec<PathBuf> {
    let mut orphans = Vec::new();
    let Ok(entries) = std::fs::read_dir(assets_dir) else {
        return orphans;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if referenced.contains(name) {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        // 时间戳异常（早于纪元或落在未来）按新文件处理，宁可不删
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age >= grace {
            orphans.push(path);
        }
    }
    orphans.sort();
    orphans
}

/// 回收一本书的孤儿截图，返回删除数量
pub fn cleanup_book_orphan_assets(
    notes_dir: &Path,
    grace: Duration,
    now: SystemTime,
) -> usize {
    let assets_dir = notes_dir.join(ASSETS_DIR);
    if !assets_dir.is_dir() {
        return 0;
    }
    let referenced = collect_referenced_assets(notes_dir);
    let mut removed = 0;
    for path in find_orphan_assets(&assets_dir, &referenced, grace, now) {
        match std::fs::remove_file(&path) {
            Ok(_) => removed += 1,
            Err(e) => crate::error_logger::log_error(
                "NOTE_ASSET_CLEANUP",
                &format!("remove {} failed: {}", path.display(), e),
            ),
        }
    }
    removed
}

/// 遍历所有用户的电子书目录回收孤儿截图。挂在 `main.rs` 的既有定时器上。
pub fn cleanup_orphaned_note_assets(pool: &crate::database::Pool) -> usize {
    let user_model = crate::models::UserModel::new(pool);
    let users = match user_model.list_users() {
        Ok(list) => list,
        Err(e) => {
            crate::error_logger::log_error("NOTE_ASSET_CLEANUP", &format!("list users: {}", e));
            return 0;
        }
    };

    let now = SystemTime::now();
    let mut removed = 0;
    for user in users {
        let (Some(root_path), Some(ebook_path)) = (user.root_path, user.ebook_path) else {
            continue;
        };
        if ebook_path.is_empty() {
            continue;
        }
        let notes_root = Path::new(&root_path).join(&ebook_path).join(NOTES_DIR);
        let Ok(entries) = std::fs::read_dir(&notes_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let notes_dir = entry.path();
            if !notes_dir.is_dir() {
                continue;
            }
            removed += cleanup_book_orphan_assets(&notes_dir, ORPHAN_GRACE, now);
        }
    }
    removed
}

/// 单轮对话可引用的笔记条数上限（消息里只是一行声明，超过这个量没有实际意义）
pub const MAX_NOTE_REFS: usize = 20;

/// 本轮引用的笔记文件名：规范化、去重、丢掉非法名（它会被拼进路径）、限制条数
pub fn sanitize_note_refs(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !is_valid_note_name(name) {
            continue;
        }
        let file_name = note_file_name(name);
        if out.contains(&file_name) {
            continue;
        }
        out.push(file_name);
        if out.len() >= MAX_NOTE_REFS {
            break;
        }
    }
    out
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .map(|e| e.eq_ignore_ascii_case("md"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::thread::sleep;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bf_note_test_{}_{}",
            tag,
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn note_name_rules() {
        assert!(is_valid_note_name("人物关系"));
        assert!(is_valid_note_name("2026-09-24 09-30"));
        assert!(is_valid_note_name("读书笔记.md"));

        assert!(!is_valid_note_name(""));
        assert!(!is_valid_note_name("   "));
        assert!(!is_valid_note_name("a/b"));
        assert!(!is_valid_note_name("a\\b"));
        assert!(!is_valid_note_name("a:b"));
        assert!(!is_valid_note_name("a*b"));
        assert!(!is_valid_note_name("a?b"));
        assert!(!is_valid_note_name("a\"b"));
        assert!(!is_valid_note_name("a<b>c"));
        assert!(!is_valid_note_name("a|b"));
        assert!(!is_valid_note_name(" 前导空格"));
        assert!(!is_valid_note_name("尾随空格 "));
        assert!(!is_valid_note_name(".隐藏"));
        assert!(!is_valid_note_name("尾点."));
        assert!(!is_valid_note_name(".md"));
        assert!(!is_valid_note_name(&"字".repeat(NOTE_NAME_MAX_CHARS + 1)));
        assert!(is_valid_note_name(&"字".repeat(NOTE_NAME_MAX_CHARS)));
    }

    #[test]
    fn asset_name_rules() {
        assert!(is_valid_asset_name("3f9a1c7d5e2b8046.png"));
        assert!(is_valid_asset_name("3f9a1c7d5e2b8046.webp"));
        assert!(!is_valid_asset_name("3f9a1c7d5e2b8046.gif"));
        assert!(!is_valid_asset_name("3F9A1C7D5E2B8046.png"));
        assert!(!is_valid_asset_name("3f9a1c7d5e2b804.png"));
        assert!(!is_valid_asset_name("../../etc/passwd"));
        assert!(!is_valid_asset_name("3f9a1c7d5e2b8046"));
    }

    #[test]
    fn asset_refs_extraction() {
        let md = "正文\n![截图](assets/3f9a1c7d5e2b8046.png)\n\
                  另见 assets/00112233445566aa.jpeg 与非法 assets/../x.png\n\
                  HTML <img src=\"assets/aabbccddeeff0011.webp\">\n";
        let refs = extract_asset_refs(md);
        assert!(refs.contains(&"3f9a1c7d5e2b8046.png".to_string()));
        assert!(refs.contains(&"00112233445566aa.jpeg".to_string()));
        assert!(refs.contains(&"aabbccddeeff0011.webp".to_string()));
        assert_eq!(refs.len(), 3);
    }

    #[test]
    fn orphans_are_filtered_by_reference_and_grace() {
        let dir = temp_dir("orphan");
        let assets = dir.join(ASSETS_DIR);
        fs::create_dir_all(&assets).unwrap();

        fs::write(assets.join("aaaaaaaaaaaaaaaa.png"), b"x").unwrap();
        fs::write(assets.join("bbbbbbbbbbbbbbbb.png"), b"x").unwrap();
        fs::write(dir.join("笔记.md"), "![a](assets/aaaaaaaaaaaaaaaa.png)").unwrap();

        let mut referenced = HashSet::new();
        referenced.insert("aaaaaaaaaaaaaaaa.png".to_string());

        let now = SystemTime::now();
        // 宽限期为 0：未被引用的立刻可回收，被引用的保留
        let orphans = find_orphan_assets(&assets, &referenced, Duration::ZERO, now);
        assert_eq!(orphans.len(), 1);
        assert!(orphans[0].ends_with("bbbbbbbbbbbbbbbb.png"));

        // 宽限期内（远大于文件年龄）不回收
        let orphans = find_orphan_assets(&assets, &referenced, Duration::from_secs(3600), now);
        assert!(orphans.is_empty());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cleanup_keeps_referenced_and_removes_orphan() {
        let dir = temp_dir("cleanup");
        let assets = dir.join(ASSETS_DIR);
        fs::create_dir_all(&assets).unwrap();
        fs::write(assets.join("aaaaaaaaaaaaaaaa.png"), b"x").unwrap();
        fs::write(assets.join("bbbbbbbbbbbbbbbb.png"), b"x").unwrap();
        fs::write(dir.join("A.md"), "![](assets/aaaaaaaaaaaaaaaa.png)").unwrap();
        fs::write(dir.join("B.md"), "").unwrap();
        // 非 markdown 文件不参与引用收集
        fs::write(dir.join("C.txt"), "assets/bbbbbbbbbbbbbbbb.png").unwrap();

        let removed = cleanup_book_orphan_assets(&dir, Duration::ZERO, SystemTime::now());
        assert_eq!(removed, 1);
        assert!(assets.join("aaaaaaaaaaaaaaaa.png").exists());
        assert!(!assets.join("bbbbbbbbbbbbbbbb.png").exists());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exclusive_reference_is_detected() {
        let dir = temp_dir("exclusive");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("A.md"),
            "![](assets/aaaaaaaaaaaaaaaa.png)![](assets/bbbbbbbbbbbbbbbb.png)",
        )
        .unwrap();
        fs::write(dir.join("B.md"), "![](assets/bbbbbbbbbbbbbbbb.png)").unwrap();

        let others = collect_referenced_assets_except(&dir, "A.md");
        assert!(others.contains("bbbbbbbbbbbbbbbb.png"));
        assert!(!others.contains("aaaaaaaaaaaaaaaa.png"));

        let all = collect_referenced_assets(&dir);
        assert_eq!(all.len(), 2);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn empty_or_missing_dirs_are_safe() {
        let dir = temp_dir("missing");
        let missing = dir.join("nope");
        assert!(collect_referenced_assets(&missing).is_empty());
        assert!(list_note_files(&missing).is_empty());
        assert_eq!(
            cleanup_book_orphan_assets(&missing, Duration::ZERO, SystemTime::now()),
            0
        );
        assert!(find_orphan_assets(&missing, &HashSet::new(), Duration::ZERO, SystemTime::now())
            .is_empty());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn listing_is_sorted_by_mtime_desc() {
        let dir = temp_dir("list");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("旧.md"), "a").unwrap();
        sleep(Duration::from_millis(20));
        fs::write(dir.join("新.md"), "b").unwrap();
        // .yjs 与其它扩展名不能被当成笔记
        fs::write(dir.join("旧.yjs"), "x").unwrap();
        fs::write(dir.join("readme.txt"), "x").unwrap();

        let files = list_note_files(&dir);
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["新.md", "旧.md"]);
        assert!(files[0].1 >= files[1].1);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn image_ext_sniffing() {
        assert_eq!(detect_image_ext(&[0x89, b'P', b'N', b'G', 0]), "png");
        assert_eq!(detect_image_ext(&[0xFF, 0xD8, 0xFF, 0xE0]), "jpg");
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&[0, 0, 0, 0]);
        webp.extend_from_slice(b"WEBP");
        assert_eq!(detect_image_ext(&webp), "webp");
        assert_eq!(detect_image_ext(b"garbage"), "png");
    }
}
