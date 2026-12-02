use crate::models::AiUserDir;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Read,
    Write,
    Delete,
}

impl Need {
    fn required_level(self) -> u8 {
        match self {
            Need::Read => 1,
            Need::Write => 2,
            Need::Delete => 3,
        }
    }
}

fn permission_level(permission: &str) -> u8 {
    match permission {
        "readonly" => 1,
        "readwrite" => 2,
        "all" => 3,
        _ => 0,
    }
}

pub struct AccessScope {
    pub root: PathBuf,
    pub dirs: Vec<AiUserDir>,
}

impl AccessScope {
    pub fn new(root: PathBuf, dirs: Vec<AiUserDir>) -> Self {
        AccessScope { root, dirs }
    }

    pub fn load(models: &crate::ai::AiModels, user_id: &str) -> Result<Option<Self>, String> {
        let user = models.user_model.get_user_full(user_id)?;
        let root = match user.and_then(|u| u.root_path) {
            Some(rp) if !rp.trim().is_empty() => PathBuf::from(rp),
            _ => return Ok(None),
        };
        let dirs = models.dir_model.list(user_id)?;
        Ok(Some(AccessScope::new(root, dirs)))
    }

    pub fn normalize_rel(path: &str) -> Result<String, String> {
        let mut out: Vec<&str> = Vec::new();
        for seg in path.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." || seg.contains('\\') || seg.contains('\0') {
                return Err("PATH_INVALID".to_string());
            }
            out.push(seg);
        }
        Ok(out.join("/"))
    }

    fn find(&self, rel: &str) -> Option<&AiUserDir> {
        let mut best: Option<&AiUserDir> = None;
        for dir in &self.dirs {
            let dp = dir.path.trim_matches('/');
            let matched = dp.is_empty() || rel == dp || rel.starts_with(&format!("{}/", dp));
            if matched {
                let better = match best {
                    None => true,
                    Some(prev) => prev.path.trim_matches('/').len() < dp.len(),
                };
                if better {
                    best = Some(dir);
                }
            }
        }
        best
    }

    /// Ok() 返回命中的授权目录路径；Err() 返回拒绝原因（写入活动记录的 reason）。
    pub fn authorize(&self, rel: &str, need: Need) -> Result<String, String> {
        let dir = match self.find(rel) {
            Some(d) => d,
            None => return Err("NOT_AUTHORIZED".to_string()),
        };
        if permission_level(&dir.permission) < need.required_level() {
            return Err("INSUFFICIENT_PERMISSION".to_string());
        }
        Ok(dir.path.clone())
    }

    pub fn abs(&self, rel: &str) -> PathBuf {
        if rel.is_empty() {
            self.root.clone()
        } else {
            self.root.join(rel)
        }
    }

    /// 防软链接逃逸：真实路径必须落在真实根目录内。
    pub fn ensure_real_under_root(&self, abs: &Path) -> Result<(), String> {
        let root_canon = std::fs::canonicalize(&self.root).map_err(|_| "PATH_NOT_FOUND".to_string())?;
        let target_canon = match std::fs::canonicalize(abs) {
            Ok(p) => p,
            Err(_) => {
                let parent = abs.parent().ok_or_else(|| "PATH_NOT_FOUND".to_string())?;
                match std::fs::canonicalize(parent) {
                    Ok(p) => p.join(abs.file_name().unwrap_or_default()),
                    Err(_) => return Err("PATH_NOT_FOUND".to_string()),
                }
            }
        };
        if !target_canon.starts_with(&root_canon) {
            return Err("NOT_AUTHORIZED".to_string());
        }
        Ok(())
    }

    pub fn display_path(rel: &str) -> String {
        if rel.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", rel)
        }
    }
}
