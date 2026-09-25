//! 业务隔离空间 → 工作目录。
//!
//! 一个业务空间 = 一个工作目录，会话持久化由 pi 按该目录自行完成（权限、工具集
//! 都以该目录为边界）。目录名里带上用户 id，保证不同用户永不共用。

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// AI 数据根：进程当前目录下的 `ai-agents/`（与 `database.db` 同级的数据根）。
pub fn root() -> PathBuf {
    match std::env::current_dir() {
        Ok(dir) => dir.join("ai-agents"),
        Err(_) => PathBuf::from("ai-agents"),
    }
}

/// 模型的磁盘快照路径。
pub fn models_cache_path() -> PathBuf {
    root().join("models.cache.json")
}

/// 安装状态探测结果的磁盘快照路径。
///
/// 探测要起子进程，而概览接口被设置页与对话界面反复调用，所以结果落盘、跨进程复用。
pub fn detect_cache_path() -> PathBuf {
    root().join("detect.json")
}

/// 把任意空间 id 转成安全的目录名：仅保留 ASCII 字母数字与 `-_.`，
/// 其余替换为 `_`，截断到 60 字符并追加内容哈希前缀防碰撞。
pub fn safe_name(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            cleaned.push(ch);
        } else {
            cleaned.push('_');
        }
    }
    let cleaned: String = cleaned.chars().take(60).collect();
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let digest = hasher.finalize();
    let hash = hex::encode(&digest[..3]);
    format!("{}-{}", cleaned, hash)
}

/// 业务空间的工作目录：`ai-agents/{safe(user:space)}/`。
pub fn workdir(user_id: &str, space_id: &str) -> PathBuf {
    let effective = format!("{}:{}", user_id, space_id);
    root().join(safe_name(&effective))
}

/// 确保工作目录存在。
pub fn ensure(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("创建工作目录失败: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_name_is_stable_and_short() {
        let a = safe_name("ebook:user-1:book-9");
        let b = safe_name("ebook:user-1:book-9");
        assert_eq!(a, b);
        assert!(a.chars().count() <= 67);
        assert!(a.chars().all(|c| c.is_ascii() && (c.is_ascii_alphanumeric() || "-_.".contains(c))));
        assert_ne!(a, safe_name("ebook:user-1:book-8"));
    }
}
