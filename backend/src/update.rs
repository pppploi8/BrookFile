use crate::config::Config;
use chrono::{Local, Utc};
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

pub const DEFAULT_MANIFEST_URL: &str = "https://brookfile.pppploi8.top/latest.json";
pub const VERSION: &str = match option_env!("BROOKFILE_VERSION") {
    Some(value) => value,
    None => env!("CARGO_PKG_VERSION"),
};
const MAX_ARCHIVE_ENTRIES: usize = 20000;
const MAX_ARCHIVE_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

pub fn platform_id() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return "linux-x86-64";
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        return "linux-aarch64";
    }
    #[cfg(all(target_os = "linux", target_arch = "arm"))]
    {
        return "linux-armv7-a5";
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return "windows-x86-64";
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return "macos-aarch64";
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        return "macos-x86-64";
    }
    #[allow(unreachable_code)]
    "unknown"
}

pub fn manifest_url() -> String {
    if let Ok(value) = std::env::var("BROOKFILE_UPDATE_MANIFEST_URL") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(value) = Config::global().update_manifest_url.as_deref() {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_MANIFEST_URL.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogEntry {
    pub version: String,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub changes_en: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub schema: u32,
    pub version: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub release_url: Option<String>,
    #[serde(default)]
    pub changelog: Vec<ChangelogEntry>,
    #[serde(default)]
    pub platforms: HashMap<String, PlatformAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformAsset {
    #[serde(default)]
    pub asset: String,
    pub url: String,
    pub binary: String,
    pub updater: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckedUpdate {
    pub current_version: String,
    pub platform: String,
    pub latest_version: String,
    pub has_update: bool,
    pub published_at: Option<String>,
    pub release_url: Option<String>,
    pub changelog: Vec<ChangelogEntry>,
    pub asset_size: u64,
}

pub struct UpdateCheck {
    pub manifest: Manifest,
    pub asset: PlatformAsset,
    pub checked: CheckedUpdate,
}

#[derive(Debug, Clone, Default)]
pub struct ProxyConfig {
    pub enabled: bool,
    pub url: String,
}

fn parse_version(value: &str) -> Option<Vec<u64>> {
    let trimmed = value.trim().trim_start_matches('v');
    let core = trimmed.split(['-', '+']).next().unwrap_or(trimmed);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut numbers = Vec::with_capacity(parts.len());
    for part in parts {
        numbers.push(part.parse::<u64>().ok()?);
    }
    while numbers.last() == Some(&0) && numbers.len() > 1 {
        numbers.pop();
    }
    Some(numbers)
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => latest.trim() != current.trim(),
    }
}

fn changelog_between(manifest: &Manifest, current: &str) -> Vec<ChangelogEntry> {
    let (Some(current_version), Some(latest_version)) =
        (parse_version(current), parse_version(&manifest.version))
    else {
        return Vec::new();
    };
    manifest
        .changelog
        .iter()
        .filter(|entry| {
            parse_version(&entry.version)
                .map(|version| version > current_version && version <= latest_version)
                .unwrap_or(false)
        })
        .cloned()
        .collect()
}

fn build_http_client(proxy: &ProxyConfig, timeout: Option<Duration>) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::limited(10))
        .user_agent(format!("BrookFile/{}", VERSION));
    if let Some(value) = timeout {
        builder = builder.timeout(value);
    }
    if proxy.enabled && !proxy.url.trim().is_empty() {
        let parsed = reqwest::Proxy::all(proxy.url.trim()).map_err(|e| e.to_string())?;
        builder = builder.proxy(parsed);
    }
    builder.build().map_err(|e| e.to_string())
}

pub fn validate_proxy_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    let scheme = url.scheme().to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https" | "socks5" | "socks5h") {
        return false;
    }
    if url.host_str().is_none() || url.port().is_none() {
        return false;
    }
    let path = url.path();
    if !path.is_empty() && path != "/" {
        return false;
    }
    if url.query().is_some() || url.fragment().is_some() {
        return false;
    }
    true
}

pub fn mask_proxy_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(mut url) = reqwest::Url::parse(trimmed) else {
        return String::new();
    };
    if url.password().is_some() {
        let _ = url.set_password(Some("***"));
        url.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn resolve_proxy_url(existing: &str, submitted: &str) -> Result<String, String> {
    let trimmed = submitted.trim().to_string();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if !validate_proxy_url(&trimmed) {
        return Err("invalid proxy url".to_string());
    }
    let Ok(mut url) = reqwest::Url::parse(&trimmed) else {
        return Err("invalid proxy url".to_string());
    };
    if url.password() == Some("***") {
        let existing_trimmed = existing.trim();
        let Ok(old) = reqwest::Url::parse(existing_trimmed) else {
            return Err("proxy password required".to_string());
        };
        let same_endpoint = old.scheme().eq_ignore_ascii_case(url.scheme())
            && old.host_str() == url.host_str()
            && old.port() == url.port()
            && old.username() == url.username();
        if !same_endpoint {
            return Err("proxy password required".to_string());
        }
        let Some(password) = old.password() else {
            return Err("proxy password required".to_string());
        };
        url.set_password(Some(password)).map_err(|_| "invalid proxy url".to_string())?;
        return Ok(url.to_string());
    }
    if let Some(password) = url.password() {
        if password.is_empty() {
            let _ = url.set_password(None);
        }
    }
    Ok(url.to_string())
}

async fn fetch_manifest(proxy: &ProxyConfig) -> Result<(Manifest, PlatformAsset), &'static str> {
    let client = build_http_client(proxy, Some(Duration::from_secs(25))).map_err(|_| "UPDATE_CHECK_FAILED")?;
    let base = manifest_url();
    let sep = if base.contains('?') { '&' } else { '?' };
    let url = format!("{}{}t={}", base, sep, Utc::now().timestamp_millis());
    let response = client
        .get(&url)
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache")
        .send()
        .await
        .map_err(|_| "UPDATE_CHECK_FAILED")?;
    if !response.status().is_success() {
        return Err("UPDATE_CHECK_FAILED");
    }
    let manifest: Manifest = response.json().await.map_err(|_| "UPDATE_MANIFEST_INVALID")?;
    if manifest.schema != 0 && manifest.schema != 1 {
        return Err("UPDATE_MANIFEST_INVALID");
    }
    if manifest.version.trim().is_empty() {
        return Err("UPDATE_MANIFEST_INVALID");
    }
    let platform = platform_id();
    let asset = manifest
        .platforms
        .get(platform)
        .cloned()
        .ok_or("UPDATE_PLATFORM_UNSUPPORTED")?;
    if asset.url.trim().is_empty() || asset.binary.trim().is_empty() || asset.updater.trim().is_empty() {
        return Err("UPDATE_MANIFEST_INVALID");
    }
    fn safe_single_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains('\0')
}

    if !safe_single_name(&asset.binary) || !safe_single_name(&asset.updater) {
        return Err("UPDATE_MANIFEST_INVALID");
    }
    if !asset.url.starts_with("http://") && !asset.url.starts_with("https://") {
        return Err("UPDATE_MANIFEST_INVALID");
    }
    if !asset.sha256.trim().is_empty() && asset.sha256.len() != 64 {
        return Err("UPDATE_MANIFEST_INVALID");
    }
    Ok((manifest, asset))
}

pub async fn check_update(proxy: &ProxyConfig) -> Result<UpdateCheck, &'static str> {
    let (manifest, asset) = fetch_manifest(proxy).await?;
    let checked = CheckedUpdate {
        current_version: VERSION.to_string(),
        platform: platform_id().to_string(),
        latest_version: manifest.version.clone(),
        has_update: is_newer(&manifest.version, VERSION),
        published_at: manifest.published_at.clone(),
        release_url: manifest.release_url.clone(),
        changelog: changelog_between(&manifest, VERSION),
        asset_size: asset.size,
    };
    Ok(UpdateCheck { manifest, asset, checked })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateResult {
    #[serde(default)]
    pub version: Option<String>,
    pub status: String,
    #[serde(default)]
    pub fail_code: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub log_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateStatusSnapshot {
    pub current_version: String,
    pub platform: String,
    pub running: bool,
    pub stage: String,
    pub target_version: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub cancelling: bool,
    pub download_attempt: u32,
    pub fail_code: Option<String>,
    pub log_file: Option<String>,
    pub last_result: Option<UpdateResult>,
}

#[derive(Debug, Clone)]
struct UpdateState {
    running: bool,
    stage: String,
    target_version: Option<String>,
    downloaded_bytes: u64,
    total_bytes: u64,
    cancelling: bool,
    download_attempt: u32,
    fail_code: Option<String>,
    log_file: Option<String>,
}

impl Default for UpdateState {
    fn default() -> Self {
        UpdateState {
            running: false,
            stage: "idle".to_string(),
            target_version: None,
            downloaded_bytes: 0,
            total_bytes: 0,
            cancelling: false,
            download_attempt: 0,
            fail_code: None,
            log_file: None,
        }
    }
}

pub struct UpdateManager {
    state: Mutex<UpdateState>,
    cancel_tx: Mutex<Option<watch::Sender<bool>>>,
}

impl UpdateManager {
    pub fn new() -> Self {
        UpdateManager {
            state: Mutex::new(UpdateState::default()),
            cancel_tx: Mutex::new(None),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, UpdateState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_cancel_tx(&self) -> std::sync::MutexGuard<'_, Option<watch::Sender<bool>>> {
        self.cancel_tx.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn try_begin(&self) -> Option<watch::Receiver<bool>> {
        let mut guard = self.lock_state();
        if guard.running {
            return None;
        }
        guard.running = true;
        guard.stage = "checking".to_string();
        guard.target_version = None;
        guard.downloaded_bytes = 0;
        guard.total_bytes = 0;
        guard.cancelling = false;
        guard.download_attempt = 0;
        guard.fail_code = None;
        guard.log_file = None;
        let (tx, rx) = watch::channel(false);
        *self.lock_cancel_tx() = Some(tx);
        Some(rx)
    }

    pub fn cancel(&self) {
        let mut guard = self.lock_state();
        guard.running = false;
        guard.stage = "idle".to_string();
        guard.target_version = None;
        guard.downloaded_bytes = 0;
        guard.total_bytes = 0;
        guard.cancelling = false;
        guard.download_attempt = 0;
        guard.fail_code = None;
        drop(guard);
        *self.lock_cancel_tx() = None;
    }

    pub fn request_cancel(&self) -> Result<(), &'static str> {
        let mut guard = self.lock_state();
        if !guard.running {
            return Err("UPDATE_NOT_RUNNING");
        }
        if matches!(guard.stage.as_str(), "replacing" | "restarting") {
            return Err("UPDATE_CANCEL_TOO_LATE");
        }
        if guard.cancelling {
            return Ok(());
        }
        guard.cancelling = true;
        if let Some(tx) = self.lock_cancel_tx().as_ref() {
            let _ = tx.send(true);
        }
        Ok(())
    }

    pub fn try_enter_replacing(&self) -> bool {
        let mut guard = self.lock_state();
        if !guard.running || guard.cancelling {
            return false;
        }
        guard.stage = "replacing".to_string();
        true
    }

    pub fn set_target(&self, version: &str) {
        let mut guard = self.lock_state();
        guard.target_version = Some(version.to_string());
    }

    pub fn set_log_file(&self, path: &Path) {
        let mut guard = self.lock_state();
        guard.log_file = Some(path.to_string_lossy().to_string());
    }

    pub fn set_stage(&self, stage: &str) {
        let mut guard = self.lock_state();
        guard.stage = stage.to_string();
    }

    pub fn set_download_attempt(&self, attempt: u32) {
        let mut guard = self.lock_state();
        guard.download_attempt = attempt;
    }

    pub fn set_progress(&self, downloaded: u64, total: u64) {
        let mut guard = self.lock_state();
        guard.downloaded_bytes = downloaded;
        guard.total_bytes = total;
    }

    pub fn set_total(&self, total: u64) {
        let mut guard = self.lock_state();
        guard.total_bytes = total;
    }

    pub fn finish_failed(&self, fail_code: &str, log_file: &Path) {
        let mut guard = self.lock_state();
        guard.running = false;
        guard.stage = "failed".to_string();
        guard.cancelling = false;
        guard.fail_code = Some(fail_code.to_string());
        guard.log_file = Some(log_file.to_string_lossy().to_string());
    }

    pub fn finish_cancelled(&self, log_file: &Path) {
        let mut guard = self.lock_state();
        guard.running = false;
        guard.stage = "cancelled".to_string();
        guard.cancelling = false;
        guard.downloaded_bytes = 0;
        guard.total_bytes = 0;
        guard.download_attempt = 0;
        guard.fail_code = None;
        guard.log_file = Some(log_file.to_string_lossy().to_string());
    }

    fn target_version(&self) -> Option<String> {
        self.lock_state().target_version.clone()
    }

    pub fn snapshot(&self) -> UpdateStatusSnapshot {
        let guard = self.lock_state().clone();
        let last_result = read_update_result(&update_dir().join("result.json"));
        UpdateStatusSnapshot {
            current_version: VERSION.to_string(),
            platform: platform_id().to_string(),
            running: guard.running,
            stage: guard.stage,
            target_version: guard.target_version,
            downloaded_bytes: guard.downloaded_bytes,
            total_bytes: guard.total_bytes,
            cancelling: guard.cancelling,
            download_attempt: guard.download_attempt,
            fail_code: guard.fail_code,
            log_file: guard.log_file,
            last_result,
        }
    }
}

fn exe_info() -> Result<(PathBuf, PathBuf), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    let dir = exe.parent().ok_or_else(|| "exe parent missing".to_string())?.to_path_buf();
    Ok((exe, dir))
}

pub fn update_dir() -> PathBuf {
    exe_info()
        .map(|(_, dir)| dir.join(".update"))
        .unwrap_or_else(|_| PathBuf::from(".update"))
}

fn new_log_path() -> PathBuf {
    update_dir().join("logs").join(format!("update-{}.log", Local::now().format("%Y%m%d-%H%M%S")))
}

fn log_append(path: &Path, message: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {}", Local::now().format("%Y-%m-%d %H:%M:%S"), message);
    }
}

fn write_json_file<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let data = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, data).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(path);
    fs::rename(&temp, path).map_err(|e| e.to_string())
}

fn read_update_result(path: &Path) -> Option<UpdateResult> {
    let data = fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

fn write_update_result(result: &UpdateResult) -> Result<(), String> {
    write_json_file(&update_dir().join("result.json"), result)
}

fn now_string() -> String {
    Utc::now().to_rfc3339()
}

pub fn check_permissions() -> Result<(), String> {
    let (exe, dir) = exe_info()?;
    let metadata = fs::metadata(&exe).map_err(|e| e.to_string())?;
    if metadata.permissions().readonly() {
        return Err("main executable is read only".to_string());
    }
    let test_file = dir.join(format!(".update-write-test-{}", std::process::id()));
    fs::write(&test_file, b"test").map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&test_file);
    let update_root = dir.join(".update");
    fs::create_dir_all(&update_root).map_err(|e| e.to_string())?;
    let update_test = update_root.join(format!(".write-test-{}", std::process::id()));
    fs::write(&update_test, b"test").map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&update_test);
    let updater_name = if cfg!(windows) { "update.exe" } else { "update" };
    let updater_path = dir.join(updater_name);
    if updater_path.exists() {
        let meta = fs::metadata(&updater_path).map_err(|e| e.to_string())?;
        if meta.permissions().readonly() {
            return Err("updater is read only".to_string());
        }
    }
    Ok(())
}

fn sanitize_archive_path(raw: &str) -> Result<PathBuf, ()> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') || raw.starts_with('/') {
        return Err(());
    }
    let mut result = PathBuf::new();
    for part in raw.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return Err(());
        }
        result.push(part);
    }
    if result.as_os_str().is_empty() {
        return Err(());
    }
    Ok(result)
}

fn sanitize_archive_path_required(raw: &str) -> Result<PathBuf, ()> {
    sanitize_archive_path(raw)
}

fn path_remove(path: &Path) -> io::Result<()> {
    if !path.exists() && fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    let ca = fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    let sa = ca.to_string_lossy();
    let sb = cb.to_string_lossy();
    if cfg!(windows) {
        sa.eq_ignore_ascii_case(&sb)
    } else {
        sa == sb
    }
}

#[cfg(windows)]
fn kill_process_if_path(pid: u32, expected: &Path) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, pid);
        if handle as usize == 0 {
            return false;
        }
        let mut buffer = vec![0u16; 32768];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) != 0;
        let matches = if ok {
            let actual = PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize]));
            paths_equal(&actual, expected)
        } else {
            false
        };
        if matches {
            TerminateProcess(handle, 1);
            WaitForSingleObject(handle, 2000);
            CloseHandle(handle);
            true
        } else {
            CloseHandle(handle);
            false
        }
    }
}

#[cfg(unix)]
fn process_exe_path(pid: u32) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        return fs::read_link(format!("/proc/{}/exe", pid)).ok();
    }
    #[cfg(target_os = "macos")]
    {
        let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let len = unsafe {
            libc::proc_pidpath(
                pid as libc::c_int,
                buffer.as_mut_ptr() as *mut libc::c_void,
                buffer.len() as u32,
            )
        };
        if len <= 0 {
            return None;
        }
        buffer.truncate(len as usize);
        return Some(PathBuf::from(String::from_utf8_lossy(&buffer).into_owned()));
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        None
    }
}

#[cfg(unix)]
fn kill_process_if_path(pid: u32, expected: &Path) -> bool {
    let Some(actual) = process_exe_path(pid) else {
        return false;
    };
    if !paths_equal(&actual, expected) {
        return false;
    }
    let result = unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    if result != 0 {
        return false;
    }
    for _ in 0..20 {
        let alive = unsafe { libc::kill(pid as i32, 0) } == 0;
        if !alive {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

#[cfg(not(any(windows, unix)))]
fn kill_process_if_path(_pid: u32, _expected: &Path) -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UpdateJob {
    target_version: String,
    old_pid: u32,
    main_exe: String,
    working_dir: String,
    health_port: u16,
    health_path: String,
    updater_path: String,
    #[serde(default)]
    updater_pid: Option<u32>,
    #[serde(default)]
    backup_paths: Vec<String>,
    log_file: String,
    started_at: String,
}

#[derive(Debug)]
struct Failure {
    code: &'static str,
    detail: String,
}

impl Failure {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Failure { code, detail: detail.into() }
    }
}

fn map_io_failure(context: &str, error: io::Error) -> Failure {
    let code = if error.kind() == io::ErrorKind::PermissionDenied {
        "UPDATE_PERMISSION_DENIED"
    } else {
        "UPDATE_INSTALL_FAILED"
    };
    Failure::new(code, format!("{}: {}", context, error))
}

fn extract_tar_gz(archive_path: &Path, dest: &Path) -> Result<(), Failure> {
    let file = File::open(archive_path).map_err(|e| map_io_failure("open archive", e))?;
    let decoder = GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive.entries().map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("read tar entries: {}", e)))?;
    let mut count = 0usize;
    let mut total = 0u64;
    for item in entries {
        let mut entry = item.map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("tar entry: {}", e)))?;
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(Failure::new("UPDATE_INSTALL_FAILED", "archive has too many entries"));
        }
        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() && !entry_type.is_dir() {
            return Err(Failure::new("UPDATE_INSTALL_FAILED", "archive contains unsupported entry type"));
        }
        let raw_bytes = entry.path_bytes();
        let raw = String::from_utf8_lossy(&raw_bytes);
        if raw.is_empty() {
            continue;
        }
        let rel = sanitize_archive_path_required(&raw)
            .map_err(|_| Failure::new("UPDATE_INSTALL_FAILED", "archive path invalid"))?;
        let size = entry.header().size().unwrap_or(0);
        total = total.checked_add(size).ok_or_else(|| Failure::new("UPDATE_INSTALL_FAILED", "archive size overflow"))?;
        if total > MAX_ARCHIVE_TOTAL_BYTES {
            return Err(Failure::new("UPDATE_INSTALL_FAILED", "archive too large"));
        }
        let target = dest.join(&rel);
        if entry_type.is_dir() {
            fs::create_dir_all(&target).map_err(|e| map_io_failure("create archive dir", e))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| map_io_failure("create archive parent", e))?;
        }
        let mut out = File::create(&target).map_err(|e| map_io_failure("create archive file", e))?;
        io::copy(&mut entry, &mut out).map_err(|e| map_io_failure("extract archive file", e))?;
    }
    Ok(())
}

fn extract_zip(archive_path: &Path, dest: &Path) -> Result<(), Failure> {
    let file = File::open(archive_path).map_err(|e| map_io_failure("open archive", e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("open zip: {}", e)))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(Failure::new("UPDATE_INSTALL_FAILED", "archive has too many entries"));
    }
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("zip entry: {}", e)))?;
        let name = entry.name().to_string();
        if let Some(mode) = entry.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                return Err(Failure::new("UPDATE_INSTALL_FAILED", "archive contains symlink"));
            }
        }
        let rel = sanitize_archive_path_required(&name)
            .map_err(|_| Failure::new("UPDATE_INSTALL_FAILED", "archive path invalid"))?;
        let size = entry.size();
        total = total.checked_add(size).ok_or_else(|| Failure::new("UPDATE_INSTALL_FAILED", "archive size overflow"))?;
        if total > MAX_ARCHIVE_TOTAL_BYTES {
            return Err(Failure::new("UPDATE_INSTALL_FAILED", "archive too large"));
        }
        let target = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| map_io_failure("create zip dir", e))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| map_io_failure("create zip parent", e))?;
        }
        let mut out = File::create(&target).map_err(|e| map_io_failure("create zip file", e))?;
        io::copy(&mut entry, &mut out).map_err(|e| map_io_failure("extract zip file", e))?;
    }
    Ok(())
}

fn set_executable(path: &Path) -> Result<(), Failure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(0o755);
        fs::set_permissions(path, permissions).map_err(|e| map_io_failure("set executable permission", e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct BuiltinManifest {
    #[serde(default)]
    apps: Vec<String>,
}

fn validate_extracted(root: &Path, asset: &PlatformAsset) -> Result<(), Failure> {
    let binary_name = sanitize_archive_path_required(&asset.binary)
        .map_err(|_| Failure::new("UPDATE_INSTALL_FAILED", "binary name invalid"))?;
    let updater_name = sanitize_archive_path_required(&asset.updater)
        .map_err(|_| Failure::new("UPDATE_INSTALL_FAILED", "updater name invalid"))?;
    if binary_name.components().count() != 1 || updater_name.components().count() != 1 {
        return Err(Failure::new("UPDATE_INSTALL_FAILED", "executable name invalid"));
    }
    let binary_path = root.join(&binary_name);
    let updater_path = root.join(&updater_name);
    if !binary_path.is_file() || fs::metadata(&binary_path).map(|m| m.len() == 0).unwrap_or(true) {
        return Err(Failure::new("UPDATE_INSTALL_FAILED", "new binary missing or empty"));
    }
    if !updater_path.is_file() || fs::metadata(&updater_path).map(|m| m.len() == 0).unwrap_or(true) {
        return Err(Failure::new("UPDATE_INSTALL_FAILED", "updater binary missing or empty"));
    }
    let builtin_dir = root.join("builtin-apps");
    let manifest_path = root.join("builtin-apps.json");
    if !builtin_dir.is_dir() || !manifest_path.is_file() {
        return Err(Failure::new("UPDATE_INSTALL_FAILED", "builtin apps missing in package"));
    }
    let manifest_text = fs::read_to_string(&manifest_path)
        .map_err(|e| map_io_failure("read builtin manifest", e))?;
    let manifest: BuiltinManifest = serde_json::from_str(&manifest_text)
        .map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("parse builtin manifest: {}", e)))?;
    for name in &manifest.apps {
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || name.contains(':')
        {
            return Err(Failure::new("UPDATE_INSTALL_FAILED", "builtin app name invalid"));
        }
        if !builtin_dir.join(name).is_file() {
            return Err(Failure::new("UPDATE_INSTALL_FAILED", format!("builtin app tar missing: {}", name)));
        }
    }
    set_executable(&binary_path)?;
    set_executable(&updater_path)?;
    Ok(())
}

fn extract_archive(archive_path: &Path, dest: &Path, asset_name: &str, asset: &PlatformAsset) -> Result<(), Failure> {
    if dest.exists() {
        fs::remove_dir_all(dest).map_err(|e| map_io_failure("clean extract dir", e))?;
    }
    fs::create_dir_all(dest).map_err(|e| map_io_failure("create extract dir", e))?;
    let lower = asset_name.to_ascii_lowercase();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        extract_tar_gz(archive_path, dest)?;
    } else if lower.ends_with(".zip") {
        extract_zip(archive_path, dest)?;
    } else {
        return Err(Failure::new("UPDATE_INSTALL_FAILED", "unsupported archive type"));
    }
    validate_extracted(dest, asset)
}

fn restore_swapped(installed: &[PathBuf], backups: &[(PathBuf, PathBuf)]) {
    for dest in installed.iter().rev() {
        let _ = path_remove(dest);
    }
    for (backup, original) in backups.iter().rev() {
        if backup.exists() {
            let _ = fs::rename(backup, original);
        }
    }
}

fn perform_swap(
    install_dir: &Path,
    main_exe: &Path,
    staging_dir: &Path,
    target_version: &str,
    asset: &PlatformAsset,
    log_path: &Path,
) -> Result<(), Failure> {
    let extract_dir = staging_dir.join("extract");
    let runner_dir = staging_dir.join("runner");
    fs::create_dir_all(&runner_dir).map_err(|e| map_io_failure("create runner dir", e))?;
    let runner_updater = runner_dir.join(&asset.updater);
    fs::copy(extract_dir.join(&asset.updater), &runner_updater)
        .map_err(|e| map_io_failure("copy updater runner", e))?;
    set_executable(&runner_updater)?;

    let main_name = main_exe
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Failure::new("UPDATE_INSTALL_FAILED", "main exe name missing"))?
        .to_string();
    let main_backup = install_dir.join(format!("{}.old", main_name));
    let updater_install = install_dir.join(&asset.updater);
    let updater_backup = install_dir.join(format!("{}.old", asset.updater));
    let builtin_install = install_dir.join("builtin-apps");
    let builtin_backup = install_dir.join("builtin-apps.old");
    let builtin_manifest_install = install_dir.join("builtin-apps.json");
    let builtin_manifest_backup = install_dir.join("builtin-apps.json.old");

    let operations: Vec<(PathBuf, PathBuf, PathBuf)> = vec![
        (extract_dir.join(&asset.binary), main_exe.to_path_buf(), main_backup.clone()),
        (extract_dir.join(&asset.updater), updater_install, updater_backup.clone()),
        (extract_dir.join("builtin-apps"), builtin_install, builtin_backup.clone()),
        (extract_dir.join("builtin-apps.json"), builtin_manifest_install, builtin_manifest_backup.clone()),
    ];

    let mut installed: Vec<PathBuf> = Vec::new();
    let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (src, dest, backup) in &operations {
        if let Err(e) = path_remove(backup) {
            restore_swapped(&installed, &backups);
            return Err(map_io_failure("remove old backup", e));
        }
        if dest.exists() {
            if let Err(e) = fs::rename(dest, backup) {
                restore_swapped(&installed, &backups);
                return Err(map_io_failure("backup existing file", e));
            }
            backups.push((backup.clone(), dest.clone()));
        }
        if let Err(e) = fs::rename(src, dest) {
            if backup.exists() {
                let _ = fs::rename(backup, dest);
                backups.pop();
            }
            restore_swapped(&installed, &backups);
            return Err(map_io_failure("install new file", e));
        }
        installed.push(dest.clone());
    }

    let job_path = update_dir().join("job.json");
    let working_dir = std::env::current_dir().unwrap_or_else(|_| install_dir.to_path_buf());
    let mut job = UpdateJob {
        target_version: target_version.to_string(),
        old_pid: std::process::id(),
        main_exe: main_exe.to_string_lossy().to_string(),
        working_dir: working_dir.to_string_lossy().to_string(),
        health_port: Config::global().port,
        health_path: "/api/system/health".to_string(),
        updater_path: runner_updater.to_string_lossy().to_string(),
        updater_pid: None,
        backup_paths: backups.iter().map(|(backup, _)| backup.to_string_lossy().to_string()).collect(),
        log_file: log_path.to_string_lossy().to_string(),
        started_at: now_string(),
    };
    if let Err(e) = write_json_file(&job_path, &job) {
        restore_swapped(&installed, &backups);
        return Err(Failure::new("UPDATE_INSTALL_FAILED", format!("write job file: {}", e)));
    }

    let log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|e| map_io_failure("open updater log", e))?;
    let log_clone = log_file.try_clone().map_err(|e| map_io_failure("clone updater log", e))?;
    let mut command = Command::new(&runner_updater);
    command
        .arg("--job")
        .arg(&job_path)
        .current_dir(install_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_clone));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x00000008 | 0x00000200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            let _ = fs::remove_file(&job_path);
            restore_swapped(&installed, &backups);
            return Err(map_io_failure("spawn updater", e));
        }
    };
    let pid = child.id();
    job.updater_pid = Some(pid);
    if let Err(e) = write_json_file(&job_path, &job) {
        log_append(log_path, &format!("warning: update job pid write failed: {}", e));
    }
    log_append(log_path, &format!("updater helper started pid={}", pid));
    drop(child);
    Ok(())
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    loop {
        if *cancel_rx.borrow_and_update() {
            return;
        }
        if cancel_rx.changed().await.is_err() {
            return;
        }
    }
}

fn cancel_requested(cancel_rx: &watch::Receiver<bool>) -> bool {
    *cancel_rx.borrow()
}

fn cancelled_failure() -> Failure {
    Failure::new("UPDATE_CANCELLED", "cancelled by user")
}

enum DownloadError {
    Cancelled,
    Retryable(String),
    Fatal(Failure),
}

fn content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (range, _) = rest.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.parse::<u64>().ok()?;
    let end = end.parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    Some(start)
}

fn sha256_file_sync(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

const DOWNLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

async fn download_attempt(
    client: &reqwest::Client,
    manager: &UpdateManager,
    asset: &PlatformAsset,
    archive_path: &Path,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(), DownloadError> {
    let existing = fs::metadata(archive_path).map(|m| m.len()).unwrap_or(0);
    let mut offset = if asset.size > 0 && existing > asset.size {
        let _ = fs::remove_file(archive_path);
        0
    } else {
        existing
    };
    if offset > 0 && asset.size > 0 && offset == asset.size {
        manager.set_total(asset.size);
        manager.set_progress(offset, asset.size);
        return Ok(());
    }
    if offset > 0 {
        manager.set_total(asset.size);
        manager.set_progress(offset, asset.size);
    }
    if cancel_requested(cancel_rx) {
        return Err(DownloadError::Cancelled);
    }
    let mut request = client
        .get(&asset.url)
        .header("User-Agent", format!("BrookFile/{}", VERSION));
    if offset > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={}-", offset));
    }
    let response = tokio::select! {
        _ = wait_for_cancel(cancel_rx) => return Err(DownloadError::Cancelled),
        res = tokio::time::timeout(Duration::from_secs(45), request.send()) => {
            match res {
                Err(_) => return Err(DownloadError::Retryable("request timed out".to_string())),
                Ok(Err(e)) => return Err(DownloadError::Retryable(format!("request failed: {}", e))),
                Ok(Ok(response)) => response,
            }
        }
    };
    let status = response.status();
    if status.as_u16() == 416 {
        if offset > 0 {
            let _ = fs::remove_file(archive_path);
            return Err(DownloadError::Retryable("server rejected resume range".to_string()));
        }
        return Err(DownloadError::Fatal(Failure::new(
            "UPDATE_DOWNLOAD_FAILED",
            format!("http status {}", status),
        )));
    }
    if !status.is_success() {
        let message = format!("http status {}", status);
        if status.is_server_error() || status.as_u16() == 408 || status.as_u16() == 429 {
            return Err(DownloadError::Retryable(message));
        }
        return Err(DownloadError::Fatal(Failure::new("UPDATE_DOWNLOAD_FAILED", message)));
    }
    let resuming = offset > 0;
    if resuming && status.as_u16() == 206 {
        let valid = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(content_range_start)
            .map(|start| start == offset)
            .unwrap_or(false);
        if !valid {
            let _ = fs::remove_file(archive_path);
            return Err(DownloadError::Retryable("invalid content-range header".to_string()));
        }
    } else if resuming && status.as_u16() == 200 {
        offset = 0;
        let fallback_total = response.content_length().unwrap_or(0);
        manager.set_total(if asset.size > 0 { asset.size } else { fallback_total });
        manager.set_progress(0, if asset.size > 0 { asset.size } else { fallback_total });
    } else if status.as_u16() == 206 {
        let valid = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(content_range_start)
            .map(|start| start == 0)
            .unwrap_or(false);
        if !valid {
            return Err(DownloadError::Retryable("invalid content-range header".to_string()));
        }
    }
    let total = if asset.size > 0 {
        asset.size
    } else {
        offset.saturating_add(response.content_length().unwrap_or(0))
    };
    manager.set_total(total);
    manager.set_progress(offset, total);
    let mut file = if offset > 0 {
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(archive_path)
            .await
            .map_err(|e| DownloadError::Fatal(map_io_failure("open partial download", e)))?
    } else {
        tokio::fs::File::create(archive_path)
            .await
            .map_err(|e| DownloadError::Fatal(map_io_failure("create download file", e)))?
    };
    let mut downloaded = offset;
    let mut stream = response.bytes_stream();
    loop {
        let next = tokio::select! {
            _ = wait_for_cancel(cancel_rx) => {
                let _ = file.flush().await;
                return Err(DownloadError::Cancelled);
            }
            res = tokio::time::timeout(DOWNLOAD_IDLE_TIMEOUT, stream.next()) => res,
        };
        let chunk = match next {
            Err(_) => {
                let _ = file.flush().await;
                return Err(DownloadError::Retryable("download stalled".to_string()));
            }
            Ok(None) => break,
            Ok(Some(Ok(bytes))) => bytes,
            Ok(Some(Err(e))) => {
                let _ = file.flush().await;
                return Err(DownloadError::Retryable(format!("stream failed: {}", e)));
            }
        };
        if chunk.is_empty() {
            continue;
        }
        let next_downloaded = downloaded.saturating_add(chunk.len() as u64);
        if asset.size > 0 && next_downloaded > asset.size {
            let _ = file.flush().await;
            let _ = fs::remove_file(archive_path);
            return Err(DownloadError::Retryable("download size exceeds manifest size".to_string()));
        }
        if let Err(e) = file.write_all(&chunk).await {
            let _ = file.flush().await;
            return Err(DownloadError::Fatal(map_io_failure("write download file", e)));
        }
        downloaded = next_downloaded;
        manager.set_progress(downloaded, total);
    }
    if let Err(e) = file.flush().await {
        return Err(DownloadError::Fatal(map_io_failure("flush download file", e)));
    }
    drop(file);
    if asset.size > 0 && downloaded < asset.size {
        return Err(DownloadError::Retryable(format!(
            "size mismatch: {} != {}",
            downloaded, asset.size
        )));
    }
    if cancel_requested(cancel_rx) {
        return Err(DownloadError::Cancelled);
    }
    Ok(())
}

async fn download_archive(
    manager: &UpdateManager,
    asset: &PlatformAsset,
    proxy: &ProxyConfig,
    archive_path: &Path,
    log_path: &Path,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(), Failure> {
    let client = build_http_client(proxy, None)
        .map_err(|e| Failure::new("UPDATE_DOWNLOAD_FAILED", e))?;
    let mut attempt: u32 = 0;
    loop {
        if cancel_requested(cancel_rx) {
            return Err(cancelled_failure());
        }
        attempt = attempt.saturating_add(1);
        manager.set_download_attempt(attempt);
        manager.set_stage("downloading");
        let resume_from = fs::metadata(archive_path).map(|m| m.len()).unwrap_or(0);
        if attempt == 1 {
            log_append(
                log_path,
                &format!(
                    "downloading {} from {} (resume_offset={})",
                    asset.asset, asset.url, resume_from
                ),
            );
        } else {
            log_append(
                log_path,
                &format!(
                    "download retry attempt {} (resume_offset={})",
                    attempt, resume_from
                ),
            );
        }
        match download_attempt(&client, manager, asset, archive_path, cancel_rx).await {
            Ok(()) => return Ok(()),
            Err(DownloadError::Cancelled) => return Err(cancelled_failure()),
            Err(DownloadError::Fatal(failure)) => return Err(failure),
            Err(DownloadError::Retryable(detail)) => {
                let partial = fs::metadata(archive_path).map(|m| m.len()).unwrap_or(0);
                log_append(
                    log_path,
                    &format!(
                        "download attempt {} failed: {} (partial={} bytes)",
                        attempt, detail, partial
                    ),
                );
                let delay = Duration::from_secs(attempt.min(3) as u64);
                log_append(log_path, &format!("retrying download in {}s", delay.as_secs()));
                tokio::select! {
                    _ = wait_for_cancel(cancel_rx) => return Err(cancelled_failure()),
                    _ = tokio::time::sleep(delay) => {}
                }
            }
        }
    }
}

async fn do_update(
    manager: &UpdateManager,
    check: &UpdateCheck,
    proxy: &ProxyConfig,
    log_path: &Path,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<(), Failure> {
    let target_version = check.manifest.version.clone();
    let asset = &check.asset;
    let (main_exe, install_dir) = exe_info().map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", e))?;
    let version_dir = target_version
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
        .then(|| target_version.clone())
        .ok_or_else(|| Failure::new("UPDATE_INSTALL_FAILED", "invalid target version"))?;
    let staging_dir = update_dir().join("staging").join(version_dir);
    fs::create_dir_all(&staging_dir).map_err(|e| map_io_failure("create staging", e))?;
    let _ = path_remove(&staging_dir.join("extract"));
    let _ = path_remove(&staging_dir.join("runner"));
    let archive_path = staging_dir.join("archive.bin");

    download_archive(manager, asset, proxy, &archive_path, log_path, cancel_rx).await?;
    if cancel_requested(cancel_rx) {
        return Err(cancelled_failure());
    }
    manager.set_stage("verifying");
    let downloaded_size = fs::metadata(&archive_path).map(|m| m.len()).unwrap_or(0);
    let hash_path = archive_path.clone();
    let hash_hex = tokio::task::spawn_blocking(move || sha256_file_sync(&hash_path))
        .await
        .map_err(|e| Failure::new("UPDATE_DOWNLOAD_FAILED", format!("hash task failed: {}", e)))?
        .map_err(|e| Failure::new("UPDATE_DOWNLOAD_FAILED", e))?;
    log_append(
        log_path,
        &format!("downloaded {} bytes, sha256={}", downloaded_size, hash_hex),
    );
    if !asset.sha256.trim().is_empty() && !hash_hex.eq_ignore_ascii_case(asset.sha256.trim()) {
        let _ = fs::remove_file(&archive_path);
        return Err(Failure::new(
            "UPDATE_HASH_MISMATCH",
            format!("sha256 mismatch: {} != {}", hash_hex, asset.sha256),
        ));
    }
    if cancel_requested(cancel_rx) {
        return Err(cancelled_failure());
    }

    manager.set_stage("extracting");
    log_append(log_path, "extracting update package");
    let extract_dir = staging_dir.join("extract");
    let asset_for_extract = asset.clone();
    let asset_name = asset.asset.clone();
    let archive_for_extract = archive_path.clone();
    let extract_target = extract_dir.clone();
    tokio::task::spawn_blocking(move || {
        extract_archive(&archive_for_extract, &extract_target, &asset_name, &asset_for_extract)
    })
    .await
    .map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("extract task failed: {}", e)))??;
    if cancel_requested(cancel_rx) || !manager.try_enter_replacing() {
        return Err(cancelled_failure());
    }
    let _ = fs::remove_file(&archive_path);
    log_append(log_path, &format!("replacing files for version {}", target_version));
    let asset_for_swap = asset.clone();
    let main_for_swap = main_exe.clone();
    let install_for_swap = install_dir.clone();
    let staging_for_swap = staging_dir.clone();
    let log_for_swap = log_path.to_path_buf();
    let target_for_swap = target_version.clone();
    tokio::task::spawn_blocking(move || {
        perform_swap(
            &install_for_swap,
            &main_for_swap,
            &staging_for_swap,
            &target_for_swap,
            &asset_for_swap,
            &log_for_swap,
        )
    })
    .await
    .map_err(|e| Failure::new("UPDATE_INSTALL_FAILED", format!("swap task failed: {}", e)))??;
    let _ = manager;
    Ok(())
}

pub async fn run_update(
    manager: Arc<UpdateManager>,
    check: UpdateCheck,
    proxy: ProxyConfig,
    log_path: PathBuf,
    mut cancel_rx: watch::Receiver<bool>,
) {
    manager.set_target(&check.manifest.version);
    manager.set_log_file(&log_path);
    log_append(
        &log_path,
        &format!(
            "update started: current={} target={} platform={} url={}",
            VERSION,
            check.manifest.version,
            platform_id(),
            manifest_url()
        ),
    );
    if proxy.enabled {
        log_append(&log_path, "update proxy enabled");
    }
    match do_update(&manager, &check, &proxy, &log_path, &mut cancel_rx).await {
        Ok(()) => {
            manager.set_stage("restarting");
            log_append(&log_path, "files replaced, exiting for restart");
            tokio::time::sleep(Duration::from_millis(900)).await;
            std::process::exit(75);
        }
        Err(failure) if failure.code == "UPDATE_CANCELLED" => {
            log_append(&log_path, "update cancelled by user");
            match remove_staging_for_version(manager.target_version()) {
                Ok(()) => log_append(&log_path, "staging cleaned after cancel"),
                Err(e) => log_append(&log_path, &format!("staging cleanup after cancel failed: {}", e)),
            }
            manager.finish_cancelled(&log_path);
            let result = UpdateResult {
                version: manager.target_version(),
                status: "cancelled".to_string(),
                fail_code: None,
                message: None,
                time: now_string(),
                log_file: Some(log_path.to_string_lossy().to_string()),
            };
            let _ = write_update_result(&result);
        }
        Err(failure) => {
            log_append(&log_path, &format!("update failed [{}]: {}", failure.code, failure.detail));
            manager.finish_failed(failure.code, &log_path);
            let status = if failure.code == "UPDATE_PERMISSION_DENIED" {
                "permission_denied"
            } else {
                "failed"
            };
            let result = UpdateResult {
                version: manager.target_version(),
                status: status.to_string(),
                fail_code: Some(failure.code.to_string()),
                message: Some(failure.detail),
                time: now_string(),
                log_file: Some(log_path.to_string_lossy().to_string()),
            };
            let _ = write_update_result(&result);
            if failure.code != "UPDATE_DOWNLOAD_FAILED" {
                if let Ok(()) = remove_staging_for_version(manager.target_version()) {
                    log_append(&log_path, "staging cleaned after failure");
                }
            }
        }
    }
}

fn remove_staging_for_version(version: Option<String>) -> Result<(), String> {
    let Some(version) = version else {
        return Ok(());
    };
    if !version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return Ok(());
    }
    let dir = update_dir().join("staging").join(version);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn trim_logs(logs_dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|name| name.starts_with("update-") && name.ends_with(".log"))
        .collect();
    names.sort();
    names.reverse();
    for name in names.into_iter().skip(keep) {
        let _ = fs::remove_file(logs_dir.join(name));
    }
}

pub fn cleanup_on_startup() {
    let Ok((exe, install_dir)) = exe_info() else {
        return;
    };
    let update_root = install_dir.join(".update");
    let job_path = update_root.join("job.json");
    let job = fs::read_to_string(&job_path)
        .ok()
        .and_then(|text| serde_json::from_str::<UpdateJob>(&text).ok());
    if let Some(job) = job {
        if job.target_version.trim() == VERSION.trim() {
            let log_path = PathBuf::from(&job.log_file);
            log_append(&log_path, &format!("new version {} startup cleanup", VERSION));
            if let Some(pid) = job.updater_pid {
                if kill_process_if_path(pid, Path::new(&job.updater_path)) {
                    log_append(&log_path, &format!("updater helper {} terminated", pid));
                }
            }
            let mut cleanup_ok = true;
            let mut backup_paths: Vec<PathBuf> = job.backup_paths.iter().map(PathBuf::from).collect();
            if let Some(name) = exe.file_name().and_then(|n| n.to_str()) {
                backup_paths.push(install_dir.join(format!("{}.old", name)));
            }
            backup_paths.push(install_dir.join("builtin-apps.old"));
            backup_paths.push(install_dir.join("builtin-apps.json.old"));
            backup_paths.push(install_dir.join("update.old"));
            backup_paths.push(install_dir.join("update.exe.old"));
            for backup in backup_paths {
                if backup.exists() {
                    if let Err(e) = path_remove(&backup) {
                        cleanup_ok = false;
                        log_append(&log_path, &format!("remove old file {} failed: {}", backup.display(), e));
                    }
                }
            }
            let staging = update_root.join("staging");
            if staging.exists() {
                if let Err(e) = fs::remove_dir_all(&staging) {
                    cleanup_ok = false;
                    log_append(&log_path, &format!("remove staging failed: {}", e));
                }
            }
            trim_logs(&update_root.join("logs"), 5);
            let result = UpdateResult {
                version: Some(job.target_version.clone()),
                status: "success".to_string(),
                fail_code: None,
                message: None,
                time: now_string(),
                log_file: Some(job.log_file.clone()),
            };
            let _ = write_update_result(&result);
            if cleanup_ok {
                let _ = fs::remove_file(&job_path);
                log_append(&log_path, "update cleanup complete");
            }
        }
    } else {
        trim_logs(&update_root.join("logs"), 5);
    }
}

pub fn new_update_log_path() -> PathBuf {
    new_log_path()
}

pub fn append_log(path: &Path, message: &str) {
    log_append(path, message);
}

pub fn write_failure_result(version: Option<String>, fail_code: &str, detail: &str, log_path: Option<&Path>) {
    let status = if fail_code == "UPDATE_PERMISSION_DENIED" {
        "permission_denied"
    } else {
        "failed"
    };
    let result = UpdateResult {
        version,
        status: status.to_string(),
        fail_code: Some(fail_code.to_string()),
        message: Some(detail.to_string()),
        time: now_string(),
        log_file: log_path.map(|p| p.to_string_lossy().to_string()),
    };
    let _ = write_update_result(&result);
}

pub fn spawn_update_task(
    manager: Arc<UpdateManager>,
    check: UpdateCheck,
    proxy: ProxyConfig,
    log_path: PathBuf,
    cancel_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        run_update(manager, check, proxy, log_path, cancel_rx).await;
    });
}