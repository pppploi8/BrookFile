use std::env;
use std::path::{Path, PathBuf};

fn valid_command_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.contains('\0')
        && !name.contains('/')
        && !name.contains('\\')
}

/// 类似 which 的进程内查找，不调用系统 which 命令。
pub fn resolve_command(name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if !valid_command_name(name) {
        return Err("PROGRAM_INVALID".to_string());
    }
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        if let Some(found) = find_in_dir(&dir, name) {
            return Ok(found);
        }
    }
    Err("PROGRAM_NOT_FOUND".to_string())
}

#[cfg(unix)]
fn find_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidate = dir.join(name);
    if is_executable_file(&candidate) {
        return std::fs::canonicalize(candidate).ok().map(normalize_program_path);
    }
    None
}

#[cfg(windows)]
fn normalize_program_path(path: PathBuf) -> PathBuf {
    let value = path.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\") {
        if rest.starts_with("UNC\\") {
            return PathBuf::from(format!(r"\\{}", &rest[4..]));
        }
        if rest.as_bytes().get(1) == Some(&b':') {
            return PathBuf::from(rest);
        }
    }
    path
}

#[cfg(not(windows))]
fn normalize_program_path(path: PathBuf) -> PathBuf {
    path
}

#[cfg(windows)]
fn find_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if is_executable_file(&direct) {
        return std::fs::canonicalize(direct).ok().map(normalize_program_path);
    }
    if Path::new(name).extension().is_some() {
        return None;
    }
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    for ext in pathext.split(';') {
        let ext = ext.trim();
        if ext.is_empty() {
            continue;
        }
        let candidate = dir.join(format!("{}{}", name, ext));
        if is_executable_file(&candidate) {
            return std::fs::canonicalize(candidate).ok().map(normalize_program_path);
        }
    }
    None
}

pub fn is_executable_file(path: &Path) -> bool {
    let metadata = match std::fs::metadata(path) {
        Ok(value) => value,
        Err(_) => return false,
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return metadata.permissions().mode() & 0o111 != 0;
    }
    #[cfg(windows)]
    {
        return path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| matches!(value.to_ascii_lowercase().as_str(), "exe" | "com"))
            .unwrap_or(false);
    }
    #[cfg(not(any(unix, windows)))]
    {
        true
    }
}

/// 用户手动选择的程序必须是绝对路径、真实文件且可执行。
pub fn canonical_program_path(value: &str) -> Result<PathBuf, String> {
    let value = value.trim();
    if value.is_empty() || value.contains('\0') {
        return Err("PROGRAM_INVALID".to_string());
    }
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err("PROGRAM_INVALID".to_string());
    }
    let path = std::fs::canonicalize(path).map_err(|_| "PROGRAM_NOT_FOUND".to_string())?;
    if !is_executable_file(&path) {
        return Err("PROGRAM_NOT_EXECUTABLE".to_string());
    }
    Ok(normalize_program_path(path))
}
