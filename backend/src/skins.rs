use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn default_style() -> String {
    "style.css".to_string()
}

fn default_revision() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkinManifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_style", alias = "css")]
    pub style: String,
    #[serde(default)]
    pub scripts: Vec<String>,
}

impl SkinManifest {
    pub fn validate(&self, root: &Path) -> Vec<String> {
        let mut errors = Vec::new();
        if !valid_skin_id(&self.id) {
            errors.push("skin.json.id 必须是 1-64 位小写字母、数字或连字符，且不能以连字符开头或结尾".to_string());
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 64 {
            errors.push("skin.json.name 必填，且不超过 64 个字符".to_string());
        }
        if self.version.trim().is_empty() || self.version.chars().count() > 32 {
            errors.push("skin.json.version 必填，且不超过 32 个字符".to_string());
        }
        if self.description.chars().count() > 500 {
            errors.push("skin.json.description 不超过 500 个字符".to_string());
        }
        if self.author.chars().count() > 64 {
            errors.push("skin.json.author 不超过 64 个字符".to_string());
        }
        if !valid_relative_file(&self.style) {
            errors.push("skin.json.style 必须是包内相对路径".to_string());
        } else if !safe_join(root, &self.style).map(|p| p.is_file()).unwrap_or(false) {
            errors.push(format!("样式文件不存在：{}", self.style));
        }
        if self.scripts.len() > 16 {
            errors.push("skin.json.scripts 最多 16 个脚本".to_string());
        }
        for script in &self.scripts {
            if !valid_relative_file(script) {
                errors.push(format!("skin.json.scripts 包含非法路径：{}", script));
            } else if !safe_join(root, script).map(|p| p.is_file()).unwrap_or(false) {
                errors.push(format!("脚本文件不存在：{}", script));
            }
        }
        errors
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkinMeta {
    #[serde(default)]
    pub skin_id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "default_revision")]
    pub revision: u64,
    #[serde(default)]
    pub submitted_at: String,
    #[serde(default)]
    pub connection_id: Option<String>,
    #[serde(default)]
    pub client_name: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SkinPackage {
    pub manifest: SkinManifest,
    pub meta: SkinMeta,
}

#[derive(Debug, Clone)]
pub struct SkinRecord {
    pub id: String,
    pub dir: PathBuf,
    pub active: Option<SkinPackage>,
    pub pending: Option<SkinPackage>,
}

pub fn skins_root() -> PathBuf {
    crate::apps::registry::work_root().join("skins")
}

pub fn valid_skin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

fn valid_relative_file(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    !normalized.is_empty()
        && !normalized.starts_with('/')
        && !normalized.contains("..")
        && !normalized.contains('\0')
}

pub fn safe_join(base: &Path, relative: &str) -> Option<PathBuf> {
    let rel = relative.replace('\\', "/");
    if rel.starts_with('/') || rel.contains("..") || rel.contains('\0') {
        return None;
    }
    let mut path = base.to_path_buf();
    let mut pushed = false;
    for segment in rel.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        path.push(segment);
        pushed = true;
    }
    if !pushed {
        return None;
    }
    Some(path)
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str::<T>(&content).ok()
}

pub fn read_meta(dir: &Path, skin_id: &str) -> SkinMeta {
    match read_json::<SkinMeta>(&dir.join("meta.json")) {
        Some(mut meta) => {
            if meta.skin_id.is_empty() {
                meta.skin_id = skin_id.to_string();
            }
            if meta.revision == 0 {
                meta.revision = 1;
            }
            meta
        }
        None => SkinMeta {
            skin_id: skin_id.to_string(),
            version: String::new(),
            revision: 1,
            submitted_at: fs::metadata(dir)
                .and_then(|m| m.modified())
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default(),
            connection_id: None,
            client_name: None,
        },
    }
}

pub fn write_meta(dir: &Path, meta: &SkinMeta) -> Result<(), String> {
    let text = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("meta.json"), text).map_err(|e| e.to_string())
}

fn load_package(dir: &Path, skin_id: &str) -> Option<SkinPackage> {
    let manifest = read_json::<SkinManifest>(&dir.join("skin.json"))?;
    if !valid_skin_id(&manifest.id) {
        return None;
    }
    Some(SkinPackage {
        manifest,
        meta: read_meta(dir, skin_id),
    })
}

pub fn load(skin_id: &str) -> Option<SkinRecord> {
    if !valid_skin_id(skin_id) {
        return None;
    }
    let dir = skins_root().join(skin_id);
    if !dir.is_dir() {
        return None;
    }
    let active = load_package(&dir, skin_id);
    let pending = load_package(&dir.join("pending"), skin_id);
    if active.is_none() && pending.is_none() {
        return None;
    }
    Some(SkinRecord {
        id: skin_id.to_string(),
        dir,
        active,
        pending,
    })
}

pub fn scan() -> Vec<SkinRecord> {
    let mut records = Vec::new();
    let entries = match fs::read_dir(skins_root()) {
        Ok(e) => e,
        Err(_) => return records,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let id = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) if !name.starts_with('.') && valid_skin_id(name) => name.to_string(),
            _ => continue,
        };
        if let Some(record) = load(&id) {
            records.push(record);
        }
    }
    records.sort_by(|a, b| a.id.cmp(&b.id));
    records
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SkinState {
    #[serde(default)]
    active: Option<String>,
}

fn state_path() -> PathBuf {
    skins_root().join("state.json")
}

pub fn active_skin_id() -> Option<String> {
    let state = read_json::<SkinState>(&state_path())?;
    let id = state.active?;
    if !valid_skin_id(&id) {
        return None;
    }
    let dir = skins_root().join(&id);
    if dir.join("skin.json").is_file() {
        Some(id)
    } else {
        None
    }
}

pub fn set_active_skin(skin_id: Option<&str>) -> Result<(), String> {
    if let Some(id) = skin_id {
        if !valid_skin_id(id) || !skins_root().join(id).join("skin.json").is_file() {
            return Err("SKIN_NOT_FOUND".to_string());
        }
    }
    let state = SkinState {
        active: skin_id.map(|s| s.to_string()),
    };
    fs::create_dir_all(skins_root()).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
    fs::write(state_path(), text).map_err(|e| e.to_string())
}

pub fn package_dir(skin_id: &str, target: &str) -> Option<PathBuf> {
    if !valid_skin_id(skin_id) {
        return None;
    }
    let dir = skins_root().join(skin_id);
    let package_dir = if target == "pending" {
        dir.join("pending")
    } else {
        dir
    };
    if package_dir.join("skin.json").is_file() {
        Some(package_dir)
    } else {
        None
    }
}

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

fn clear_dir(dir: &Path, keep: &[&str]) -> Result<(), String> {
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

fn backup_stamp(skin_dir: &Path) -> String {
    let base = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let root = skin_dir.join("backup");
    let mut stamp = base.clone();
    let mut seq = 2;
    while root.join(&stamp).exists() {
        stamp = format!("{}-{}", base, seq);
        seq += 1;
    }
    stamp
}

fn backup_current(skin_dir: &Path) -> Result<PathBuf, String> {
    if !skin_dir.join("skin.json").is_file() {
        return Ok(PathBuf::new());
    }
    let target = skin_dir.join("backup").join(backup_stamp(skin_dir));
    copy_package(skin_dir, &target)?;
    Ok(target)
}

pub fn package_manifest(dir: &Path) -> Option<SkinManifest> {
    read_json::<SkinManifest>(&dir.join("skin.json"))
}

pub fn package_skin_id(dir: &Path) -> Option<String> {
    let manifest = package_manifest(dir)?;
    if valid_skin_id(&manifest.id) {
        Some(manifest.id)
    } else {
        None
    }
}

pub fn install_package(package_root: &Path, skin_id: &str, overwrite: bool) -> Result<(), String> {
    if !valid_skin_id(skin_id) {
        return Err("SKIN_NOT_FOUND".to_string());
    }
    let manifest = package_manifest(package_root).ok_or_else(|| "SKIN_JSON_INVALID".to_string())?;
    if manifest.id != skin_id || !manifest.validate(package_root).is_empty() {
        return Err("SKIN_JSON_INVALID".to_string());
    }
    let target = skins_root().join(skin_id);
    if target.is_dir() && !overwrite {
        return Err("SKIN_ID_TAKEN".to_string());
    }
    let previous_revision = if target.join("skin.json").is_file() {
        read_meta(&target, skin_id).revision.max(1)
    } else {
        0
    };
    if target.is_dir() {
        if target.join("skin.json").is_file() {
            backup_current(&target)?;
        }
        clear_dir(&target, &["pending", "backup"])?;
    } else {
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    }
    copy_package(package_root, &target)?;
    let mut meta = read_meta(package_root, skin_id);
    meta.skin_id = skin_id.to_string();
    meta.version = manifest.version;
    meta.revision = if previous_revision > 0 {
        previous_revision.saturating_add(1)
    } else {
        meta.revision.max(1)
    };
    if meta.submitted_at.trim().is_empty() {
        meta.submitted_at = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }
    write_meta(&target, &meta)?;
    Ok(())
}

pub fn write_pending(skin_id: &str, source: &Path, meta: &SkinMeta) -> Result<(), String> {
    let skin_dir = skins_root().join(skin_id);
    let pending_dir = skin_dir.join("pending");
    if pending_dir.is_dir() {
        fs::remove_dir_all(&pending_dir).map_err(|e| e.to_string())?;
    }
    copy_package(source, &pending_dir)?;
    write_meta(&pending_dir, meta)?;
    Ok(())
}

pub fn accept_pending(skin_id: &str) -> Result<(), String> {
    let record = load(skin_id).ok_or_else(|| "SKIN_NOT_FOUND".to_string())?;
    let pending = record.pending.ok_or_else(|| "SKIN_UPDATE_NOT_FOUND".to_string())?;
    if record.active.is_some() {
        backup_current(&record.dir)?;
        clear_dir(&record.dir, &["pending", "backup"])?;
    } else {
        clear_dir(&record.dir, &["pending", "backup"])?;
    }
    let pending_dir = record.dir.join("pending");
    copy_package(&pending_dir, &record.dir)?;
    let mut meta = pending.meta;
    meta.revision = record
        .active
        .as_ref()
        .map(|pkg| pkg.meta.revision.saturating_add(1))
        .unwrap_or(1);
    meta.version = pending.manifest.version;
    write_meta(&record.dir, &meta)?;
    fs::remove_dir_all(&pending_dir).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn reject_pending(skin_id: &str) -> Result<(), String> {
    let record = load(skin_id).ok_or_else(|| "SKIN_NOT_FOUND".to_string())?;
    let pending_dir = record.dir.join("pending");
    if pending_dir.is_dir() {
        fs::remove_dir_all(&pending_dir).map_err(|e| e.to_string())?;
    }
    if record.active.is_none() && !record.dir.join("skin.json").is_file() {
        let _ = fs::remove_dir_all(&record.dir);
    }
    Ok(())
}

pub fn delete_skin(skin_id: &str) -> Result<(), String> {
    if !valid_skin_id(skin_id) {
        return Err("SKIN_NOT_FOUND".to_string());
    }
    let dir = skins_root().join(skin_id);
    if !dir.is_dir() {
        return Err("SKIN_NOT_FOUND".to_string());
    }
    if active_skin_id().as_deref() == Some(skin_id) {
        set_active_skin(None)?;
    }
    fs::remove_dir_all(&dir).map_err(|e| e.to_string())
}