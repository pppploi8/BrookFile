use crate::apps::manifest::Manifest;
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const SOURCE_APP: &str = "app";
pub const SOURCE_BUILTIN: &str = "builtin";

fn default_revision() -> u64 {
    1
}
pub const BUILTIN_IDS: &[&str] = &["notes", "passwords", "ebooks", "schedule"];

#[derive(Embed)]
#[folder = "builtin-apps"]
struct BuiltinAssets;


#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppMeta {
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "default_revision")]
    pub revision: u64,
    #[serde(default)]
    pub submitted_at: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub connection_id: Option<String>,
    #[serde(default)]
    pub client_name: Option<String>,
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone)]
pub struct AppRecord {
    pub app_id: String,
    pub dir: PathBuf,
    pub meta: AppMeta,
    pub manifest: Manifest,
    pub pending: Option<(AppMeta, Manifest)>,
    pub source: String,
}

impl AppRecord {
    pub fn is_builtin(&self) -> bool {
        self.source == SOURCE_BUILTIN || self.meta.builtin
    }

    pub fn pending_dir(&self) -> PathBuf {
        self.dir.join("pending")
    }

    pub fn effective_version(&self) -> String {
        if self.manifest.version.is_empty() {
            self.meta.version.clone()
        } else {
            self.manifest.version.clone()
        }
    }

    pub fn revision(&self) -> u64 {
        if self.is_builtin() {
            0
        } else {
            self.meta.revision.max(1)
        }
    }
}

pub fn work_root() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn apps_root() -> PathBuf {
    work_root().join("apps")
}

pub fn builtin_root() -> PathBuf {
    work_root().join(".builtin-apps")
}

fn embedded_builtin_file(path: &str) -> Option<Vec<u8>> {
    BuiltinAssets::get(path).map(|file| file.data.into_owned())
}

/// 把随二进制发布的内置应用同步到工作目录。内置应用不可删除，
/// 每次启动覆盖包内容，但保留 meta.json / backup / pending。
pub fn install_builtins() -> Result<(), String> {
    let root = builtin_root();
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    for app_id in BUILTIN_IDS {
        let prefix = format!("{}/", app_id);
        let paths: Vec<String> = BuiltinAssets::iter()
            .filter(|path| path.starts_with(&prefix))
            .map(|path| path.to_string())
            .collect();
        if paths.is_empty() {
            continue;
        }
        let target = root.join(app_id);
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("builtin-apps");
        let same_as_source = fs::canonicalize(&target).ok() == fs::canonicalize(&source).ok();
        if !same_as_source {
            clear_dir(&target, &["meta.json", "backup", "pending"])?;
        }
        for path in paths {
            let bytes = match embedded_builtin_file(&path) {
                Some(bytes) => bytes,
                None => continue,
            };
            let rel = path.trim_start_matches(&prefix);
            let dest = match safe_join(&target, rel) {
                Some(dest) => dest,
                None => continue,
            };
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&dest, bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn valid_app_id(app_id: &str) -> bool {
    !app_id.is_empty()
        && app_id.len() <= 64
        && app_id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !app_id.starts_with('-')
        && !app_id.ends_with('-')
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str::<T>(&content).ok()
}

pub fn write_meta(dir: &Path, meta: &AppMeta) -> Result<(), String> {
    let text = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("meta.json"), text).map_err(|e| e.to_string())
}

pub fn load_meta(dir: &Path, app_id: &str, builtin: bool) -> AppMeta {
    match read_json::<AppMeta>(&dir.join("meta.json")) {
        Some(meta) => meta,
        None => AppMeta {
            app_id: app_id.to_string(),
            version: String::new(),
            revision: 1,
            submitted_at: fs::metadata(dir)
                .and_then(|m| m.modified())
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default(),
            source: if builtin { SOURCE_BUILTIN.to_string() } else { SOURCE_APP.to_string() },
            connection_id: None,
            client_name: None,
            builtin,
        },
    }
}

fn load_record(app_id: &str, dir: &Path, source: &str) -> Option<AppRecord> {
    let manifest = read_json::<Manifest>(&dir.join("app.json"))?;
    let builtin = source == SOURCE_BUILTIN;
    let mut meta = load_meta(dir, app_id, builtin);
    if meta.app_id.is_empty() {
        meta.app_id = app_id.to_string();
    }
    if meta.revision == 0 {
        meta.revision = 1;
    }
    if meta.source.is_empty() {
        meta.source = source.to_string();
    }
    if meta.builtin != builtin {
        meta.builtin = builtin;
    }

    let pending_dir = dir.join("pending");
    let pending = if pending_dir.is_dir() {
        match read_json::<Manifest>(&pending_dir.join("app.json")) {
            Some(pending_manifest) => {
                let mut pending_meta = load_meta(&pending_dir, app_id, builtin);
                if pending_meta.app_id.is_empty() {
                    pending_meta.app_id = app_id.to_string();
                }
                if pending_meta.revision == 0 {
                    pending_meta.revision = 1;
                }
                Some((pending_meta, pending_manifest))
            }
            None => None,
        }
    } else {
        None
    };

    Some(AppRecord {
        app_id: app_id.to_string(),
        dir: dir.to_path_buf(),
        meta,
        manifest,
        pending,
        source: source.to_string(),
    })
}

pub fn scan() -> Vec<AppRecord> {
    let mut records: Vec<AppRecord> = Vec::new();
    for (root, source) in [(apps_root(), SOURCE_APP), (builtin_root(), SOURCE_BUILTIN)] {
        let entries = match fs::read_dir(&root) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let app_id = match path.file_name().and_then(|n| n.to_str()) {
                Some(name) if !name.starts_with('.') && valid_app_id(name) => name.to_string(),
                _ => continue,
            };
            if !path.join("app.json").is_file() {
                continue;
            }
            if let Some(record) = load_record(&app_id, &path, source) {
                records.push(record);
            }
        }
    }
    records.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    records
}

pub fn load(app_id: &str) -> Option<AppRecord> {
    if !valid_app_id(app_id) {
        return None;
    }
    let app_dir = apps_root().join(app_id);
    if app_dir.is_dir() && app_dir.join("app.json").is_file() {
        return load_record(app_id, &app_dir, SOURCE_APP);
    }
    let builtin_dir = builtin_root().join(app_id);
    if builtin_dir.is_dir() && builtin_dir.join("app.json").is_file() {
        return load_record(app_id, &builtin_dir, SOURCE_BUILTIN);
    }
    None
}

pub fn app_dir_of(app_id: &str) -> Option<PathBuf> {
    let app_dir = apps_root().join(app_id);
    if app_dir.is_dir() {
        return Some(app_dir);
    }
    let builtin_dir = builtin_root().join(app_id);
    if builtin_dir.is_dir() {
        return Some(builtin_dir);
    }
    None
}

fn safe_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let rel = relative.replace('\\', "/");
    if rel.starts_with('/') || rel.contains("..") || rel.contains('\0') {
        return None;
    }
    let mut path = base.to_path_buf();
    for segment in rel.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        path.push(segment);
    }
    Some(path)
}

/// 解压 zip 到目标目录。拒绝绝对路径与 `..`，并跳过可执行位。
pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<usize, String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut count = 0usize;
    let total_size_limit: u64 = 64 * 1024 * 1024;
    let mut written: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        let target = match safe_join(dest, &name) {
            Some(p) => p,
            None => continue,
        };
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        written += entry.size();
        if written > total_size_limit {
            return Err("PACKAGE_TOO_LARGE".to_string());
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        let mut buffer = Vec::new();
        entry.read_to_end(&mut buffer).map_err(|e| e.to_string())?;
        out.write_all(&buffer).map_err(|e| e.to_string())?;
        count += 1;
    }
    Ok(count)
}

/// 应用目录里除 `backup` / `pending` 之外的文件列表（导出用）。
pub fn package_entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut result = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = match fs::read_dir(&current) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            if path.is_dir() {
                if name == "backup" || name == "pending" {
                    continue;
                }
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(dir) {
                result.push((rel.to_string_lossy().replace('\\', "/"), path.clone()));
            }
        }
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    result
}

pub fn copy_package(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for (rel, path) in package_entries(from) {
        let target = match safe_join(to, &rel) {
            Some(p) => p,
            None => continue,
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::copy(&path, &target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn clear_dir(dir: &Path, keep: &[&str]) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if keep.iter().any(|k| *k == name) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 覆盖前把正在服务的包复制一份到 `backup/{时间戳}`。
pub fn backup_current(app_dir: &Path) -> Result<PathBuf, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let target = app_dir.join("backup").join(stamp);
    copy_package(app_dir, &target)?;
    Ok(target)
}

pub fn remove_app_files(app_dir: &Path) -> Result<(), String> {
    if app_dir.is_dir() {
        let builtin_protected = app_dir.starts_with(builtin_root());
        if builtin_protected {
            return Err("BUILTIN_APP_PROTECTED".to_string());
        }
        fs::remove_dir_all(app_dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}
