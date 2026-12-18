use crate::apps::manifest::Manifest;
use crate::apps::package::AppPackage;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub const SOURCE_APP: &str = "app";
pub const SOURCE_BUILTIN: &str = "builtin";

fn default_revision() -> u64 {
    1
}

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
    pub package: Arc<AppPackage>,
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

pub fn dev_data_root() -> PathBuf {
    work_root().join("dev-apps")
}

pub fn builtin_root() -> PathBuf {
    if let Ok(value) = std::env::var("BROOKFILE_BUILTIN_APPS_DIR") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    if let Some(dir) = &exe_dir {
        let sibling = dir.join("builtin-apps");
        if sibling.exists() {
            return sibling;
        }
    }
    #[cfg(debug_assertions)]
    if std::env::var("BROOKFILE_BUILTIN_APPS_DIR").is_err() {
        for dev in [
            work_root().join("builtin-apps"),
            Path::new(env!("CARGO_MANIFEST_DIR")).join("builtin-apps"),
        ] {
            if dev.exists() {
                return dev;
            }
        }
    }
    exe_dir.unwrap_or_else(work_root).join("builtin-apps")
}

fn builtin_manifest_path(root: &Path) -> PathBuf {
    if let Ok(value) = std::env::var("BROOKFILE_BUILTIN_APPS_MANIFEST") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    root.parent()
        .unwrap_or_else(|| Path::new("."))
        .join("builtin-apps.json")
}

#[derive(Debug, Deserialize, Default)]
struct BuiltinManifest {
    #[serde(default)]
    apps: Vec<String>,
}

static BUILTIN_CACHE: OnceLock<Mutex<Option<Vec<AppRecord>>>> = OnceLock::new();

fn builtin_cache() -> &'static Mutex<Option<Vec<AppRecord>>> {
    BUILTIN_CACHE.get_or_init(|| Mutex::new(None))
}

/// 启动时索引二进制同级的内置应用 tar；只读 tar 头，不解压、不落盘。
pub fn init_builtins() -> Result<usize, String> {
    let records = load_builtin_records()?;
    let count = records.len();
    let mut guard = builtin_cache().lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(records);
    Ok(count)
}

fn builtin_records() -> Vec<AppRecord> {
    let guard = builtin_cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(records) = guard.as_ref() {
        return records.clone();
    }
    drop(guard);
    let records = load_builtin_records().unwrap_or_default();
    let mut guard = builtin_cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(records.clone());
    }
    guard.as_ref().cloned().unwrap_or(records)
}

fn load_builtin_records() -> Result<Vec<AppRecord>, String> {
    let root = builtin_root();
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut records = Vec::new();
    let manifest_path = builtin_manifest_path(&root);
    let names = if manifest_path.is_file() {
        let text = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
        let manifest: BuiltinManifest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        manifest.apps
    } else {
        let mut names = Vec::new();
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let name = match entry.file_name().to_str() {
                    Some(name) => name.to_string(),
                    None => continue,
                };
                if name.ends_with(".tar") {
                    names.push(name);
                }
            }
        }
        names.sort();
        names
    };

    for name in names {
        if name.contains('/') || name.contains('\\') || !name.ends_with(".tar") {
            continue;
        }
        let app_id = name.trim_end_matches(".tar");
        if !valid_app_id(app_id) {
            continue;
        }
        let path = root.join(&name);
        if !path.is_file() {
            continue;
        }
        match load_tar_record(app_id, &path) {
            Ok(record) => records.push(record),
            Err(e) => eprintln!("Skip builtin app {}: {}", name, e),
        }
    }

    #[cfg(debug_assertions)]
    if records.is_empty() {
        records.extend(load_builtin_dir_records(&root));
    }

    records.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    Ok(records)
}

#[cfg(debug_assertions)]
fn load_builtin_dir_records(root: &Path) -> Vec<AppRecord> {
    let mut records = Vec::new();
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return records,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let app_id = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) if valid_app_id(name) => name.to_string(),
            _ => continue,
        };
        if !path.join("app.json").is_file() {
            continue;
        }
        if let Some(record) = load_dir_record(&app_id, &path, SOURCE_BUILTIN) {
            records.push(record);
        }
    }
    records
}

fn load_tar_record(app_id: &str, path: &Path) -> Result<AppRecord, String> {
    let package = Arc::new(AppPackage::from_tar(path)?);
    let manifest: Manifest = match package.read_text("app.json") {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string())?,
        Err(e) => return Err(format!("app.json: {}", e)),
    };
    let submitted_at = fs::metadata(path)
        .and_then(|meta| meta.modified())
        .map(|time| chrono::DateTime::<chrono::Utc>::from(time).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();
    let meta = AppMeta {
        app_id: app_id.to_string(),
        version: manifest.version.clone(),
        revision: 1,
        submitted_at,
        source: SOURCE_BUILTIN.to_string(),
        connection_id: None,
        client_name: None,
        builtin: true,
    };
    Ok(AppRecord {
        app_id: app_id.to_string(),
        dir: path.to_path_buf(),
        package,
        meta,
        manifest,
        pending: None,
        source: SOURCE_BUILTIN.to_string(),
    })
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

fn load_dir_record(app_id: &str, dir: &Path, source: &str) -> Option<AppRecord> {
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
        package: Arc::new(AppPackage::from_dir(dir.to_path_buf())),
        meta,
        manifest,
        pending,
        source: source.to_string(),
    })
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

fn scan_app_root() -> Vec<AppRecord> {
    let mut records: Vec<AppRecord> = Vec::new();
    let entries = match fs::read_dir(apps_root()) {
        Ok(entries) => entries,
        Err(_) => return records,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let app_id = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) if !name.starts_with('.') && valid_app_id(name) => name.to_string(),
            _ => continue,
        };
        if !path.join("app.json").is_file() {
            continue;
        }
        if let Some(record) = load_dir_record(&app_id, &path, SOURCE_APP) {
            records.push(record);
        }
    }
    records
}

pub fn scan() -> Vec<AppRecord> {
    let mut records = scan_app_root();
    records.extend(builtin_records());
    records.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    records
}

pub fn load(app_id: &str) -> Option<AppRecord> {
    if !valid_app_id(app_id) {
        return None;
    }
    let app_dir = apps_root().join(app_id);
    if app_dir.is_dir() && app_dir.join("app.json").is_file() {
        return load_dir_record(app_id, &app_dir, SOURCE_APP);
    }
    builtin_records()
        .into_iter()
        .find(|record| record.app_id == app_id)
}

pub fn is_builtin_id(app_id: &str) -> bool {
    builtin_records().iter().any(|record| record.app_id == app_id)
}

pub fn app_dir_of(app_id: &str) -> Option<PathBuf> {
    let app_dir = apps_root().join(app_id);
    if app_dir.is_dir() {
        return Some(app_dir);
    }
    builtin_records()
        .into_iter()
        .find(|record| record.app_id == app_id)
        .map(|record| record.dir)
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
