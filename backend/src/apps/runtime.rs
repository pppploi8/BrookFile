use crate::ai::access::AccessScope;
use crate::apps::hub::AppHub;
use rquickjs::loader::Resolver;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Module, Object, Promise, Runtime, Value};
use serde_json::{json, Map, Value as Json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const BF_MODULE: &str = concat!(include_str!("expr_runtime.js"), r#"
const host = globalThis.__bfInvoke;
function call(op, payload) {
  const raw = host(op, JSON.stringify(payload === undefined ? {} : payload));
  let res;
  try { res = JSON.parse(raw); } catch (e) { throw new Error('主机返回无法解析'); }
  if (!res.ok) {
    const err = new Error(res.message || res.code || '执行失败');
    err.code = res.code || 'E_RUNTIME';
    throw err;
  }
  return res.data;
}
class Database {
  constructor(id) { this.id = id; }
  exec(sql, params) { return call('sqlite.exec', { id: this.id, sql, params: params || [] }); }
  query(sql, params) { return call('sqlite.query', { id: this.id, sql, params: params || [] }); }
  transaction(fn) {
    this.exec('BEGIN');
    try { const out = fn(this); this.exec('COMMIT'); return out; }
    catch (e) { try { this.exec('ROLLBACK'); } catch (_) {} throw e; }
  }
  close() { return call('sqlite.close', { id: this.id }); }
}
function makeReadStream(key, path, options) {
  const opts = options || {};
  const encoding = opts.encoding || 'utf8';
  let highWaterMark = Math.floor(Number(opts.highWaterMark) || 0);
  if (!Number.isFinite(highWaterMark) || highWaterMark <= 0) highWaterMark = 256 * 1024;
  if (highWaterMark < 1024) highWaterMark = 1024;
  if (highWaterMark > 1024 * 1024) highWaterMark = 1024 * 1024;
  let offset = Math.max(0, Math.floor(Number(opts.start) || 0));
  let end = opts.end === undefined ? -1 : Math.max(offset, Math.floor(Number(opts.end) || 0) + 1);
  let done = false;
  const stream = {
    path: path,
    encoding: encoding,
    bytesRead: 0,
    lastBytes: 0,
    read() {
      if (done) return null;
      let length = highWaterMark;
      if (end >= 0) {
        if (offset >= end) { done = true; return null; }
        length = Math.min(length, end - offset);
      }
      const res = call('fs.readRange', { key, path, offset, length, encoding });
      if (!res || !res.consumed) { done = true; return null; }
      offset += res.consumed;
      stream.bytesRead += res.consumed;
      stream.lastBytes = res.consumed;
      if (res.eof) done = true;
      return res.data;
    },
    close() { done = true; }
  };
  if (typeof Symbol !== 'undefined' && Symbol.asyncIterator) {
    stream[Symbol.asyncIterator] = function () {
      return { next: function () {
        const value = stream.read();
        return Promise.resolve(value === null ? { done: true } : { done: false, value });
      } };
    };
  }
  return stream;
}
function fsHandle(key) {
  return {
    list: (path) => call('fs.list', { key, path: path || '' }).items,
    stat: (path) => call('fs.stat', { key, path }),
    read: (path, encoding) => call('fs.read', { key, path, encoding: encoding || 'utf8' }).data,
    createReadStream: (path, options) => makeReadStream(key, path, options),
    write: (path, data, encoding) => call('fs.write', { key, path, data, encoding: encoding || 'utf8' }).ok,
    mkdir: (path) => call('fs.mkdir', { key, path }),
    remove: (path) => call('fs.remove', { key, path }),
    delete: (path) => call('fs.remove', { key, path }),
    purge: (path) => call('fs.purge', { key, path }),
    rename: (path, name) => call('fs.rename', { key, path, name })
  };
}
function fs(key) { return fsHandle(key); }
fs.list = (key, path) => fsHandle(key).list(path);
fs.stat = (key, path) => fsHandle(key).stat(path);
fs.read = (key, path, encoding) => fsHandle(key).read(path, encoding);
fs.createReadStream = (key, path, options) => makeReadStream(key, path, options);
fs.write = (key, path, data, encoding) => fsHandle(key).write(path, data, encoding);
fs.mkdir = (key, path) => fsHandle(key).mkdir(path);
fs.remove = (key, path) => fsHandle(key).remove(path);
fs.delete = (key, path) => fsHandle(key).delete(path);
fs.purge = (key, path) => fsHandle(key).purge(path);
fs.rename = (key, path, name) => fsHandle(key).rename(path, name);
export { fs };
export const sqlite = {
  open: (key, path) => new Database(call('sqlite.open', { key, path }).id)
};
export const text = {
  encode: (value) => call('text.encode', { value }),
  decode: (value, encoding) => call('text.decode', { value, encoding: encoding || 'utf8' }),
  detectEncoding: (value) => call('text.detectEncoding', { value }).encoding,
  byteLengths: (values, encoding) => call('text.byteLengths', { values: values || [], encoding: encoding || 'utf8' }).lengths,
  tokenize: (value) => call('text.tokenize', { value })
};
export const http = { request: (options) => call('http.request', options || {}) };
export const hash = { file: (key, path, algorithm) => call('hash.file', { key, path, algorithm: algorithm || 'sha256' }) };
export const notify = { send: (message) => call('notify.send', message || {}) };
export const push = { send: (data) => call('push.send', { data }) };
export const log = {
  debug: (message) => call('log.write', { level: 'debug', message: String(message) }),
  warn: (message) => call('log.write', { level: 'warn', message: String(message) }),
  error: (message) => call('log.write', { level: 'error', message: String(message) })
};
export const channel = {
  on: (name, handler) => {
    globalThis.__bfHandlers = globalThis.__bfHandlers || {};
    globalThis.__bfHandlers[name] = (data, from) => {
      globalThis.__bfChannel = name;
      return handler(data, from);
    };
  },
  send: (peer, data, name) => call('channel.send', { peer, name: name || globalThis.__bfChannel || '', data }),
  broadcast: (name, data, except) => call('channel.broadcast', { name, data, except }),
  peers: (name) => call('channel.peers', { name })
};
export const background = {
  call: (name, payload) => call('background.call', { name, payload }),
  submit: (name, payload) => call('background.submit', { name, payload }),
  status: (jobId) => call('background.status', { job_id: jobId }),
  cancel: (jobId) => call('background.cancel', { job_id: jobId })
};
export const config = { get: (key) => call('config.get', { key }) };
export const dirs = {
  path: (key, relative) => call('dirs.path', { key, path: relative || '' }).path
};
export const user = { id: () => call('user.id') };
export const process = {
  run: (key, args, options) => call('process.run', Object.assign({ key, args: args || [] }, options || {})),
  start: (key, args, options) => call('process.start', Object.assign({ key, args: args || [] }, options || {})),
  read: (options) => call('process.read', options || {}),
  write: (id, data) => call('process.write', { id, data: String(data) }),
  stop: (id) => call('process.stop', { id })
};
export const apps = {
  call: (appId, method, payload) => call('apps.call', {
    app_id: appId,
    method: method,
    payload: payload === undefined ? {} : payload
  })
};
export const ws = {
  open: (url, options) => call('ws.open', Object.assign({ url }, options || {})).id,
  on: (id, event, handler) => {
    globalThis.__bfHandlers = globalThis.__bfHandlers || {};
    globalThis.__bfHandlers['ws:' + id + ':' + event] = handler;
  },
  start: (id) => call('ws.start', { id }),
  send: (id, text) => call('ws.send', { id, text }),
  close: (id) => call('ws.close', { id })
};
export const udp = { send: (options) => call('udp.send', options || {}) };
export function fileRef(key, path, options) {
  return { __bfFile: Object.assign({ key, path }, options || {}) };
}
export function uploadRef(key, path, options) {
  return { __bfUpload: Object.assign({ key, path }, options || {}) };
}
export const expr = createExprEvaluator(jsep);
export default { fs, sqlite, text, http, hash, notify, push, log, channel, background, config, dirs, user, process, ws, udp, apps, fileRef, uploadRef, expr };
"#);

const JS_HELPERS: &str = r#"
globalThis.__bfJson = function (value) {
  try { return JSON.stringify(value === undefined ? null : value); }
  catch (e) { return 'null'; }
};
globalThis.__bfRun = async function (mod, name, payloadJson) {
  const fn = mod ? mod[name] : undefined;
  if (typeof fn !== 'function') {
    const err = new Error('方法不存在: ' + name);
    err.code = 'E_METHOD';
    throw err;
  }
  const payload = payloadJson ? JSON.parse(payloadJson) : {};
  return await fn(payload);
};
globalThis.__bfDispatch = function (event, from, dataJson) {
  const handlers = globalThis.__bfHandlers || {};
  const fn = handlers[event];
  if (typeof fn !== 'function') return false;
  const data = dataJson ? JSON.parse(dataJson) : null;
  fn(data, from);
  return true;
};
"#;

#[derive(Debug, Clone)]
pub struct RunError {
    pub code: String,
    pub message: String,
    pub stack: String,
}

impl RunError {
    pub fn new(code: &str, message: &str) -> Self {
        RunError {
            code: code.to_string(),
            message: message.to_string(),
            stack: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HostError {
    pub code: String,
    pub message: String,
}

impl HostError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        HostError {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

fn resolve_text_encoding(label: &str) -> Result<&'static encoding_rs::Encoding, HostError> {
    let trimmed = label.trim();
    let normalized = if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("utf8")
        || trimmed.eq_ignore_ascii_case("utf-8")
    {
        "utf-8"
    } else if trimmed.eq_ignore_ascii_case("gbk")
        || trimmed.eq_ignore_ascii_case("gb2312")
        || trimmed.eq_ignore_ascii_case("gb18030")
    {
        "gb18030"
    } else {
        trimmed
    };
    encoding_rs::Encoding::for_label(normalized.as_bytes())
        .ok_or_else(|| HostError::new("E_PARAM", format!("不支持的文本编码：{}", label)))
}

fn utf16_text_score(sample: &[u8], little_endian: bool) -> f32 {
    let units = sample.chunks_exact(2);
    let mut total = 0usize;
    let mut score = 0f32;
    for pair in units {
        total += 1;
        let unit = if little_endian {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        };
        let strong = matches!(
            unit,
            0x0009 | 0x000A | 0x000D
                | 0x2010..=0x2027
                | 0x3000..=0x30FF
                | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF
                | 0xAC00..=0xD7AF
                | 0xF900..=0xFAFF
                | 0xFF00..=0xFFEF
        );
        if strong {
            score += 1.0;
        } else if (0x20..=0x7E).contains(&unit) {
            score += 0.5;
        }
    }
    if total == 0 {
        0.0
    } else {
        score / total as f32
    }
}

fn detect_text_encoding(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return "utf-8".to_string();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return "utf-16le".to_string();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return "utf-16be".to_string();
    }
    if bytes.is_empty() {
        return "utf-8".to_string();
    }
    let valid_utf8 = match std::str::from_utf8(bytes) {
        Ok(_) => true,
        Err(err) => err.error_len().is_none(),
    };
    if valid_utf8 {
        return "utf-8".to_string();
    }
    let sample_len = bytes.len().min(4096);
    let sample = &bytes[..sample_len];
    let mut even_zero = 0usize;
    let mut odd_zero = 0usize;
    for (index, byte) in sample.iter().enumerate() {
        if *byte == 0 {
            if index % 2 == 0 {
                even_zero += 1;
            } else {
                odd_zero += 1;
            }
        }
    }
    let threshold = (sample_len / 10).max(2);
    if odd_zero >= threshold && odd_zero > even_zero.saturating_mul(4) {
        return "utf-16le".to_string();
    }
    if even_zero >= threshold && even_zero > odd_zero.saturating_mul(4) {
        return "utf-16be".to_string();
    }
    if sample.len() >= 8 {
        let le_score = utf16_text_score(sample, true);
        let be_score = utf16_text_score(sample, false);
        if le_score >= 0.8 && be_score <= 0.7 && le_score - be_score >= 0.15 {
            return "utf-16le".to_string();
        }
        if be_score >= 0.8 && le_score <= 0.7 && be_score - le_score >= 0.15 {
            return "utf-16be".to_string();
        }
    }
    let mut detector = chardetng::EncodingDetector::new();
    detector.feed(bytes, false);
    let encoding = detector.guess(None, true);
    if encoding == encoding_rs::GBK || encoding == encoding_rs::GB18030 {
        "gb18030".to_string()
    } else {
        encoding.name().to_ascii_lowercase()
    }
}

fn decode_text_lossy(encoding: &'static encoding_rs::Encoding, bytes: &[u8]) -> String {
    if encoding == encoding_rs::UTF_8 {
        return String::from_utf8_lossy(bytes).to_string();
    }
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

fn decode_text_with_consumed(encoding: &'static encoding_rs::Encoding, bytes: &[u8]) -> (String, usize) {
    if encoding == encoding_rs::UTF_8 {
        return match std::str::from_utf8(bytes) {
            Ok(value) => (value.to_string(), bytes.len()),
            Err(err) => {
                let valid = err.valid_up_to();
                if err.error_len().is_none() && valid > 0 {
                    let value = std::str::from_utf8(&bytes[..valid])
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    (value, valid)
                } else {
                    (String::from_utf8_lossy(bytes).to_string(), bytes.len())
                }
            }
        };
    }
    let max_trim = bytes.len().min(3);
    for trim in 0..=max_trim {
        let end = bytes.len() - trim;
        if end == 0 {
            break;
        }
        if let Some(decoded) = encoding.decode_without_bom_handling_and_without_replacement(&bytes[..end]) {
            return (decoded.into_owned(), end);
        }
    }
    (encoding.decode_without_bom_handling(bytes).0.into_owned(), bytes.len())
}

fn encoded_text_byte_length(value: &str, encoding: &'static encoding_rs::Encoding) -> usize {
    if encoding == encoding_rs::UTF_8 {
        value.len()
    } else if encoding == encoding_rs::UTF_16LE || encoding == encoding_rs::UTF_16BE {
        value.encode_utf16().count() * 2
    } else {
        encoding.encode(value).0.len()
    }
}

pub struct ExecCtx {
    pub app_id: String,
    pub user_id: String,
    pub hub: Arc<AppHub>,
    pub dirs: HashMap<String, PathBuf>,
    pub source: String,
    pub source_name: Option<String>,
    pub notify_allowed: bool,
    pub udp_allowed: bool,
    pub sqlite: Mutex<HashMap<String, rusqlite::Connection>>,
    pub dev: bool,
    pub imports: Vec<String>,
}

thread_local! {
    static APP_CALL_DEPTH: std::cell::Cell<u32> = std::cell::Cell::new(0);
}

struct AppCallGuard;

impl AppCallGuard {
    fn enter() -> Result<Self, HostError> {
        APP_CALL_DEPTH.with(|depth| {
            if depth.get() >= 6 {
                return Err(HostError::new("APP_CALL_DEPTH_EXCEEDED", "应用间调用层级过深"));
            }
            depth.set(depth.get() + 1);
            Ok(AppCallGuard)
        })
    }
}

impl Drop for AppCallGuard {
    fn drop(&mut self) {
        APP_CALL_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn normalize_relative(value: &str) -> Result<String, HostError> {
    AccessScope::normalize_rel(value).map_err(|e| HostError::new("E_PATH", e))
}

fn dir_size(path: &Path) -> i64 {
    let mut total = 0i64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&current) {
            for entry in entries.flatten() {
                let meta = match entry.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if meta.is_dir() {
                    stack.push(entry.path());
                } else {
                    total += meta.len() as i64;
                }
            }
        }
    }
    total
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.metadata()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn parse_process_args(value: Option<&Json>) -> Result<Vec<String>, HostError> {
    let items = match value {
        None | Some(Json::Null) => return Ok(Vec::new()),
        Some(Json::Array(items)) => items,
        Some(_) => return Err(HostError::new("E_PARAM", "args 必须是字符串数组")),
    };
    if items.len() > 64 {
        return Err(HostError::new("E_PARAM", "args 最多 64 项"));
    }
    let mut args = Vec::with_capacity(items.len());
    let mut total = 0usize;
    for item in items {
        let text = item
            .as_str()
            .ok_or_else(|| HostError::new("E_PARAM", "args 只能包含字符串"))?;
        if text.contains('\0') {
            return Err(HostError::new("E_PARAM", "args 含非法字符"));
        }
        total = total.saturating_add(text.len());
        if total > 8192 {
            return Err(HostError::new("E_PARAM", "args 总长度超过 8192"));
        }
        args.push(text.to_string());
    }
    Ok(args)
}

fn path_is_under(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let path = path.to_string_lossy().to_lowercase();
        let root = root.to_string_lossy().to_lowercase();
        let prefix = format!("{}\\", root.trim_end_matches('\\'));
        path == root || path.starts_with(&prefix)
    }
    #[cfg(not(windows))]
    {
        path == root || path.starts_with(root)
    }
}

fn read_capped(mut reader: impl Read, cap: usize) -> String {
    let mut output = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if output.len() < cap {
                    let take = read.min(cap - output.len());
                    output.extend_from_slice(&buffer[..take]);
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&output).to_string()
}

impl ExecCtx {
    fn record_activity(&self, action: &str, path: Option<&str>) {
        let _ = self.hub.models.activity_model.insert(
            &self.user_id,
            None,
            Some(&self.app_id),
            action,
            path,
            "success",
            None,
        );
    }

    fn dir_base(&self, key: &str) -> Result<PathBuf, HostError> {
        match self.dirs.get(key) {
            Some(path) => {
                if !path.is_dir() {
                    return Err(HostError::new("E_DIR", format!("目录不存在：{}", key)));
                }
                Ok(path.clone())
            }
            None => Err(HostError::new("E_DIR", format!("数据目录未绑定：{}", key))),
        }
    }

    fn resolve(&self, key: &str, relative: &str) -> Result<(PathBuf, PathBuf), HostError> {
        let base = self.dir_base(key)?;
        let norm = normalize_relative(relative)?;
        let abs = if norm.is_empty() { base.clone() } else { base.join(&norm) };
        let base_canon = std::fs::canonicalize(&base).map_err(|_| HostError::new("E_DIR", "目录不存在"))?;
        let target_canon = if abs.exists() {
            std::fs::canonicalize(&abs).map_err(|_| HostError::new("E_PATH", "路径不存在"))?
        } else {
            match abs.parent() {
                Some(parent) => match std::fs::canonicalize(parent) {
                    Ok(parent_canon) => parent_canon.join(abs.file_name().unwrap_or_default()),
                    Err(_) => base_canon.join(&norm),
                },
                None => base_canon.clone(),
            }
        };
        if !target_canon.starts_with(&base_canon) {
            return Err(HostError::new("E_PATH", "越界路径"));
        }
        Ok((base, abs))
    }

    fn invoke(&self, op: &str, payload: &Json) -> Result<Json, HostError> {
        match op {
            "fs.list" => self.op_fs_list(payload),
            "fs.stat" => self.op_fs_stat(payload),
            "fs.read" => self.op_fs_read(payload),
            "fs.readRange" => self.op_fs_read_range(payload),
            "fs.write" => self.op_fs_write(payload),
            "fs.mkdir" => self.op_fs_mkdir(payload),
            "fs.remove" => self.op_fs_remove(payload),
            "fs.purge" => self.op_fs_purge(payload),
            "fs.rename" => self.op_fs_rename(payload),
            "sqlite.open" => self.op_sqlite_open(payload),
            "sqlite.exec" => self.op_sqlite_exec(payload),
            "sqlite.query" => self.op_sqlite_query(payload),
            "sqlite.close" => self.op_sqlite_close(payload),
            "text.encode" => self.op_text_encode(payload),
            "text.decode" => self.op_text_decode(payload),
            "text.detectEncoding" => self.op_text_detect_encoding(payload),
            "text.byteLengths" => self.op_text_byte_lengths(payload),
            "text.tokenize" => self.op_text_tokenize(payload),
            "hash.file" => self.op_hash_file(payload),
            "http.request" => self.op_http(payload),
            "udp.send" => self.op_udp(payload),
            "notify.send" => self.op_notify(payload),
            "push.send" => self.op_push(payload),
            "log.write" => self.op_log(payload),
            "channel.send" => self.op_channel_send(payload),
            "channel.broadcast" => self.op_channel_broadcast(payload),
            "channel.peers" => self.op_channel_peers(payload),
            "background.call" => self.op_background_call(payload),
            "background.submit" => self.op_background_submit(payload),
            "background.status" => self.op_background_status(payload),
            "background.cancel" => self.op_background_cancel(payload),
            "ws.open" => self.op_ws_open(payload),
            "ws.start" => self.op_ws_start(payload),
            "ws.send" => self.op_ws_send(payload),
            "ws.close" => self.op_ws_close(payload),
            "config.get" => self.op_config_get(payload),
            "dirs.path" => self.op_dirs_path(payload),
            "user.id" => self.op_user_id(payload),
            "process.run" => self.op_process_run(payload),
            "process.start" => self.op_process_start(payload),
            "process.read" => self.op_process_read(payload),
            "process.write" => self.op_process_write(payload),
            "process.stop" => self.op_process_stop(payload),
            "apps.call" => self.op_apps_call(payload),
            _ => Err(HostError::new("E_OP", format!("未定义的操作：{}", op))),
        }
    }

    fn key_of(payload: &Json) -> Result<&str, HostError> {
        payload
            .get("key")
            .and_then(|v| v.as_str())
            .ok_or_else(|| HostError::new("E_DIR", "缺少目录 key"))
    }

    fn op_fs_list(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let (base, abs) = self.resolve(key, rel)?;
        if !abs.is_dir() {
            return Err(HostError::new("E_NOTDIR", "不是目录"));
        }
        let mut items = Vec::new();
        let entries = std::fs::read_dir(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let rel_path = path
                .strip_prefix(&base)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.clone());
            items.push(json!({
                "name": name,
                "path": rel_path,
                "type": if meta.is_dir() { "dir" } else { "file" },
                "size": meta.len(),
                "mtime": meta.modified().ok()
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M:%S").to_string())
                    .unwrap_or_default(),
            }));
        }
        items.sort_by(|a, b| {
            let a_dir = a.get("type").and_then(|v| v.as_str()) == Some("dir");
            let b_dir = b.get("type").and_then(|v| v.as_str()) == Some("dir");
            b_dir.cmp(&a_dir).then_with(|| {
                a.get("name").and_then(|v| v.as_str()).unwrap_or("")
                    .cmp(b.get("name").and_then(|v| v.as_str()).unwrap_or(""))
            })
        });
        Ok(json!({ "items": items }))
    }

    fn op_fs_stat(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let (base, abs) = self.resolve(key, rel)?;
        let meta = std::fs::metadata(&abs).map_err(|_| HostError::new("E_NOTFOUND", "路径不存在"))?;
        let name = abs.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let rel_path = abs
            .strip_prefix(&base)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        Ok(json!({
            "name": name,
            "path": rel_path,
            "type": if meta.is_dir() { "dir" } else { "file" },
            "size": meta.len(),
            "mtime": meta.modified().ok()
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default(),
        }))
    }

    fn op_fs_read(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let encoding = payload.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf8");
        let (_, abs) = self.resolve(key, rel)?;
        let bytes = std::fs::read(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        self.record_activity("download", Some(rel));
        if encoding == "base64" {
            use base64::Engine;
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            Ok(json!({ "data": encoded }))
        } else {
            let enc = resolve_text_encoding(encoding)?;
            Ok(json!({ "data": decode_text_lossy(enc, &bytes) }))
        }
    }

    fn op_fs_read_range(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let offset = payload.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        let requested = payload.get("length").and_then(|v| v.as_u64()).unwrap_or(256 * 1024);
        let length = requested.clamp(1, 1024 * 1024) as usize;
        let encoding = payload.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf8");
        let (_, abs) = self.resolve(key, rel)?;
        let mut file = std::fs::File::open(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        let total = file
            .metadata()
            .map_err(|e| HostError::new("E_IO", e.to_string()))?
            .len();
        if offset >= total {
            return Ok(json!({ "data": "", "consumed": 0, "eof": true, "total": total }));
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| HostError::new("E_IO", e.to_string()))?;
        let want = length.min((total - offset) as usize);
        let mut buf = vec![0u8; want];
        let mut read = 0usize;
        while read < want {
            let n = file
                .read(&mut buf[read..])
                .map_err(|e| HostError::new("E_IO", e.to_string()))?;
            if n == 0 {
                break;
            }
            read += n;
        }
        buf.truncate(read);
        use base64::Engine;
        if encoding == "base64" {
            let encoded = base64::engine::general_purpose::STANDARD.encode(&buf);
            let eof = offset + read as u64 >= total;
            return Ok(json!({ "data": encoded, "consumed": read, "eof": eof, "total": total }));
        }
        let enc = resolve_text_encoding(encoding)?;
        let (text, consumed) = decode_text_with_consumed(enc, &buf);
        let eof = offset + read as u64 >= total && consumed == read;
        Ok(json!({ "data": text, "consumed": consumed, "eof": eof, "total": total }))
    }

    fn op_fs_write(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let encoding = payload.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf8");
        let data = payload.get("data").and_then(|v| v.as_str()).unwrap_or("");
        let (_, abs) = self.resolve(key, rel)?;
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        }
        let bytes = if encoding == "base64" {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(data.as_bytes())
                .map_err(|_| HostError::new("E_DATA", "base64 解码失败"))?
        } else {
            data.as_bytes().to_vec()
        };
        std::fs::write(&abs, bytes).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        self.record_activity("upload", Some(rel));
        Ok(json!({ "ok": true }))
    }

    fn op_fs_mkdir(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let (_, abs) = self.resolve(key, rel)?;
        std::fs::create_dir_all(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        self.record_activity("upload", Some(rel));
        Ok(json!({ "ok": true }))
    }

    fn op_fs_remove(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let normalized = normalize_relative(rel)?;
        if normalized.is_empty() {
            return Err(HostError::new("E_PATH", "不能删除数据目录根"));
        }
        let (_, abs) = self.resolve(key, rel)?;
        let is_dir = abs.is_dir();
        let size = if is_dir { dir_size(&abs) } else { abs.metadata().map(|m| m.len() as i64).unwrap_or(0) };
        let recycle = match self
            .hub
            .models
            .user_model
            .get_recycle_bin_path(&self.user_id)
        {
            Ok(value) => value.filter(|path| !path.trim().is_empty()),
            Err(e) => return Err(HostError::new("E_DATA", e)),
        };
        if let Some(rb_path) = recycle {
            let record_id = uuid::Uuid::new_v4().to_string();
            let dest = Path::new(&rb_path).join(&record_id);
            std::fs::create_dir_all(&dest).map_err(|e| HostError::new("E_IO", e.to_string()))?;
            let name = abs.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
            let moved = std::fs::rename(&abs, dest.join(&name))
                .or_else(|_| {
                    if is_dir { copy_dir(&abs, &dest.join(&name)) } else { std::fs::copy(&abs, dest.join(&name)).map(|_| ()) }
                });
            if moved.is_err() {
                return Err(HostError::new("E_IO", "移入回收站失败"));
            }
            if is_dir {
                let _ = std::fs::remove_dir_all(&abs);
            } else {
                let _ = std::fs::remove_file(&abs);
            }
            let binding_rel = self
                .hub
                .binding_paths(&self.user_id, &self.app_id)
                .get(key)
                .map(|(path, _)| path.trim_matches('/').to_string())
                .unwrap_or_default();
            let original = if binding_rel.is_empty() {
                normalized
            } else {
                format!("{}/{}", binding_rel, normalized)
            };
            let model = crate::models::RecycleBinModel::new(&self.hub.models.pool);
            model
                .insert(&record_id, &self.user_id, &original, &name, is_dir, size)
                .map_err(|e| HostError::new("E_IO", e))?;
            self.hub.log_with_dev(&self.app_id, &self.user_id, self.source.as_str(), self.source_name.as_deref(), "debug", &format!("删除 {}（已移入回收站）", original), None, None, self.dev);
            self.record_activity("delete", Some(rel));
            return Ok(json!({ "ok": true, "recycled": true }));
        }
        if is_dir {
            std::fs::remove_dir_all(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        } else {
            std::fs::remove_file(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        }
        self.record_activity("delete", Some(rel));
        Ok(json!({ "ok": true }))
    }

    fn op_fs_purge(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        if key != "data" {
            return Err(HostError::new("E_DENY", "只允许永久删除应用数据目录内的文件"));
        }
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let normalized = normalize_relative(rel)?;
        if normalized.is_empty() {
            return Err(HostError::new("E_PATH", "不能删除数据目录根"));
        }
        let (_, abs) = self.resolve(key, rel)?;
        if abs.is_dir() {
            return Err(HostError::new("E_PATH", "只能删除文件"));
        }
        if !abs.exists() {
            return Ok(json!({ "ok": true, "missing": true }));
        }
        std::fs::remove_file(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        self.record_activity("delete", Some(rel));
        Ok(json!({ "ok": true }))
    }

    fn op_fs_rename(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err(HostError::new("E_NAME", "名称非法"));
        }
        let (_, abs) = self.resolve(key, rel)?;
        let target = abs.parent().ok_or_else(|| HostError::new("E_PATH", "路径非法"))?.join(name);
        std::fs::rename(&abs, &target).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        self.record_activity("rename", Some(rel));
        Ok(json!({ "ok": true }))
    }

    fn op_sqlite_open(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("app.db");
        let (_, abs) = self.resolve(key, rel)?;
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        }
        let conn = rusqlite::Connection::open(&abs).map_err(|e| HostError::new("E_SQLITE", e.to_string()))?;
        let _ = conn.busy_timeout(Duration::from_secs(5));
        let id = uuid::Uuid::new_v4().to_string();
        let mut guard = self.sqlite.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(id.clone(), conn);
        Ok(json!({ "id": id }))
    }

    fn with_conn<T>(&self, payload: &Json, f: impl FnOnce(&rusqlite::Connection) -> Result<T, HostError>) -> Result<T, HostError> {
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let guard = self.sqlite.lock().unwrap_or_else(|e| e.into_inner());
        let conn = guard.get(id).ok_or_else(|| HostError::new("E_SQLITE", "数据库连接不存在"))?;
        f(conn)
    }

    fn op_sqlite_exec(&self, payload: &Json) -> Result<Json, HostError> {
        let sql = payload.get("sql").and_then(|v| v.as_str()).unwrap_or("");
        let params = json_params(payload.get("params"));
        let changes = self.with_conn(payload, |conn| {
            conn.execute(sql, rusqlite::params_from_iter(params.iter()))
                .map(|n| n as i64)
                .map_err(|e| HostError::new("E_SQLITE", e.to_string()))
        })?;
        Ok(json!({ "changes": changes }))
    }

    fn op_sqlite_query(&self, payload: &Json) -> Result<Json, HostError> {
        let sql = payload.get("sql").and_then(|v| v.as_str()).unwrap_or("");
        let params = json_params(payload.get("params"));
        let rows = self.with_conn(payload, |conn| {
            let mut stmt = conn.prepare(sql).map_err(|e| HostError::new("E_SQLITE", e.to_string()))?;
            let columns: Vec<String> = stmt
                .column_names()
                .iter()
                .map(|c| c.to_string())
                .collect();
            let mut rows = stmt
                .query(rusqlite::params_from_iter(params.iter()))
                .map_err(|e| HostError::new("E_SQLITE", e.to_string()))?;
            let mut out: Vec<Json> = Vec::new();
            loop {
                match rows.next() {
                    Ok(Some(row)) => {
                        let mut obj = Map::new();
                        for (index, name) in columns.iter().enumerate() {
                            let value = row.get::<_, rusqlite::types::Value>(index)
                                .map_err(|e| HostError::new("E_SQLITE", e.to_string()))?;
                            obj.insert(name.clone(), sql_value_to_json(value));
                        }
                        out.push(Json::Object(obj));
                    }
                    Ok(None) => break,
                    Err(e) => return Err(HostError::new("E_SQLITE", e.to_string())),
                }
            }
            Ok(out)
        })?;
        Ok(json!({ "rows": rows }))
    }

    fn op_sqlite_close(&self, payload: &Json) -> Result<Json, HostError> {
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let mut guard = self.sqlite.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(id);
        Ok(json!({ "ok": true }))
    }

    fn op_text_encode(&self, payload: &Json) -> Result<Json, HostError> {
        use base64::Engine;
        let value = payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
        Ok(json!({ "data": base64::engine::general_purpose::STANDARD.encode(value.as_bytes()) }))
    }

    fn op_text_decode(&self, payload: &Json) -> Result<Json, HostError> {
        use base64::Engine;
        let value = payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
        let encoding = payload.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf8");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(value.as_bytes())
            .map_err(|_| HostError::new("E_DATA", "base64 解码失败"))?;
        let enc = resolve_text_encoding(encoding)?;
        Ok(json!({ "data": decode_text_lossy(enc, &bytes) }))
    }

    fn op_text_detect_encoding(&self, payload: &Json) -> Result<Json, HostError> {
        use base64::Engine;
        let value = payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(value.as_bytes())
            .map_err(|_| HostError::new("E_DATA", "base64 解码失败"))?;
        Ok(json!({ "encoding": detect_text_encoding(&bytes) }))
    }

    fn op_text_byte_lengths(&self, payload: &Json) -> Result<Json, HostError> {
        let encoding = payload.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf8");
        let enc = resolve_text_encoding(encoding)?;
        let values = payload.get("values").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let lengths: Vec<usize> = values
            .iter()
            .map(|value| encoded_text_byte_length(value.as_str().unwrap_or(""), enc))
            .collect();
        Ok(json!({ "lengths": lengths }))
    }

    fn op_text_tokenize(&self, payload: &Json) -> Result<Json, HostError> {
        let value = payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
        let jieba = jieba_rs::Jieba::new();
        let words: Vec<String> = jieba
            .cut(value, false)
            .into_iter()
            .filter(|w| !w.trim().is_empty())
            .map(|w| w.to_string())
            .collect();
        Ok(json!({ "words": words }))
    }

    fn op_hash_file(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let rel = payload.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let algorithm = payload.get("algorithm").and_then(|v| v.as_str()).unwrap_or("sha256");
        if algorithm != "sha256" {
            return Err(HostError::new("E_PARAM", "仅支持 sha256"));
        }
        let (_, abs) = self.resolve(key, rel)?;
        let meta = std::fs::metadata(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        if !meta.is_file() {
            return Err(HostError::new("E_NOTFILE", "不是文件"));
        }
        let mut file = std::fs::File::open(&abs).map_err(|e| HostError::new("E_IO", e.to_string()))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            let read = file.read(&mut buffer).map_err(|e| HostError::new("E_IO", e.to_string()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok(json!({
            "hash": hex::encode(hasher.finalize()),
            "size": meta.len(),
            "algorithm": algorithm
        }))
    }


    fn op_http(&self, payload: &Json) -> Result<Json, HostError> {
        let url = payload.get("url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(HostError::new("E_URL", "只支持 http/https"));
        }
        let method = payload.get("method").and_then(|v| v.as_str()).unwrap_or("GET").to_uppercase();
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| HostError::new("E_HTTP", e.to_string()))?;
        let body_text = payload.get("body").map(|body| match body {
            Json::String(s) => s.clone(),
            other => other.to_string(),
        });
        let retries = payload
            .get("retries")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(20);
        let retry_delay = payload
            .get("retryDelayMs")
            .and_then(|v| v.as_u64())
            .unwrap_or(150)
            .clamp(10, 5000);
        let mut attempt = 0u64;
        let response = loop {
            let mut request = match method.as_str() {
                "POST" => client.post(&url),
                "PUT" => client.put(&url),
                "DELETE" => client.delete(&url),
                "PATCH" => client.patch(&url),
                _ => client.get(&url),
            };
            if let Some(headers) = payload.get("headers").and_then(|v| v.as_object()) {
                for (name, value) in headers {
                    if let Some(text) = value.as_str() {
                        if let Ok(header_name) = name.parse::<reqwest::header::HeaderName>() {
                            if let Ok(header_value) = reqwest::header::HeaderValue::from_str(text) {
                                request = request.header(header_name, header_value);
                            }
                        }
                    }
                }
            }
            if let Some(body) = &body_text {
                request = request.body(body.clone());
            }
            match request.send() {
                Ok(response) => break response,
                Err(e) => {
                    if attempt < retries {
                        attempt += 1;
                        thread::sleep(Duration::from_millis(retry_delay));
                        continue;
                    }
                    return Err(HostError::new("E_HTTP", e.to_string()));
                }
            }
        };
        let status = response.status().as_u16();
        let headers: Map<String, Json> = response
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), Json::String(v.to_str().unwrap_or("").to_string())))
            .collect();
        let body = response.text().unwrap_or_default();
        Ok(json!({ "status": status, "headers": headers, "body": body }))
    }

    fn op_udp(&self, payload: &Json) -> Result<Json, HostError> {
        if !self.udp_allowed {
            return Err(HostError::new("E_PERM", "应用未声明 udp 权限"));
        }
        let host = payload.get("host").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if host.is_empty() {
            return Err(HostError::new("E_PARAM", "host 必填"));
        }
        let port = payload.get("port").and_then(|v| v.as_u64()).unwrap_or(0);
        if port == 0 || port > 65535 {
            return Err(HostError::new("E_PARAM", "port 必须在 1-65535"));
        }
        let data = payload.get("data").and_then(|v| v.as_str()).unwrap_or("");
        let encoding = payload.get("encoding").and_then(|v| v.as_str()).unwrap_or("utf8");
        let bytes: Vec<u8> = match encoding {
            "hex" => {
                let cleaned: String = data.chars().filter(|c| !c.is_whitespace()).collect();
                hex::decode(&cleaned).map_err(|e| HostError::new("E_PARAM", format!("hex 解析失败：{}", e)))?
            }
            "base64" => {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD
                    .decode(data.trim())
                    .map_err(|e| HostError::new("E_PARAM", format!("base64 解析失败：{}", e)))?
            }
            _ => data.as_bytes().to_vec(),
        };
        if bytes.len() > 4096 {
            return Err(HostError::new("E_PARAM", "单次最多发送 4096 字节"));
        }
        let broadcast = payload.get("broadcast").and_then(|v| v.as_bool()).unwrap_or(false);
        use std::net::ToSocketAddrs;
        let target = (host.as_str(), port as u16)
            .to_socket_addrs()
            .map_err(|e| HostError::new("E_UDP", e.to_string()))?
            .find(|addr| addr.is_ipv4())
            .ok_or_else(|| HostError::new("E_UDP", "未解析到 IPv4 地址"))?;
        let socket = std::net::UdpSocket::bind("0.0.0.0:0")
            .map_err(|e| HostError::new("E_UDP", e.to_string()))?;
        if broadcast {
            socket.set_broadcast(true).map_err(|e| HostError::new("E_UDP", e.to_string()))?;
        }
        let sent = socket.send_to(&bytes, target).map_err(|e| HostError::new("E_UDP", e.to_string()))?;
        Ok(json!({ "bytes": sent, "host": host, "port": port }))
    }

    fn op_notify(&self, payload: &Json) -> Result<Json, HostError> {
        if !self.notify_allowed {
            return Err(HostError::new("E_PERM", "应用未声明 notify 权限"));
        }
        let title = payload.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if title.is_empty() {
            return Err(HostError::new("E_PARAM", "title 必填"));
        }
        let title = if self.dev { format!("【预览】{}", title) } else { title };
        let body = payload.get("body").and_then(|v| v.as_str()).unwrap_or("");
        let level = match payload.get("level").and_then(|v| v.as_str()) {
            Some("warn") => "warn",
            Some("error") => "error",
            _ => "info",
        };
        let app_name = crate::apps::registry::load(&self.app_id)
            .map(|r| r.manifest.name)
            .unwrap_or_else(|| self.app_id.clone());
        let id = self
            .hub
            .notify_app(
                &self.app_id,
                &self.user_id,
                &app_name,
                level,
                &title,
                body,
                if self.dev { Some(format!("/ai/dev/{}", self.app_id)) } else { None },
            )
            .map_err(|e| HostError::new("E_NOTIFY", e))?;
        self.record_activity("notify", None);
        Ok(json!({ "id": id }))
    }

    fn op_push(&self, payload: &Json) -> Result<Json, HostError> {
        let data = payload.get("data").cloned().unwrap_or(Json::Null);
        self.hub.observe_background_push(&self.app_id, &self.user_id, &data);
        let room_app = if self.dev { format!("dev:{}", self.app_id) } else { self.app_id.clone() };
        self.hub.rooms.broadcast_app(&room_app, &self.user_id, &data);
        Ok(json!({ "ok": true }))
    }

    fn op_log(&self, payload: &Json) -> Result<Json, HostError> {
        let level = match payload.get("level").and_then(|v| v.as_str()) {
            Some("warn") => "warn",
            Some("error") => "error",
            _ => "debug",
        };
        let message = payload.get("message").and_then(|v| v.as_str()).unwrap_or("");
        self.hub.log_with_dev(
            &self.app_id,
            &self.user_id,
            &self.source,
            self.source_name.as_deref(),
            level,
            message,
            None,
            None,
            self.dev,
        );
        Ok(json!({ "ok": true }))
    }

    fn op_channel_send(&self, payload: &Json) -> Result<Json, HostError> {
        let peer = payload.get("peer").and_then(|v| v.as_str()).unwrap_or("");
        let channel = payload.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let data = payload.get("data").cloned().unwrap_or(Json::Null);
        let room_app = if self.dev { format!("dev:{}", self.app_id) } else { self.app_id.clone() };
        let sent = self
            .hub
            .rooms
            .send_peer(&room_app, &self.user_id, channel, peer, &data);
        Ok(json!({ "sent": sent }))
    }

    fn op_channel_broadcast(&self, payload: &Json) -> Result<Json, HostError> {
        let channel = payload.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let except = payload.get("except").and_then(|v| v.as_str());
        let data = payload.get("data").cloned().unwrap_or(Json::Null);
        let room_app = if self.dev { format!("dev:{}", self.app_id) } else { self.app_id.clone() };
        self.hub
            .rooms
            .broadcast_except(&room_app, &self.user_id, channel, &data, except);
        Ok(json!({ "ok": true }))
    }

    fn op_channel_peers(&self, payload: &Json) -> Result<Json, HostError> {
        let channel = payload.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let room_app = if self.dev { format!("dev:{}", self.app_id) } else { self.app_id.clone() };
        let peers = self.hub.rooms.peers_of(&room_app, channel);
        Ok(json!({ "peers": peers }))
    }

    fn op_background_call(&self, payload: &Json) -> Result<Json, HostError> {
        if self.source.starts_with("background") {
            return Err(HostError::new("E_BACKGROUND", "后台脚本不能调用自身"));
        }
        let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if name.is_empty() {
            return Err(HostError::new("E_PARAM", "name 必填"));
        }
        let argument = payload.get("payload").cloned().unwrap_or(Json::Null);
        let result = if self.dev {
            self.hub.dev_background_call(&self.app_id, &self.user_id, name, argument)
        } else {
            self.hub.background_call(&self.app_id, &self.user_id, name, argument)
        };
        result.map_err(|e| HostError::new(&e.code, e.message))
    }

    fn op_background_submit(&self, payload: &Json) -> Result<Json, HostError> {
        let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if name.is_empty() {
            return Err(HostError::new("E_PARAM", "name 必填"));
        }
        let argument = payload.get("payload").cloned().unwrap_or(Json::Null);
        let result = if self.dev {
            self.hub.dev_background_submit(&self.app_id, &self.user_id, name, argument)
        } else {
            self.hub.background_submit(&self.app_id, &self.user_id, name, argument)
        };
        result.map_err(|e| HostError::new(&e.code, e.message))
    }

    fn op_background_status(&self, payload: &Json) -> Result<Json, HostError> {
        let job_id = payload.get("job_id").and_then(|v| v.as_str()).unwrap_or("");
        if job_id.is_empty() {
            return Err(HostError::new("E_PARAM", "job_id 必填"));
        }
        self.hub
            .background_status(&self.app_id, &self.user_id, job_id)
            .map_err(|e| HostError::new(&e.code, e.message))
    }

    fn op_background_cancel(&self, payload: &Json) -> Result<Json, HostError> {
        let job_id = payload.get("job_id").and_then(|v| v.as_str()).unwrap_or("");
        if job_id.is_empty() {
            return Err(HostError::new("E_PARAM", "job_id 必填"));
        }
        self.hub
            .background_cancel(&self.app_id, &self.user_id, job_id)
            .map_err(|e| HostError::new(&e.code, e.message))
    }

    fn op_ws_open(&self, payload: &Json) -> Result<Json, HostError> {
        if !self.source.starts_with("background") {
            return Err(HostError::new("E_PERM", "只有后台脚本可以创建外部 WebSocket"));
        }
        let url = payload.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
        if url.is_empty() {
            return Err(HostError::new("E_PARAM", "url 必填"));
        }
        let headers = match payload.get("headers").and_then(|v| v.as_object()) {
            Some(items) => items
                .iter()
                .filter_map(|(name, value)| value.as_str().map(|text| (name.clone(), text.to_string())))
                .collect(),
            None => Vec::new(),
        };
        let reconnect = payload.get("reconnect").and_then(|v| v.as_bool()).unwrap_or(true);
        let reconnect_delay_ms = payload
            .get("reconnectDelayMs")
            .and_then(|v| v.as_u64())
            .unwrap_or(3000);
        let id = self
            .hub
            .ws_open(
                &self.app_id,
                &self.user_id,
                self.dev,
                url,
                headers,
                reconnect,
                reconnect_delay_ms,
            )
            .map_err(|e| HostError::new(&e.code, e.message))?;
        Ok(json!({ "id": id }))
    }

    fn op_ws_start(&self, payload: &Json) -> Result<Json, HostError> {
        if !self.source.starts_with("background") {
            return Err(HostError::new("E_PERM", "只有后台脚本可以启动外部 WebSocket"));
        }
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() {
            return Err(HostError::new("E_PARAM", "id 必填"));
        }
        self.hub
            .ws_start(&self.app_id, &self.user_id, id)
            .map_err(|e| HostError::new(&e.code, e.message))?;
        Ok(json!({ "ok": true }))
    }

    fn op_ws_send(&self, payload: &Json) -> Result<Json, HostError> {
        if !self.source.starts_with("background") {
            return Err(HostError::new("E_PERM", "只有后台脚本可以发送外部 WebSocket 消息"));
        }
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let text = payload.get("text").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() {
            return Err(HostError::new("E_PARAM", "id 必填"));
        }
        self.hub
            .ws_send(&self.app_id, &self.user_id, id, text)
            .map_err(|e| HostError::new(&e.code, e.message))?;
        Ok(json!({ "ok": true }))
    }

    fn op_ws_close(&self, payload: &Json) -> Result<Json, HostError> {
        if !self.source.starts_with("background") {
            return Err(HostError::new("E_PERM", "只有后台脚本可以关闭外部 WebSocket"));
        }
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() {
            return Err(HostError::new("E_PARAM", "id 必填"));
        }
        self.hub
            .ws_close(&self.app_id, &self.user_id, id)
            .map_err(|e| HostError::new(&e.code, e.message))?;
        Ok(json!({ "ok": true }))
    }

    fn op_config_get(&self, payload: &Json) -> Result<Json, HostError> {
        let key = payload.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if key != "fulltext_search_enabled" {
            return Err(HostError::new("E_PERM", "该配置不允许读取"));
        }
        let value = self
            .hub
            .models
            .sys_config
            .get_config(key)
            .map_err(|e| HostError::new("E_DATA", e))?
            .unwrap_or_else(|| "true".to_string());
        Ok(json!({ "key": key, "value": value == "true" }))
    }

    fn op_dirs_path(&self, payload: &Json) -> Result<Json, HostError> {
        let key = Self::key_of(payload)?;
        let relative = payload
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let path = self.secure_abs(&key, relative)?;
        Ok(json!({ "key": key, "path": path.to_string_lossy() }))
    }

    fn op_user_id(&self, _payload: &Json) -> Result<Json, HostError> {
        Ok(json!({ "id": self.user_id }))
    }

    fn require_process(&self) -> Result<(), HostError> {
        let record = crate::apps::registry::load(&self.app_id)
            .ok_or_else(|| HostError::new("E_APP", "应用不存在"))?;
        if !record.manifest.permissions.process {
            return Err(HostError::new("E_PERM", "应用未声明 process 权限"));
        }
        Ok(())
    }

    fn process_program(&self, payload: &Json) -> Result<PathBuf, HostError> {
        self.require_process()?;
        let key = payload
            .get("key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if key.is_empty() {
            return Err(HostError::new("E_PARAM", "key 必填"));
        }
        self.hub
            .resolve_app_program(&self.user_id, &self.app_id, key)
            .map_err(|code| HostError::new("E_PROGRAM", format!("程序不可用（{}）：{}", code, key)))
    }

    fn secure_abs(&self, key: &str, relative: &str) -> Result<PathBuf, HostError> {
        let (_, abs) = self.resolve(key, relative)?;
        if abs.exists() {
            std::fs::canonicalize(&abs).map_err(|_| HostError::new("E_PATH", "路径不存在"))
        } else {
            Ok(abs)
        }
    }

    fn bound_roots(&self) -> Vec<PathBuf> {
        self.dirs
            .values()
            .filter_map(|path| std::fs::canonicalize(path).ok())
            .collect()
    }

    fn process_cwd(&self, payload: &Json) -> Result<PathBuf, HostError> {
        if let Some(value) = payload.get("cwd") {
            if let Some(text) = value.as_str() {
                let text = text.trim();
                if text.is_empty() {
                    return Err(HostError::new("E_CWD", "cwd 不能为空"));
                }
                let path = PathBuf::from(text);
                if !path.is_absolute() {
                    return Err(HostError::new("E_CWD", "cwd 必须是绝对路径"));
                }
                let path = std::fs::canonicalize(path)
                    .map_err(|_| HostError::new("E_CWD", "工作目录不存在"))?;
                if !path.is_dir() {
                    return Err(HostError::new("E_CWD", "工作目录不是目录"));
                }
                if !self.bound_roots().iter().any(|root| path_is_under(&path, root)) {
                    return Err(HostError::new("E_CWD", "工作目录超出应用授权目录"));
                }
                return Ok(path);
            }
            if let Some(obj) = value.as_object() {
                let key = obj
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if key.is_empty() {
                    return Err(HostError::new("E_CWD", "cwd.key 必填"));
                }
                let relative = obj.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let path = self.secure_abs(key, relative)?;
                if !path.is_dir() {
                    return Err(HostError::new("E_CWD", "工作目录不是目录"));
                }
                return Ok(path);
            }
            return Err(HostError::new("E_CWD", "cwd 必须是字符串或 {key,path}"));
        }

        let record = crate::apps::registry::load(&self.app_id)
            .ok_or_else(|| HostError::new("E_APP", "应用不存在"))?;
        for dir in &record.manifest.dirs {
            if let Some(path) = self.dirs.get(&dir.key) {
                if let Ok(path) = std::fs::canonicalize(path) {
                    if path.is_dir() {
                        return Ok(path);
                    }
                }
            }
        }
        Err(HostError::new("E_CWD", "未指定工作目录且应用没有可用目录"))
    }

    fn op_process_run(&self, payload: &Json) -> Result<Json, HostError> {
        let path = self.process_program(payload)?;
        let args = parse_process_args(payload.get("args"))?;
        let cwd = self.process_cwd(payload)?;
        let timeout_ms = payload
            .get("timeoutMs")
            .and_then(|v| v.as_u64())
            .unwrap_or(10_000)
            .clamp(100, 60_000);
        let max_output = payload
            .get("maxOutputBytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(256 * 1024)
            .clamp(1024, 1024 * 1024) as usize;
        let mut command = ProcessCommand::new(&path);
        command.args(&args);
        command.current_dir(cwd);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let started = Instant::now();
        let mut child = command
            .spawn()
            .map_err(|e| HostError::new("E_PROCESS", format!("启动失败：{}", e)))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| HostError::new("E_PROCESS", "无法读取标准输出"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| HostError::new("E_PROCESS", "无法读取错误输出"))?;
        let out_thread = thread::spawn(move || read_capped(stdout, max_output));
        let err_thread = thread::spawn(move || read_capped(stderr, max_output));
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    if started.elapsed() >= Duration::from_millis(timeout_ms) {
                        let _ = child.kill();
                        let _ = child.wait();
                        timed_out = true;
                        break None;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(HostError::new("E_PROCESS", e.to_string()));
                }
            }
        };
        let stdout = out_thread.join().unwrap_or_default();
        let stderr = err_thread.join().unwrap_or_default();
        Ok(json!({
            "exitCode": status.and_then(|s| s.code()),
            "stdout": stdout,
            "stderr": stderr,
            "timedOut": timed_out,
            "durationMs": started.elapsed().as_millis() as u64
        }))
    }

    fn op_process_start(&self, payload: &Json) -> Result<Json, HostError> {
        let path = self.process_program(payload)?;
        let args = parse_process_args(payload.get("args"))?;
        let cwd = self.process_cwd(payload)?;
        let capture = payload.get("capture").and_then(|v| v.as_bool()).unwrap_or(false);
        let stdin = payload.get("stdin").and_then(|v| v.as_bool()).unwrap_or(false);
        let buffer_bytes = payload
            .get("maxBufferBytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(256 * 1024)
            .clamp(1024, 4 * 1024 * 1024) as usize;
        let mut command = ProcessCommand::new(&path);
        command.args(&args);
        command.current_dir(cwd);
        command
            .stdin(if stdin { Stdio::piped() } else { Stdio::null() })
            .stdout(if capture { Stdio::piped() } else { Stdio::null() })
            .stderr(if capture { Stdio::piped() } else { Stdio::null() });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .spawn()
            .map_err(|e| HostError::new("E_PROCESS", format!("启动失败：{}", e)))?;
        let stdin_handle = child.stdin.take();
        let id = uuid::Uuid::new_v4().to_string();
        let managed = crate::apps::processes::ManagedProcess::new(
            id.clone(),
            self.app_id.clone(),
            self.user_id.clone(),
            child,
            stdin_handle,
            capture,
            buffer_bytes,
        );
        let pid = managed.pid;
        self.hub.processes.insert(managed);
        Ok(json!({ "id": id, "pid": pid }))
    }

    fn op_process_read(&self, payload: &Json) -> Result<Json, HostError> {
        self.require_process()?;
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let process = self
            .hub
            .processes
            .get(id, &self.app_id, &self.user_id)
            .ok_or_else(|| HostError::new("E_PROCESS", "进程不存在"))?;
        let stream = payload.get("stream").and_then(|v| v.as_str()).unwrap_or("stdout");
        if stream != "stdout" && stream != "stderr" {
            return Err(HostError::new("E_PARAM", "stream 只能是 stdout/stderr"));
        }
        let offset = payload.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        let max_bytes = payload
            .get("maxBytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(64 * 1024)
            .clamp(1, 1024 * 1024) as usize;
        let (data, next_offset, eof, truncated) = process.read(stream, offset, max_bytes);
        Ok(json!({
            "data": data,
            "nextOffset": next_offset,
            "eof": eof,
            "truncated": truncated,
            "exitCode": process.exit_code()
        }))
    }

    fn op_process_write(&self, payload: &Json) -> Result<Json, HostError> {
        self.require_process()?;
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let process = self
            .hub
            .processes
            .get(id, &self.app_id, &self.user_id)
            .ok_or_else(|| HostError::new("E_PROCESS", "进程不存在"))?;
        let data = payload.get("data").and_then(|v| v.as_str()).unwrap_or("");
        if data.len() > 64 * 1024 {
            return Err(HostError::new("E_PARAM", "单次写入最多 64KB"));
        }
        let written = process
            .write(data)
            .map_err(|code| HostError::new("E_PROCESS", format!("写入失败：{}", code)))?;
        Ok(json!({ "written": written }))
    }

    fn op_process_stop(&self, payload: &Json) -> Result<Json, HostError> {
        self.require_process()?;
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let process = self
            .hub
            .processes
            .get(id, &self.app_id, &self.user_id)
            .ok_or_else(|| HostError::new("E_PROCESS", "进程不存在"))?;
        let exit_code = process
            .stop()
            .map_err(|e| HostError::new("E_PROCESS", format!("停止失败：{}", e)))?;
        Ok(json!({ "ok": true, "exitCode": exit_code }))
    }

    fn op_apps_call(&self, payload: &Json) -> Result<Json, HostError> {
        let target_app = payload
            .get("app_id")
            .and_then(Json::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let method = payload
            .get("method")
            .and_then(Json::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if target_app.is_empty()
            || target_app.len() > 64
            || target_app.starts_with('-')
            || target_app.ends_with('-')
            || !target_app
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(HostError::new("APP_ID_INVALID", "目标 app_id 非法"));
        }
        if method.is_empty()
            || !method.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
            || !method.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(HostError::new("APP_METHOD_INVALID", "目标函数名非法"));
        }
        if target_app == self.app_id {
            return Err(HostError::new("APP_CALL_SELF", "应用不能调用自身"));
        }
        if !self.imports.iter().any(|id| id == &target_app) {
            return Err(HostError::new(
                "APP_IMPORT_NOT_DECLARED",
                format!("未在 imports 中声明应用：{}", target_app),
            ));
        }
        let record = crate::apps::registry::load(&target_app)
            .ok_or_else(|| HostError::new("APP_TARGET_NOT_FOUND", format!("应用不存在：{}", target_app)))?;
        if !self.hub.is_active(&target_app) {
            return Err(HostError::new(
                "APP_TARGET_INACTIVE",
                format!("应用未上架或已停用：{}", target_app),
            ));
        }
        if !record.manifest.exports.iter().any(|item| item.name == method) {
            return Err(HostError::new(
                "APP_EXPORT_NOT_FOUND",
                format!("应用 {} 未对外暴露 {}", target_app, method),
            ));
        }

        let mut dirs = self.hub.bindings_for(&self.user_id, &target_app);
        dirs.retain(|key, _| record.manifest.dirs.iter().any(|item| &item.key == key));
        let missing: Vec<String> = record
            .manifest
            .dirs
            .iter()
            .filter(|item| item.required && !dirs.contains_key(&item.key))
            .map(|item| item.key.clone())
            .collect();
        if !missing.is_empty() {
            return Err(HostError::new(
                "APP_TARGET_NO_DATA_DIR",
                format!("应用 {} 未绑定数据目录：{}", target_app, missing.join("、")),
            ));
        }

        let _guard = AppCallGuard::enter()?;
        let argument = payload.get("payload").cloned().unwrap_or(json!({}));
        let timeout = payload
            .get("timeout_ms")
            .and_then(Json::as_u64)
            .unwrap_or(10000)
            .clamp(1000, 30000);
        let exec = Arc::new(ExecCtx {
            app_id: target_app.clone(),
            user_id: self.user_id.clone(),
            hub: Arc::clone(&self.hub),
            dirs,
            source: "app".to_string(),
            source_name: Some(format!("{}:{}", self.app_id, method)),
            notify_allowed: record.manifest.permissions.notify,
            udp_allowed: record.manifest.permissions.udp,
            sqlite: Mutex::new(HashMap::new()),
            dev: false,
            imports: record.manifest.imports.clone(),
        });
        run_with_session(
            Arc::clone(&record.package),
            exec,
            &record.manifest.entry.script,
            &method,
            argument,
            Duration::from_millis(timeout),
        )
        .map_err(|error| {
            HostError::new(
                &error.code,
                format!("应用 {} 的 {} 调用失败：{}", target_app, method, error.message),
            )
        })
    }
}

fn json_params(params: Option<&Json>) -> Vec<rusqlite::types::Value> {
    match params.and_then(|v| v.as_array()) {
        Some(items) => items.iter().map(json_to_sql_value).collect(),
        None => Vec::new(),
    }
}

fn json_to_sql_value(value: &Json) -> rusqlite::types::Value {
    match value {
        Json::Null => rusqlite::types::Value::Null,
        Json::Bool(b) => rusqlite::types::Value::Integer(if *b { 1 } else { 0 }),
        Json::Number(n) => {
            if let Some(i) = n.as_i64() {
                rusqlite::types::Value::Integer(i)
            } else {
                rusqlite::types::Value::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        Json::String(s) => rusqlite::types::Value::Text(s.clone()),
        other => rusqlite::types::Value::Text(other.to_string()),
    }
}

fn sql_value_to_json(value: rusqlite::types::Value) -> Json {
    use base64::Engine;
    match value {
        rusqlite::types::Value::Null => Json::Null,
        rusqlite::types::Value::Integer(i) => json!(i),
        rusqlite::types::Value::Real(f) => json!(f),
        rusqlite::types::Value::Text(s) => Json::String(s),
        rusqlite::types::Value::Blob(b) => json!(base64::engine::general_purpose::STANDARD.encode(b)),
    }
}

struct AppResolver;

impl Resolver for AppResolver {
    fn resolve<'js>(&mut self, _ctx: &Ctx<'js>, base: &str, name: &str) -> rquickjs::Result<String> {
        if name == "bf" || name == "appkit" {
            return Ok("bf".to_string());
        }
        let mut parts: Vec<&str> = base.split('/').collect();
        parts.pop();
        if name.starts_with("./") || name.starts_with("../") {
            for segment in name.split('/') {
                match segment {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    other => parts.push(other),
                }
            }
            return Ok(parts.join("/"));
        }
        Ok(name.to_string())
    }
}

struct AppLoader {
    package: Arc<crate::apps::package::AppPackage>,
}

impl rquickjs::loader::Loader for AppLoader {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str) -> rquickjs::Result<Module<'js, rquickjs::module::Declared>> {
        if name == "bf" {
            return Module::declare(ctx.clone(), "bf", BF_MODULE);
        }
        let relative = name.strip_prefix("pkg/").unwrap_or(name);
        let source = self.package.read_text(relative)
            .map_err(|_| rquickjs::Error::new_loading_message(name, "模块文件不存在"))?;
        Module::declare(ctx.clone(), name, source)
    }
}

fn caught_to_run_error(ctx: &Ctx<'_>, error: CaughtError) -> RunError {
    let _ = ctx;
    match error {
        CaughtError::Exception(ex) => {
            let message = ex.message().unwrap_or_else(|| "脚本异常".to_string());
            let stack = ex.stack().unwrap_or_default();
            let code = ex
                .get::<_, Option<String>>("code")
                .ok()
                .flatten()
                .unwrap_or_else(|| "E_RUNTIME".to_string());
            RunError { code, message, stack }
        }
        CaughtError::Value(value) => {
            let message = value
                .as_string()
                .and_then(|s| s.to_string().ok())
                .unwrap_or_else(|| "脚本抛出非异常值".to_string());
            RunError::new("E_RUNTIME", &message)
        }
        CaughtError::Error(error) => RunError::new("E_RUNTIME", &error.to_string()),
    }
}

pub struct JsSession {
    rt: Runtime,
    ctx: Context,
    deadline: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

impl JsSession {
    pub fn new(package: Arc<crate::apps::package::AppPackage>, exec: Arc<ExecCtx>, script: &str) -> Result<Self, String> {
        Self::new_with_cancel(package, exec, script, None)
    }

    pub fn new_with_cancel(
        package: Arc<crate::apps::package::AppPackage>,
        exec: Arc<ExecCtx>,
        script: &str,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<Self, String> {
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        rt.set_memory_limit(64 * 1024 * 1024);
        rt.set_max_stack_size(4 * 1024 * 1024);
        let deadline = Arc::new(AtomicU64::new(u64::MAX));
        let cancel = cancel.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        let handler_deadline = Arc::clone(&deadline);
        let handler_cancel = Arc::clone(&cancel);
        rt.set_interrupt_handler(Some(Box::new(move || {
            let limit = handler_deadline.load(Ordering::Relaxed);
            (limit != u64::MAX && now_millis() > limit) || handler_cancel.load(Ordering::Relaxed)
        })));
        rt.set_loader(AppResolver, AppLoader {
            package: Arc::clone(&package),
        });

        let exec_for_host = Arc::clone(&exec);
        let module_name = format!("pkg/{}", script);
        let source = package.read_text(script).map_err(|e| format!("{}: {}", script, e))?;

        let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
        ctx.with(|ctx| -> Result<(), String> {
            let host = Function::new(ctx.clone(), move |op: String, payload: String| -> String {
                let payload_json: Json = serde_json::from_str(&payload).unwrap_or(Json::Null);
                match exec_for_host.invoke(&op, &payload_json) {
                    Ok(data) => json!({ "ok": true, "data": data }).to_string(),
                    Err(e) => json!({ "ok": false, "code": e.code, "message": e.message }).to_string(),
                }
            })
            .map_err(|e| e.to_string())?;
            ctx.globals().set("__bfInvoke", host).map_err(|e| e.to_string())?;
            ctx.eval::<(), _>(JS_HELPERS).map_err(|e| e.to_string())?;
            let declared = Module::declare(ctx.clone(), module_name, source).catch(&ctx).map_err(|e| caught_to_run_error(&ctx, e).message)?;
            let (module, promise) = declared.eval().catch(&ctx).map_err(|e| caught_to_run_error(&ctx, e).message)?;
            let _: Value = promise.finish().catch(&ctx).map_err(|e| caught_to_run_error(&ctx, e).message)?;
            let namespace: Object = module.namespace().catch(&ctx).map_err(|e| caught_to_run_error(&ctx, e).message)?;
            ctx.globals().set("__bfModule", namespace).map_err(|e| e.to_string())?;
            Ok(())
        })?;

        Ok(JsSession { rt, ctx, deadline, cancel })
    }

    fn set_deadline(&self, timeout: Duration) {
        let limit = now_millis().saturating_add(timeout.as_millis() as u64);
        self.deadline.store(limit, Ordering::Relaxed);
    }

    fn clear_deadline(&self) {
        self.deadline.store(u64::MAX, Ordering::Relaxed);
    }

    pub fn call(&self, method: &str, payload: Json, timeout: Duration) -> Result<Json, RunError> {
        self.set_deadline(timeout);
        let result = self.call_inner(method, payload);
        self.clear_deadline();
        result
    }

    pub fn call_untimed(&self, method: &str, payload: Json) -> Result<Json, RunError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(RunError::new("E_CANCELLED", "后台任务已取消"));
        }
        self.clear_deadline();
        self.call_inner(method, payload)
    }

    fn call_inner(&self, method: &str, payload: Json) -> Result<Json, RunError> {
        self.ctx.with(|ctx| -> Result<Json, RunError> {
            let run: Function = match ctx.globals().get("__bfRun") {
                Ok(f) => f,
                Err(e) => return Err(RunError::new("E_RUNTIME", &e.to_string())),
            };
            let module: Value = match ctx.globals().get("__bfModule") {
                Ok(v) => v,
                Err(e) => return Err(RunError::new("E_RUNTIME", &e.to_string())),
            };
            let payload_json = payload.to_string();
            let promise: Promise = match run.call((module, method.to_string(), payload_json)) {
                Ok(p) => p,
                Err(e) => return Err(RunError::new("E_RUNTIME", &e.to_string())),
            };
            let value: Value = match promise.finish().catch(&ctx) {
                Ok(v) => v,
                Err(e) => return Err(caught_to_run_error(&ctx, e)),
            };
            let stringify: Function = match ctx.globals().get("__bfJson") {
                Ok(f) => f,
                Err(e) => return Err(RunError::new("E_RUNTIME", &e.to_string())),
            };
            let text: String = match stringify.call((value,)) {
                Ok(t) => t,
                Err(e) => return Err(RunError::new("E_RUNTIME", &e.to_string())),
            };
            Ok(serde_json::from_str::<Json>(&text).unwrap_or(Json::Null))
        })
    }

    pub fn dispatch(&self, event: &str, from: &str, data_json: &str) -> Result<(), RunError> {
        let code = format!(
            "globalThis.__bfDispatch({}, {}, {})",
            serde_json::to_string(event).unwrap_or_else(|_| "\"\"".to_string()),
            serde_json::to_string(from).unwrap_or_else(|_| "\"\"".to_string()),
            serde_json::to_string(data_json).unwrap_or_else(|_| "\"\"".to_string()),
        );
        self.ctx.with(|ctx| -> Result<(), RunError> {
            ctx.eval::<Value, _>(code)
                .catch(&ctx)
                .map(|_| ())
                .map_err(|e| caught_to_run_error(&ctx, e))
        })
    }
}

impl Drop for JsSession {
    fn drop(&mut self) {
        let _ = &self.rt;
    }
}

pub fn run_with_session(
    package: Arc<crate::apps::package::AppPackage>,
    exec: Arc<ExecCtx>,
    script: &str,
    method: &str,
    payload: Json,
    timeout: Duration,
) -> Result<Json, RunError> {
    let session = JsSession::new(package, exec, script)
        .map_err(|e| RunError::new("E_RUNTIME", &e))?;
    session.call(method, payload, timeout)
}
