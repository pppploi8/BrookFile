use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const TAR_BLOCK: u64 = 512;
const MAX_ENTRY_SIZE: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone)]
pub struct TarEntry {
    offset: u64,
    size: u64,
}

#[derive(Debug)]
pub struct TarPackage {
    pub path: PathBuf,
    entries: HashMap<String, TarEntry>,
}

#[derive(Debug, Clone)]
pub enum AppPackage {
    Dir(PathBuf),
    Tar(Arc<TarPackage>),
}

impl TarPackage {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let file_len = file.metadata().map_err(|e| e.to_string())?.len();
        let mut entries = HashMap::new();
        let mut position = 0u64;
        let mut pending_longname: Option<String> = None;
        let mut pending_pax_path: Option<String> = None;
        let mut header_count = 0usize;

        while position + TAR_BLOCK <= file_len {
            let mut header = [0u8; TAR_BLOCK as usize];
            file.seek(SeekFrom::Start(position)).map_err(|e| e.to_string())?;
            file.read_exact(&mut header).map_err(|e| e.to_string())?;
            if header.iter().all(|byte| *byte == 0) {
                break;
            }
            header_count += 1;
            if header_count > MAX_ENTRIES {
                return Err("TAR_TOO_MANY_ENTRIES".to_string());
            }

            let size = tar_size(&header[124..136])?;
            let typeflag = header[156];
            let data_offset = position
                .checked_add(TAR_BLOCK)
                .ok_or_else(|| "TAR_OFFSET_OVERFLOW".to_string())?;
            let padded_size = size
                .checked_add(TAR_BLOCK - 1)
                .ok_or_else(|| "TAR_SIZE_OVERFLOW".to_string())?
                / TAR_BLOCK
                * TAR_BLOCK;
            let next_position = data_offset
                .checked_add(padded_size)
                .ok_or_else(|| "TAR_OFFSET_OVERFLOW".to_string())?;

            match typeflag {
                b'L' => {
                    let name = read_tar_data(&mut file, data_offset, size)?;
                    let text = String::from_utf8_lossy(&name);
                    pending_longname = text.lines().next().map(str::to_string);
                }
                b'x' => {
                    let data = read_tar_data(&mut file, data_offset, size)?;
                    if let Some(path) = pax_path(&data) {
                        pending_pax_path = Some(path);
                    }
                }
                b'0' | 0 => {
                    let raw_path = pending_pax_path
                        .take()
                        .or_else(|| pending_longname.take())
                        .unwrap_or_else(|| tar_path(&header));
                    if let Some(rel) = normalize_rel(&raw_path) {
                        if !rel.is_empty() {
                            if size > MAX_ENTRY_SIZE {
                                return Err("TAR_ENTRY_TOO_LARGE".to_string());
                            }
                            entries.insert(rel, TarEntry {
                                offset: data_offset,
                                size,
                            });
                        }
                    }
                }
                _ => {
                    pending_longname = None;
                    pending_pax_path = None;
                }
            }

            position = next_position;
        }

        if entries.is_empty() {
            return Err("TAR_EMPTY".to_string());
        }

        Ok(Self {
            path: path.to_path_buf(),
            entries,
        })
    }

    fn read(&self, rel: &str) -> Result<Vec<u8>, String> {
        let entry = self.entries.get(rel).ok_or_else(|| "TAR_ENTRY_NOT_FOUND".to_string())?;
        if entry.size > MAX_ENTRY_SIZE {
            return Err("TAR_ENTRY_TOO_LARGE".to_string());
        }
        let mut file = File::open(&self.path).map_err(|e| e.to_string())?;
        let mut bytes = vec![0u8; entry.size as usize];
        file.seek(SeekFrom::Start(entry.offset)).map_err(|e| e.to_string())?;
        file.read_exact(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}

impl AppPackage {
    pub fn from_dir(path: PathBuf) -> Self {
        Self::Dir(path)
    }

    pub fn from_tar(path: &Path) -> Result<Self, String> {
        Ok(Self::Tar(Arc::new(TarPackage::open(path)?)))
    }

    pub fn read_file(&self, rel: &str) -> Result<Vec<u8>, String> {
        let rel = normalize_rel(rel).ok_or_else(|| "TAR_PATH_INVALID".to_string())?;
        if rel.is_empty() {
            return Err("TAR_ENTRY_NOT_FOUND".to_string());
        }
        match self {
            Self::Dir(path) => {
                let target = safe_join(path, &rel).ok_or_else(|| "PACKAGE_PATH_INVALID".to_string())?;
                if !target.is_file() {
                    return Err("PACKAGE_FILE_NOT_FOUND".to_string());
                }
                fs::read(&target).map_err(|e| e.to_string())
            }
            Self::Tar(archive) => archive.read(&rel),
        }
    }

    pub fn read_text(&self, rel: &str) -> Result<String, String> {
        let bytes = self.read_file(rel)?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    pub fn exists(&self, rel: &str) -> bool {
        let Some(rel) = normalize_rel(rel) else {
            return false;
        };
        if rel.is_empty() {
            return false;
        }
        match self {
            Self::Dir(path) => safe_join(path, &rel).is_some_and(|target| target.is_file()),
            Self::Tar(archive) => archive.entries.contains_key(&rel),
        }
    }
}

pub fn normalize_rel(raw: &str) -> Option<String> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains('\0') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for segment in normalized.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

fn safe_join(base: &Path, rel: &str) -> Option<PathBuf> {
    let rel = normalize_rel(rel)?;
    if rel.is_empty() {
        return None;
    }
    let mut path = base.to_path_buf();
    for segment in rel.split('/') {
        path.push(segment);
    }
    Some(path)
}

fn tar_size(field: &[u8]) -> Result<u64, String> {
    if field.first().copied() == Some(0x80) {
        let mut value: u64 = 0;
        for byte in &field[1..] {
            value = value.checked_mul(256).ok_or_else(|| "TAR_SIZE_OVERFLOW".to_string())?;
            value = value.checked_add(*byte as u64).ok_or_else(|| "TAR_SIZE_OVERFLOW".to_string())?;
        }
        return Ok(value);
    }
    let text = String::from_utf8_lossy(field);
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).map_err(|_| "TAR_SIZE_INVALID".to_string())
}

fn tar_field(field: &[u8]) -> String {
    let bytes: Vec<u8> = field.iter().copied().take_while(|byte| *byte != 0).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

fn tar_path(header: &[u8]) -> String {
    let name = tar_field(&header[0..100]);
    let prefix = tar_field(&header[345..500]);
    if prefix.is_empty() {
        name
    } else if name.is_empty() {
        prefix
    } else {
        format!("{}/{}", prefix, name)
    }
}

fn read_tar_data(file: &mut File, offset: u64, size: u64) -> Result<Vec<u8>, String> {
    if size > 64 * 1024 {
        return Err("TAR_METADATA_TOO_LARGE".to_string());
    }
    let mut bytes = vec![0u8; size as usize];
    file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    file.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn pax_path(data: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(data);
    for line in text.lines() {
        let (_, value) = line.split_once(' ')?;
        if let Some(path) = value.strip_prefix("path=") {
            return Some(path.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_rejects_parent_segments() {
        assert_eq!(normalize_rel("site/index.html"), Some("site/index.html".to_string()));
        assert_eq!(normalize_rel("../app.json"), None);
        assert_eq!(normalize_rel("/app.json"), None);
        assert_eq!(normalize_rel("a/../../b"), None);
    }
}
