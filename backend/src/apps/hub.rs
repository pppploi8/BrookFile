use crate::ai::{AiModels, notify::{NotifyInput, NotifyService}};
use crate::apps::manifest::{FileHookDecl, Manifest};
use crate::apps::{cron::Cron, registry, runtime::{run_with_session, ExecCtx, JsSession}};
use actix_web::web::Bytes;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::connect_async;

#[derive(Clone)]
pub struct WsPeer {
    pub id: String,
    pub tx: UnboundedSender<Value>,
}

pub struct RoomHub {
    rooms: Mutex<HashMap<(String, String, String), HashMap<String, WsPeer>>>,
    push_bridges: Mutex<HashMap<(String, String), HashMap<String, UnboundedSender<Value>>>>,
}

impl RoomHub {
    pub fn new() -> Self {
        RoomHub {
            rooms: Mutex::new(HashMap::new()),
            push_bridges: Mutex::new(HashMap::new()),
        }
    }

    pub fn add_push_bridge(&self, app_id: &str, user_id: &str, peer_id: &str, tx: UnboundedSender<Value>) {
        let mut guard = self.push_bridges.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entry((app_id.to_string(), user_id.to_string()))
            .or_default()
            .insert(peer_id.to_string(), tx);
    }

    pub fn remove_push_bridge(&self, app_id: &str, user_id: &str, peer_id: &str) {
        let mut guard = self.push_bridges.lock().unwrap_or_else(|e| e.into_inner());
        let key = (app_id.to_string(), user_id.to_string());
        if let Some(peers) = guard.get_mut(&key) {
            peers.remove(peer_id);
            if peers.is_empty() {
                guard.remove(&key);
            }
        }
    }

    pub fn add(&self, app_id: &str, user_id: &str, channel: &str, peer: WsPeer) {
        let mut guard = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entry((app_id.to_string(), user_id.to_string(), channel.to_string()))
            .or_default()
            .insert(peer.id.clone(), peer);
    }

    pub fn remove(&self, app_id: &str, user_id: &str, channel: &str, peer_id: &str) {
        let mut guard = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(peers) = guard.get_mut(&(app_id.to_string(), user_id.to_string(), channel.to_string())) {
            peers.remove(peer_id);
            if peers.is_empty() {
                guard.remove(&(app_id.to_string(), user_id.to_string(), channel.to_string()));
            }
        }
    }

    pub fn broadcast_except(&self, app_id: &str, user_id: &str, channel: &str, payload: &Value, except: Option<&str>) {
        let guard = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(peers) = guard.get(&(app_id.to_string(), user_id.to_string(), channel.to_string())) {
            let text = payload.to_string();
            for (id, peer) in peers {
                if except.map_or(false, |e| e == id) {
                    continue;
                }
                let _ = peer.tx.send(json!({ "t": "msg", "data": payload }));
                let _ = text;
            }
        }
    }

    pub fn broadcast_app(&self, app_id: &str, user_id: &str, payload: &Value) {
        self.broadcast_except(app_id, user_id, "", payload, None);
        let guard = self.push_bridges.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(peers) = guard.get(&(app_id.to_string(), user_id.to_string())) {
            for tx in peers.values() {
                let _ = tx.send(json!({ "t": "push", "app": app_id, "data": payload }));
            }
        }
    }

    pub fn send_peer(&self, app_id: &str, user_id: &str, channel: &str, peer_id: &str, payload: &Value) -> bool {
        let guard = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(&(app_id.to_string(), user_id.to_string(), channel.to_string())) {
            Some(peers) => match peers.get(peer_id) {
                Some(peer) => {
                    // peer id 里的 channel 由调用方保证；同名 peer 再按 user 匹配
                    let _ = peer.tx.send(json!({ "t": "msg", "data": payload }));
                    true
                }
                None => false,
            },
            None => false,
        }
    }

    pub fn peers_of(&self, app_id: &str, channel: &str) -> Vec<String> {
        let guard = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        for ((app, _user, ch), peers) in guard.iter() {
            if app == app_id && ch == channel {
                out.extend(peers.keys().cloned());
            }
        }
        out
    }

    /// 关掉某应用全部连接（应用下架 / 删除时）。
    pub fn drop_app(&self, app_id: &str) {
        let mut guard = self.rooms.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|(app, _, _), _| app != app_id);
        drop(guard);
        let mut bridges = self.push_bridges.lock().unwrap_or_else(|e| e.into_inner());
        bridges.retain(|(app, _), _| app != app_id);
    }
}

pub enum TunnelFrame {
    Json(Value),
    Binary(Vec<u8>),
}

pub struct TunnelConn {
    pub tx: UnboundedSender<TunnelFrame>,
}

type TunnelOwner = (String, String, bool);

struct PendingEntry {
    owner: TunnelOwner,
    tx: tokio::sync::oneshot::Sender<Value>,
}

struct StreamEntry {
    owner: TunnelOwner,
    tx: UnboundedSender<Result<Bytes, std::io::Error>>,
}

#[derive(Default)]
pub struct TunnelHub {
    clients: Mutex<HashMap<(String, String, bool), UnboundedSender<Value>>>,
    conns: Mutex<HashMap<String, TunnelConn>>,
    pending: Mutex<HashMap<String, PendingEntry>>,
    streams: Mutex<HashMap<String, StreamEntry>>,
}

impl TunnelHub {
    pub fn new() -> Self {
        TunnelHub {
            clients: Mutex::new(HashMap::new()),
            conns: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            streams: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(&self, app_id: &str, name: &str, dev: bool, tx: UnboundedSender<Value>) {
        let mut guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert((app_id.to_string(), name.to_string(), dev), tx);
    }

    pub fn unregister(&self, app_id: &str, name: &str, dev: bool) {
        let mut guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&(app_id.to_string(), name.to_string(), dev));
    }

    pub fn is_online(&self, app_id: &str, name: &str, dev: bool) -> bool {
        let guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        guard.contains_key(&(app_id.to_string(), name.to_string(), dev))
    }

    pub fn client_send(&self, app_id: &str, name: &str, dev: bool, frame: Value) -> bool {
        let guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(&(app_id.to_string(), name.to_string(), dev)) {
            Some(tx) => tx.send(frame).is_ok(),
            None => false,
        }
    }

    pub fn add_conn(&self, conn_id: &str, tx: UnboundedSender<TunnelFrame>) {
        let mut guard = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            conn_id.to_string(),
            TunnelConn { tx },
        );
    }

    pub fn remove_conn(&self, conn_id: &str) {
        let mut guard = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(conn_id);
    }

    pub fn conn_send(&self, conn_id: &str, frame: TunnelFrame) -> bool {
        let guard = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(conn_id) {
            Some(conn) => conn.tx.send(frame).is_ok(),
            None => false,
        }
    }

    pub fn add_pending(
        &self,
        conn_id: &str,
        app_id: &str,
        name: &str,
        dev: bool,
        tx: tokio::sync::oneshot::Sender<Value>,
    ) {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            conn_id.to_string(),
            PendingEntry {
                owner: (app_id.to_string(), name.to_string(), dev),
                tx,
            },
        );
    }

    pub fn take_pending(&self, conn_id: &str) -> Option<tokio::sync::oneshot::Sender<Value>> {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(conn_id).map(|entry| entry.tx)
    }

    pub fn resolve_pending(&self, conn_id: &str, value: Value) -> bool {
        if let Some(tx) = self.take_pending(conn_id) {
            let _ = tx.send(value);
            return true;
        }
        false
    }

    pub fn open_stream(
        &self,
        conn_id: &str,
        app_id: &str,
        name: &str,
        dev: bool,
        tx: UnboundedSender<Result<Bytes, std::io::Error>>,
    ) {
        let mut guard = self.streams.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            conn_id.to_string(),
            StreamEntry {
                owner: (app_id.to_string(), name.to_string(), dev),
                tx,
            },
        );
    }

    pub fn send_stream(&self, conn_id: &str, chunk: Bytes) -> bool {
        let guard = self.streams.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(conn_id) {
            Some(entry) => entry.tx.send(Ok(chunk)).is_ok(),
            None => false,
        }
    }

    pub fn end_stream(&self, conn_id: &str) {
        let mut guard = self.streams.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(conn_id);
    }

    pub fn fail_stream(&self, conn_id: &str, message: &str) {
        let entry = {
            let mut guard = self.streams.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(conn_id)
        };
        if let Some(entry) = entry {
            let _ = entry
                .tx
                .send(Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, message)));
        }
    }

    pub fn cleanup_owner(&self, app_id: &str, name: &str, dev: bool) {
        let owner = (app_id.to_string(), name.to_string(), dev);
        {
            let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|_, entry| entry.owner != owner);
        }
        {
            let mut guard = self.streams.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|_, entry| {
                if entry.owner != owner {
                    return true;
                }
                let _ = entry.tx.send(Err(std::io::Error::new(
                    std::io::ErrorKind::ConnectionAborted,
                    "tunnel closed",
                )));
                false
            });
        }
    }

    pub fn drop_app(&self, app_id: &str) {
        let mut guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|(app, _, _), _| app != app_id);
        drop(guard);
        let mut streams = self.streams.lock().unwrap_or_else(|e| e.into_inner());
        streams.retain(|_, entry| entry.owner.0 != app_id);
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.retain(|_, entry| entry.owner.0 != app_id);
    }
}

pub struct BgHandle {
    pub tx: std::sync::mpsc::Sender<BgCommand>,
}

pub struct BackgroundJob {
    pub id: String,
    pub app_id: String,
    pub user_id: String,
    pub name: String,
    pub state: String,
    pub progress: Option<Value>,
    pub message: Option<String>,
    pub result: Option<Value>,
    pub error: Option<Value>,
    pub created_at: String,
    pub updated_at: String,
    pub cancel: Arc<AtomicBool>,
}

impl BackgroundJob {
    pub fn to_json(&self) -> Value {
        json!({
            "job_id": self.id,
            "name": self.name,
            "state": self.state,
            "progress": self.progress,
            "message": self.message,
            "result": self.result,
            "error": self.error,
            "created_at": self.created_at,
            "updated_at": self.updated_at
        })
    }
}

pub enum BgCommand {
    Call {
        name: String,
        payload: Value,
        reply: std::sync::mpsc::Sender<Result<Value, crate::apps::runtime::RunError>>,
    },
    Channel {
        event: String,
        from: String,
        data: Value,
    },
    Stop,
}

enum WsCommand {
    Send(String),
    Close,
}

struct ExternalWsClient {
    id: String,
    app_id: String,
    user_id: String,
    dev: bool,
    url: String,
    headers: Vec<(String, String)>,
    reconnect: bool,
    reconnect_delay_ms: u64,
    bg_tx: std::sync::mpsc::Sender<BgCommand>,
    out_tx: Mutex<Option<UnboundedSender<WsCommand>>>,
    closed: AtomicBool,
    started: AtomicBool,
}

#[derive(Clone)]
pub struct DevRuntime {
    pub package_dir: PathBuf,
    pub manifest: Manifest,
    pub bindings: HashMap<String, PathBuf>,
}

pub struct AppHub {
    pub models: Arc<AiModels>,
    pub notify: Arc<NotifyService>,
    pub rooms: RoomHub,
    pub tunnels: TunnelHub,
    pub processes: crate::apps::processes::ProcessRegistry,
    background: Mutex<HashMap<(String, String), BgHandle>>,
    dev_background: Mutex<HashMap<(String, String), BgHandle>>,
    dev_runtimes: Mutex<HashMap<(String, String), DevRuntime>>,
    background_jobs: Mutex<HashMap<String, BackgroundJob>>,
    pub running_timers: Mutex<HashSet<String>>,
    uploads: Mutex<HashMap<String, UploadTarget>>,
    ws_clients: Mutex<HashMap<String, Arc<ExternalWsClient>>>,
    ws_runtime: Mutex<Option<tokio::runtime::Handle>>,
    log_notify_cooldowns: Mutex<HashMap<(String, String), Instant>>,
}

pub struct UploadTarget {
    pub user_id: String,
    pub app_id: String,
    pub key: String,
    pub base: PathBuf,
    pub path: PathBuf,
    pub rel: String,
    pub name: String,
    pub create: bool,
    pub expires: Instant,
}

impl AppHub {
    pub fn new(models: Arc<AiModels>, notify: Arc<NotifyService>) -> Self {
        AppHub {
            models,
            notify,
            rooms: RoomHub::new(),
            tunnels: TunnelHub::new(),
            processes: crate::apps::processes::ProcessRegistry::new(),
            background: Mutex::new(HashMap::new()),
            dev_background: Mutex::new(HashMap::new()),
            dev_runtimes: Mutex::new(HashMap::new()),
            background_jobs: Mutex::new(HashMap::new()),
            running_timers: Mutex::new(HashSet::new()),
            uploads: Mutex::new(HashMap::new()),
            ws_clients: Mutex::new(HashMap::new()),
            ws_runtime: Mutex::new(tokio::runtime::Handle::try_current().ok()),
            log_notify_cooldowns: Mutex::new(HashMap::new()),
        }
    }

    pub fn issue_upload(&self, target: UploadTarget) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        let mut uploads = self.uploads.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        uploads.retain(|_, item| item.expires > now);
        uploads.insert(token.clone(), target);
        token
    }

    pub fn take_upload(&self, token: &str, user_id: &str, app_id: &str) -> Option<UploadTarget> {
        let mut uploads = self.uploads.lock().unwrap_or_else(|e| e.into_inner());
        let target = uploads.remove(token)?;
        if target.user_id != user_id || target.app_id != app_id || target.expires <= Instant::now() {
            return None;
        }
        Some(target)
    }

    pub fn status_of(&self, app_id: &str) -> String {
        match self.models.app_state_model.all() {
            Ok(rows) => rows
                .into_iter()
                .find(|(id, _)| id == app_id)
                .map(|(_, status)| status)
                .unwrap_or_else(|| "pending".to_string()),
            Err(_) => "pending".to_string(),
        }
    }

    pub fn is_active(&self, app_id: &str) -> bool {
        self.status_of(app_id) == "active"
    }

    fn user_root(&self, user_id: &str) -> Option<PathBuf> {
        self.models
            .user_model
            .get_user_full(user_id)
            .ok()
            .flatten()
            .and_then(|user| user.root_path)
            .map(PathBuf::from)
    }

    pub fn bindings_for(&self, user_id: &str, app_id: &str) -> HashMap<String, PathBuf> {
        let mut map = HashMap::new();
        let root = self.user_root(user_id);
        if let Ok(rows) = self.models.binding_model.list(user_id, app_id) {
            for row in rows {
                let abs = match &root {
                    Some(base) if row.path == "/" => base.clone(),
                    Some(base) => base.join(&row.path),
                    None => PathBuf::from(&row.path),
                };
                map.insert(row.dir_key, abs);
            }
        }
        map
    }

    pub fn binding_paths(&self, user_id: &str, app_id: &str) -> HashMap<String, (String, PathBuf)> {
        let mut map = HashMap::new();
        let root = self.user_root(user_id);
        if let Ok(rows) = self.models.binding_model.list(user_id, app_id) {
            for row in rows {
                let abs = match &root {
                    Some(base) if row.path == "/" => base.clone(),
                    Some(base) => base.join(&row.path),
                    None => PathBuf::from(&row.path),
                };
                map.insert(row.dir_key.clone(), (row.path.clone(), abs));
            }
        }
        map
    }

    pub fn program_bindings_for(&self, user_id: &str, app_id: &str) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Ok(rows) = self.models.program_binding_model.list(user_id, app_id) {
            for row in rows {
                if !row.path.trim().is_empty() {
                    map.insert(row.program_key, row.path);
                }
            }
        }
        map
    }

    pub fn resolve_app_program(&self, user_id: &str, app_id: &str, key: &str) -> Result<PathBuf, String> {
        let record = registry::load(app_id).ok_or_else(|| "APP_NOT_FOUND".to_string())?;
        let program = record
            .manifest
            .programs
            .iter()
            .find(|item| item.key == key)
            .ok_or_else(|| "PROGRAM_NOT_DECLARED".to_string())?;
        let selected = self
            .program_bindings_for(user_id, app_id)
            .remove(key)
            .unwrap_or_default();
        if !selected.trim().is_empty() {
            return crate::apps::programs::canonical_program_path(&selected);
        }
        crate::apps::programs::resolve_command(&program.command)
    }

    pub fn detected_programs(&self, user_id: &str, app_id: &str) -> HashMap<String, PathBuf> {
        let mut map = HashMap::new();
        let record = match registry::load(app_id) {
            Some(record) => record,
            None => return map,
        };
        let selected = self.program_bindings_for(user_id, app_id);
        for program in &record.manifest.programs {
            if selected.contains_key(&program.key) {
                continue;
            }
            if let Ok(path) = crate::apps::programs::resolve_command(&program.command) {
                map.insert(program.key.clone(), path);
            }
        }
        map
    }

    pub fn log(
        &self,
        app_id: &str,
        user_id: &str,
        source: &str,
        source_name: Option<&str>,
        level: &str,
        message: &str,
        duration_ms: Option<i64>,
        detail: Option<Value>,
    ) {
        self.log_with_dev(app_id, user_id, source, source_name, level, message, duration_ms, detail, false);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log_with_dev(
        &self,
        app_id: &str,
        user_id: &str,
        source: &str,
        source_name: Option<&str>,
        level: &str,
        message: &str,
        duration_ms: Option<i64>,
        detail: Option<Value>,
        dev: bool,
    ) {
        // 日志只有 debug/warn/error 三级；info 及未知级别统一按 debug 处理。
        // debug 只在调试运行时落库，正式运行直接忽略。
        let level = match level {
            "warn" => "warn",
            "error" => "error",
            _ => "debug",
        };
        if level == "debug"
            && !self.has_dev_runtime(app_id, user_id)
            && !self.has_dev_background(app_id, user_id)
            && self.models.dev_session_model.get(app_id).ok().flatten().is_none()
        {
            return;
        }
        let detail_text = detail.map(|v| v.to_string());
        self.models.app_log_model.insert(
            app_id,
            user_id,
            source,
            source_name,
            level,
            message,
            duration_ms,
            detail_text.as_deref(),
        );
        if !dev && (level == "warn" || level == "error") && self.is_active(app_id) {
            self.notify_log_alert(app_id, user_id, source, source_name, level, message);
        }
    }

    fn notify_log_alert(
        &self,
        app_id: &str,
        user_id: &str,
        source: &str,
        source_name: Option<&str>,
        level: &str,
        message: &str,
    ) {
        let now = Instant::now();
        let cooldown = Duration::from_secs(60 * 60);
        {
            let mut guard = self.log_notify_cooldowns.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|_, last| now.duration_since(*last) < cooldown);
            let key = (user_id.to_string(), app_id.to_string());
            if guard.contains_key(&key) {
                return;
            }
            guard.insert(key, now);
        }

        let app_name = registry::load(app_id)
            .map(|record| record.manifest.name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| app_id.to_string());
        let source_label = match source {
            "http" => "接口",
            "timer" => "定时任务",
            "background" => "后台任务",
            "lifecycle" => "生命周期",
            "file_hook" => "文件监听",
            _ => "应用",
        };
        let mut body = if message.starts_with(source_label) {
            message.to_string()
        } else if let Some(name) = source_name.filter(|name| !name.is_empty()) {
            if message.starts_with(name) {
                format!("{}：{}", source_label, message)
            } else {
                format!("{} {}：{}", source_label, name, message)
            }
        } else {
            format!("{}：{}", source_label, message)
        };
        if body.chars().count() > 1000 {
            body = body.chars().take(1000).collect::<String>();
            body.push('…');
        }
        let title = if level == "error" {
            format!("{} 运行错误", app_name)
        } else {
            format!("{} 运行警告", app_name)
        };
        let _ = self.notify_app(
            app_id,
            user_id,
            &app_name,
            level,
            &title,
            &body,
            Some(format!("/apps/{}", app_id)),
        );
    }

    pub fn notify_app(&self, app_id: &str, user_id: &str, name: &str, level: &str, title: &str, body: &str, link: Option<String>) -> Result<String, String> {
        let link = link.unwrap_or_else(|| format!("/apps/{}", app_id));
        self.notify.push(NotifyInput {
            user_id,
            source_kind: "app",
            source_id: Some(app_id),
            source_name: name,
            level,
            title,
            body,
            link: Some(&link),
        })
    }

    pub fn has_dev_runtime(&self, app_id: &str, user_id: &str) -> bool {
        self.dev_runtimes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&(app_id.to_string(), user_id.to_string()))
    }

    pub fn has_dev_background(&self, app_id: &str, user_id: &str) -> bool {
        self.dev_background
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&(app_id.to_string(), user_id.to_string()))
    }

    pub fn start_dev_runtime(
        self: &Arc<Self>,
        app_id: &str,
        user_id: &str,
        package_dir: PathBuf,
        manifest: Manifest,
        bindings: HashMap<String, PathBuf>,
    ) {
        {
            let mut guard = self.dev_runtimes.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                (app_id.to_string(), user_id.to_string()),
                DevRuntime {
                    package_dir,
                    manifest,
                    bindings,
                },
            );
        }
        if self
            .dev_runtimes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(app_id.to_string(), user_id.to_string()))
            .and_then(|r| r.manifest.background.as_ref())
            .is_some()
        {
            let _ = self.ensure_dev_background(app_id, user_id);
        }
    }

    pub fn stop_dev_runtime(&self, app_id: &str, user_id: &str) {
        self.stop_dev_background(app_id, user_id);
        self.dev_runtimes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(app_id.to_string(), user_id.to_string()));
        self.rooms.drop_app(&format!("dev:{}", app_id));
        let mut timers = self.running_timers.lock().unwrap_or_else(|e| e.into_inner());
        timers.retain(|key| !key.starts_with(&format!("dev:{}:{}:", app_id, user_id)));
    }

    pub fn stop_all_dev_runtime_for(&self, app_id: &str) {
        let keys: Vec<String> = self
            .dev_runtimes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .filter(|(app, _)| app == app_id)
            .map(|(_, user)| user.clone())
            .collect();
        for user_id in keys {
            self.stop_dev_runtime(app_id, &user_id);
        }
    }

    fn ensure_dev_background(self: &Arc<Self>, app_id: &str, user_id: &str) -> Result<BgHandle, crate::apps::runtime::RunError> {
        {
            let guard = self.dev_background.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(handle) = guard.get(&(app_id.to_string(), user_id.to_string())) {
                return Ok(BgHandle { tx: handle.tx.clone() });
            }
        }

        let launch = self
            .dev_runtimes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(app_id.to_string(), user_id.to_string()))
            .cloned()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_BACKGROUND", "dev 运行时未启动"))?;
        let bg = launch
            .manifest
            .background
            .clone()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_APP", "应用未声明后台脚本"))?;
        let missing: Vec<String> = launch
            .manifest
            .dirs
            .iter()
            .filter(|d| d.required && !launch.bindings.contains_key(&d.key))
            .map(|d| d.key.clone())
            .collect();
        if !missing.is_empty() {
            return Err(crate::apps::runtime::RunError::new("E_DIR", "数据目录未绑定"));
        }

        let exec = Arc::new(ExecCtx {
            app_id: app_id.to_string(),
            user_id: user_id.to_string(),
            hub: Arc::clone(self),
            dirs: launch.bindings.clone(),
            source: "background".to_string(),
            source_name: Some(bg.module.clone()),
            notify_allowed: launch.manifest.permissions.notify,
            udp_allowed: launch.manifest.permissions.udp,
            sqlite: Mutex::new(HashMap::new()),
            dev: true,
            imports: launch.manifest.imports.clone(),
        });

        let init_name = if bg.module.is_empty() { "init".to_string() } else { bg.module.clone() };
        let package = Arc::new(crate::apps::package::AppPackage::from_dir(launch.package_dir.clone()));
        let script = bg.script.clone();
        let (tx, rx) = std::sync::mpsc::channel::<BgCommand>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        {
            let mut guard = self.dev_background.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert((app_id.to_string(), user_id.to_string()), BgHandle { tx: tx.clone() });
        }

        let hub = Arc::clone(self);
        let app_id_owned = app_id.to_string();
        let user_id_owned = user_id.to_string();
        std::thread::spawn(move || {
            let session = match JsSession::new(Arc::clone(&package), Arc::clone(&exec), &script) {
                Ok(session) => session,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            if let Err(error) = session.call(&init_name, json!({}), Duration::from_secs(10)) {
                let _ = ready_tx.send(Err(error.message));
                return;
            }
            let _ = ready_tx.send(Ok(()));

            while let Ok(command) = rx.recv() {
                match command {
                    BgCommand::Stop => break,
                    BgCommand::Call { name, payload, reply } => {
                        let result = session.call(&name, payload, Duration::from_secs(30));
                        let _ = reply.send(result);
                    }
                    BgCommand::Channel { event, from, data } => {
                        let json_text = data.to_string();
                        let _ = session.dispatch(&event, &from, &json_text);
                    }
                }
            }
            let mut guard = hub.dev_background.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&(app_id_owned.clone(), user_id_owned.clone()));
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(BgHandle { tx }),
            Ok(Err(message)) => {
                let mut guard = self.dev_background.lock().unwrap_or_else(|e| e.into_inner());
                guard.remove(&(app_id.to_string(), user_id.to_string()));
                Err(crate::apps::runtime::RunError::new("E_RUNTIME", &message))
            }
            Err(_) => Err(crate::apps::runtime::RunError::new("E_RUNTIME", "后台脚本启动失败")),
        }
    }

    pub fn dev_background_call(self: &Arc<Self>, app_id: &str, user_id: &str, name: &str, payload: Value) -> Result<Value, crate::apps::runtime::RunError> {
        let handle = self.ensure_dev_background(app_id, user_id)?;
        let (tx, rx) = std::sync::mpsc::channel();
        if handle.tx.send(BgCommand::Call { name: name.to_string(), payload, reply: tx }).is_err() {
            return Err(crate::apps::runtime::RunError::new("E_BACKGROUND", "后台脚本已退出"));
        }
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(result) => result,
            Err(_) => Err(crate::apps::runtime::RunError::new("E_TIMEOUT", "后台脚本调用超时")),
        }
    }

    pub fn dev_background_submit(self: &Arc<Self>, app_id: &str, user_id: &str, name: &str, payload: Value) -> Result<Value, crate::apps::runtime::RunError> {
        if name.trim().is_empty() {
            return Err(crate::apps::runtime::RunError::new("E_PARAM", "后台方法不能为空"));
        }
        let launch = self
            .dev_runtimes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(app_id.to_string(), user_id.to_string()))
            .cloned()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_BACKGROUND", "dev 运行时未启动"))?;
        let bg = launch
            .manifest
            .background
            .clone()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_APP", "应用未声明后台脚本"))?;

        let job_id = uuid::Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let created_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        {
            let mut guard = self.background_jobs.lock().unwrap_or_else(|e| e.into_inner());
            if guard.len() > 512 {
                let mut terminal: Vec<(String, String)> = guard
                    .values()
                    .filter(|job| matches!(job.state.as_str(), "succeeded" | "failed" | "cancelled"))
                    .map(|job| (job.updated_at.clone(), job.id.clone()))
                    .collect();
                terminal.sort();
                let remove_count = terminal.len().min(guard.len().saturating_sub(256));
                for (_, id) in terminal.into_iter().take(remove_count) {
                    guard.remove(&id);
                }
            }
            guard.insert(job_id.clone(), BackgroundJob {
                id: job_id.clone(),
                app_id: app_id.to_string(),
                user_id: user_id.to_string(),
                name: name.to_string(),
                state: "queued".to_string(),
                progress: None,
                message: None,
                result: None,
                error: None,
                created_at: created_at.clone(),
                updated_at: created_at,
                cancel: Arc::clone(&cancel),
            });
        }

        let exec = Arc::new(ExecCtx {
            app_id: app_id.to_string(),
            user_id: user_id.to_string(),
            hub: Arc::clone(self),
            dirs: launch.bindings.clone(),
            source: "background".to_string(),
            source_name: Some(format!("{}#{}", bg.module, job_id)),
            notify_allowed: launch.manifest.permissions.notify,
            udp_allowed: launch.manifest.permissions.udp,
            sqlite: Mutex::new(HashMap::new()),
            dev: true,
            imports: launch.manifest.imports.clone(),
        });

        let init_name = if bg.module.is_empty() { "init".to_string() } else { bg.module.clone() };
        let package = Arc::new(crate::apps::package::AppPackage::from_dir(launch.package_dir.clone()));
        let script = bg.script.clone();
        let hub = Arc::clone(self);
        let job_name = name.to_string();
        let thread_job_id = job_id.clone();
        let thread_cancel = Arc::clone(&cancel);
        let mut job_payload = payload;
        if !job_payload.is_object() {
            job_payload = json!({ "payload": job_payload });
        }
        if let Some(object) = job_payload.as_object_mut() {
            object.insert("job_id".to_string(), json!(thread_job_id.clone()));
        }

        std::thread::spawn(move || {
            if thread_cancel.load(Ordering::Relaxed) {
                hub.finish_background_job(&thread_job_id, "cancelled", None, Some(json!({ "code": "E_CANCELLED", "message": "后台任务已取消" })));
                return;
            }
            hub.update_background_job(&thread_job_id, |job| {
                job.state = "running".to_string();
                job.message = Some("运行中".to_string());
            });
            let session = match JsSession::new_with_cancel(Arc::clone(&package), Arc::clone(&exec), &script, Some(Arc::clone(&thread_cancel))) {
                Ok(session) => session,
                Err(e) => {
                    hub.finish_background_job(&thread_job_id, "failed", None, Some(json!({ "code": "E_RUNTIME", "message": e })));
                    return;
                }
            };
            if let Err(error) = session.call(&init_name, json!({}), Duration::from_secs(10)) {
                let state = if thread_cancel.load(Ordering::Relaxed) { "cancelled" } else { "failed" };
                hub.finish_background_job(&thread_job_id, state, None, Some(json!({ "code": error.code, "message": error.message })));
                return;
            }
            match session.call_untimed(&job_name, job_payload) {
                Ok(result) => {
                    let state = if thread_cancel.load(Ordering::Relaxed) { "cancelled" } else { "succeeded" };
                    hub.finish_background_job(&thread_job_id, state, Some(result), None);
                }
                Err(error) => {
                    let state = if thread_cancel.load(Ordering::Relaxed) { "cancelled" } else { "failed" };
                    hub.finish_background_job(&thread_job_id, state, None, Some(json!({ "code": error.code, "message": error.message })));
                }
            }
        });

        Ok(json!({ "job_id": job_id }))
    }

    pub fn stop_dev_background(&self, app_id: &str, user_id: &str) {
        self.close_ws_for(app_id, user_id, true);
        self.cancel_background_jobs(Some(app_id), Some(user_id));
        let mut guard = self.dev_background.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = guard.remove(&(app_id.to_string(), user_id.to_string())) {
            let _ = handle.tx.send(BgCommand::Stop);
        }
    }

    pub fn dispatch_channel_to_dev_background(self: &Arc<Self>, app_id: &str, user_id: &str, event: &str, from: &str, data: Value) {
        if let Ok(handle) = self.ensure_dev_background(app_id, user_id) {
            let _ = handle.tx.send(BgCommand::Channel {
                event: event.to_string(),
                from: from.to_string(),
                data,
            });
        }
    }

    pub fn background_call(self: &Arc<Self>, app_id: &str, user_id: &str, name: &str, payload: Value) -> Result<Value, crate::apps::runtime::RunError> {
        let handle = self.ensure_background(app_id, user_id)?;
        let (tx, rx) = std::sync::mpsc::channel();
        if handle.tx.send(BgCommand::Call { name: name.to_string(), payload, reply: tx }).is_err() {
            return Err(crate::apps::runtime::RunError::new("E_BACKGROUND", "后台脚本已退出"));
        }
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(result) => result,
            Err(_) => Err(crate::apps::runtime::RunError::new("E_TIMEOUT", "后台脚本调用超时")),
        }
    }

    /// 文件监听命中后，以独立 QuickJS 会话调用应用声明的钩子函数。
    pub fn invoke_file_hook(self: &Arc<Self>, app_id: &str, user_id: &str, hook: &FileHookDecl, payload: Value) {
        if hook.script.is_empty() || hook.method.is_empty() {
            return;
        }
        let record = match registry::load(app_id) {
            Some(record) if self.is_active(app_id) => record,
            _ => return,
        };
        let bindings = self.binding_paths(user_id, app_id);
        if record.manifest.dirs.iter().filter(|d| d.required).any(|d| !bindings.contains_key(&d.key)) {
            return;
        }
        if bindings.get(&hook.dir).is_none() {
            return;
        }

        let hub = Arc::clone(self);
        let app = app_id.to_string();
        let user = user_id.to_string();
        let script = hook.script.clone();
        let method = hook.method.clone();
        let hook_name = format!("{}:{}", hook.dir, hook.method);
        let exec_dirs = bindings.into_iter().map(|(key, (_, path))| (key, path)).collect();
        let notify_allowed = record.manifest.permissions.notify;
        let udp_allowed = record.manifest.permissions.udp;
        let imports = record.manifest.imports.clone();
        let package = Arc::clone(&record.package);

        std::thread::spawn(move || {
            let exec = Arc::new(ExecCtx {
                app_id: app.clone(),
                user_id: user.clone(),
                hub: Arc::clone(&hub),
                dirs: exec_dirs,
                source: "file_hook".to_string(),
                source_name: Some(hook_name.clone()),
                notify_allowed,
                udp_allowed,
                sqlite: Mutex::new(HashMap::new()),
                dev: false,
                imports,
            });
            let started = Instant::now();
            if let Err(error) = run_with_session(Arc::clone(&package), exec, &script, &method, payload, Duration::from_secs(60)) {
                let duration = started.elapsed().as_millis() as i64;
                hub.log(
                    &app,
                    &user,
                    "file_hook",
                    Some(&hook_name),
                    "error",
                    &format!("文件变更钩子 {} 失败：{}", hook_name, error.message),
                    Some(duration),
                    Some(json!({ "stack": error.stack })),
                );
            }
        });
    }

    pub fn background_submit(self: &Arc<Self>, app_id: &str, user_id: &str, name: &str, payload: Value) -> Result<Value, crate::apps::runtime::RunError> {
        if name.trim().is_empty() {
            return Err(crate::apps::runtime::RunError::new("E_PARAM", "后台方法不能为空"));
        }
        let record = registry::load(app_id)
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_APP", "应用不存在"))?;
        let bg = record
            .manifest
            .background
            .clone()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_APP", "应用未声明后台脚本"))?;
        let bindings = self.binding_paths(user_id, app_id);
        let missing: Vec<String> = record
            .manifest
            .dirs
            .iter()
            .filter(|d| !bindings.contains_key(&d.key))
            .map(|d| d.key.clone())
            .collect();
        if !missing.is_empty() {
            return Err(crate::apps::runtime::RunError::new("E_DIR", "数据目录未绑定"));
        }

        let job_id = uuid::Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let created_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        {
            let mut guard = self.background_jobs.lock().unwrap_or_else(|e| e.into_inner());
            if guard.len() > 512 {
                let mut terminal: Vec<(String, String)> = guard
                    .values()
                    .filter(|job| matches!(job.state.as_str(), "succeeded" | "failed" | "cancelled"))
                    .map(|job| (job.updated_at.clone(), job.id.clone()))
                    .collect();
                terminal.sort();
                let remove_count = terminal.len().min(guard.len().saturating_sub(256));
                for (_, id) in terminal.into_iter().take(remove_count) {
                    guard.remove(&id);
                }
            }
            guard.insert(job_id.clone(), BackgroundJob {
                id: job_id.clone(),
                app_id: app_id.to_string(),
                user_id: user_id.to_string(),
                name: name.to_string(),
                state: "queued".to_string(),
                progress: None,
                message: None,
                result: None,
                error: None,
                created_at: created_at.clone(),
                updated_at: created_at,
                cancel: Arc::clone(&cancel),
            });
        }

        let exec = Arc::new(ExecCtx {
            app_id: app_id.to_string(),
            user_id: user_id.to_string(),
            hub: Arc::clone(self),
            dirs: bindings.into_iter().map(|(k, (_, p))| (k, p)).collect(),
            source: "background".to_string(),
            source_name: Some(format!("{}#{}", bg.module, job_id)),
            notify_allowed: record.manifest.permissions.notify,
            udp_allowed: record.manifest.permissions.udp,
            sqlite: Mutex::new(HashMap::new()),
            dev: false,
            imports: record.manifest.imports.clone(),
        });

        let init_name = if bg.module.is_empty() { "init".to_string() } else { bg.module.clone() };
        let package = Arc::clone(&record.package);
        let script = bg.script.clone();
        let hub = Arc::clone(self);
        let job_name = name.to_string();
        let thread_job_id = job_id.clone();
        let thread_cancel = Arc::clone(&cancel);
        let mut job_payload = payload;
        if !job_payload.is_object() {
            job_payload = json!({ "payload": job_payload });
        }
        if let Some(object) = job_payload.as_object_mut() {
            object.insert("job_id".to_string(), json!(thread_job_id.clone()));
        }

        std::thread::spawn(move || {
            if thread_cancel.load(Ordering::Relaxed) {
                hub.finish_background_job(&thread_job_id, "cancelled", None, Some(json!({ "code": "E_CANCELLED", "message": "后台任务已取消" })));
                return;
            }
            hub.update_background_job(&thread_job_id, |job| {
                job.state = "running".to_string();
                job.message = Some("运行中".to_string());
            });
            let session = match JsSession::new_with_cancel(Arc::clone(&package), Arc::clone(&exec), &script, Some(Arc::clone(&thread_cancel))) {
                Ok(session) => session,
                Err(e) => {
                    hub.finish_background_job(&thread_job_id, "failed", None, Some(json!({ "code": "E_RUNTIME", "message": e })));
                    return;
                }
            };
            if let Err(error) = session.call(&init_name, json!({}), Duration::from_secs(10)) {
                let state = if thread_cancel.load(Ordering::Relaxed) { "cancelled" } else { "failed" };
                hub.finish_background_job(&thread_job_id, state, None, Some(json!({ "code": error.code, "message": error.message })));
                return;
            }
            match session.call_untimed(&job_name, job_payload) {
                Ok(result) => {
                    let state = if thread_cancel.load(Ordering::Relaxed) { "cancelled" } else { "succeeded" };
                    hub.finish_background_job(&thread_job_id, state, Some(result), None);
                }
                Err(error) => {
                    let state = if thread_cancel.load(Ordering::Relaxed) { "cancelled" } else { "failed" };
                    hub.finish_background_job(&thread_job_id, state, None, Some(json!({ "code": error.code, "message": error.message })));
                }
            }
        });

        Ok(json!({ "job_id": job_id }))
    }

    pub fn background_status(&self, app_id: &str, user_id: &str, job_id: &str) -> Result<Value, crate::apps::runtime::RunError> {
        let guard = self.background_jobs.lock().unwrap_or_else(|e| e.into_inner());
        let job = guard.get(job_id)
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_NOTFOUND", "后台任务不存在"))?;
        if job.app_id != app_id || job.user_id != user_id {
            return Err(crate::apps::runtime::RunError::new("E_NOTFOUND", "后台任务不存在"));
        }
        Ok(job.to_json())
    }

    pub fn background_cancel(&self, app_id: &str, user_id: &str, job_id: &str) -> Result<Value, crate::apps::runtime::RunError> {
        let mut guard = self.background_jobs.lock().unwrap_or_else(|e| e.into_inner());
        let job = guard.get_mut(job_id)
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_NOTFOUND", "后台任务不存在"))?;
        if job.app_id != app_id || job.user_id != user_id {
            return Err(crate::apps::runtime::RunError::new("E_NOTFOUND", "后台任务不存在"));
        }
        job.cancel.store(true, Ordering::Relaxed);
        if job.state == "queued" {
            job.state = "cancelled".to_string();
            job.message = Some("已取消".to_string());
        }
        job.updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        Ok(json!({ "ok": true, "job_id": job.id }))
    }

    pub fn observe_background_push(&self, app_id: &str, user_id: &str, data: &Value) {
        let Some(job_id) = data.get("job_id").and_then(|v| v.as_str()) else { return };
        let Ok(mut guard) = self.background_jobs.lock() else { return };
        let Some(job) = guard.get_mut(job_id) else { return };
        if job.app_id != app_id || job.user_id != user_id {
            return;
        }
        if let Some(progress) = data.get("progress") {
            job.progress = Some(progress.clone());
        }
        if let Some(message) = data.get("message").and_then(|v| v.as_str()) {
            job.message = Some(message.to_string());
        }
        if matches!(job.state.as_str(), "queued" | "running") {
            job.state = "running".to_string();
        }
        job.updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    }

    fn update_background_job<F>(&self, job_id: &str, update: F)
    where
        F: FnOnce(&mut BackgroundJob),
    {
        let mut guard = self.background_jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = guard.get_mut(job_id) {
            update(job);
            job.updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        }
    }

    fn finish_background_job(&self, job_id: &str, state: &str, result: Option<Value>, error: Option<Value>) {
        self.update_background_job(job_id, |job| {
            job.state = state.to_string();
            job.result = result;
            job.error = error;
            job.message = Some(match state {
                "succeeded" => "已完成",
                "cancelled" => "已取消",
                _ => "失败",
            }.to_string());
        });
    }

    fn cancel_background_jobs(&self, app_id: Option<&str>, user_id: Option<&str>) {
        let mut guard = self.background_jobs.lock().unwrap_or_else(|e| e.into_inner());
        for job in guard.values_mut() {
            if app_id.map_or(true, |id| job.app_id == id) && user_id.map_or(true, |id| job.user_id == id) {
                job.cancel.store(true, Ordering::Relaxed);
                if job.state == "queued" {
                    job.state = "cancelled".to_string();
                    job.message = Some("已取消".to_string());
                }
            }
        }
    }

    pub fn dispatch_channel_to_background(self: &Arc<Self>, app_id: &str, user_id: &str, event: &str, from: &str, data: Value) {
        if let Ok(handle) = self.ensure_background(app_id, user_id) {
            let _ = handle.tx.send(BgCommand::Channel {
                event: event.to_string(),
                from: from.to_string(),
                data,
            });
        }
    }

    /// 启动常驻后台脚本；同一应用同一用户只跑一份。
    pub fn ensure_background(self: &Arc<Self>, app_id: &str, user_id: &str) -> Result<BgHandle, crate::apps::runtime::RunError> {
        {
            let guard = self.background.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(handle) = guard.get(&(app_id.to_string(), user_id.to_string())) {
                return Ok(BgHandle { tx: handle.tx.clone() });
            }
        }

        let record = registry::load(app_id).ok_or_else(|| crate::apps::runtime::RunError::new("E_APP", "应用不存在"))?;
        let bg = record
            .manifest
            .background
            .clone()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_APP", "应用未声明后台脚本"))?;

        let bindings = self.binding_paths(user_id, app_id);
        let missing: Vec<String> = record
            .manifest
            .dirs
            .iter()
            .filter(|d| d.required)
            .filter(|d| !bindings.contains_key(&d.key))
            .map(|d| d.key.clone())
            .collect();
        if !missing.is_empty() {
            return Err(crate::apps::runtime::RunError::new("E_DIR", "数据目录未绑定"));
        }

        let exec = Arc::new(ExecCtx {
            app_id: app_id.to_string(),
            user_id: user_id.to_string(),
            hub: Arc::clone(self),
            dirs: bindings.into_iter().map(|(k, (_, p))| (k, p)).collect(),
            source: "background".to_string(),
            source_name: Some(bg.module.clone()),
            notify_allowed: record.manifest.permissions.notify,
            udp_allowed: record.manifest.permissions.udp,
            sqlite: Mutex::new(HashMap::new()),
            dev: false,
            imports: record.manifest.imports.clone(),
        });

        let init_name = if bg.module.is_empty() { "init".to_string() } else { bg.module.clone() };
        let package = Arc::clone(&record.package);
        let script = bg.script.clone();
        let (tx, rx) = std::sync::mpsc::channel::<BgCommand>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        {
            let mut guard = self.background.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert((app_id.to_string(), user_id.to_string()), BgHandle { tx: tx.clone() });
        }

        let hub = Arc::clone(self);
        let app_id_owned = app_id.to_string();
        let user_id_owned = user_id.to_string();
        std::thread::spawn(move || {
            let session = match JsSession::new(Arc::clone(&package), Arc::clone(&exec), &script) {
                Ok(session) => session,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            if let Err(error) = session.call(&init_name, json!({}), Duration::from_secs(10)) {
                let _ = ready_tx.send(Err(error.message));
                return;
            }
            let _ = ready_tx.send(Ok(()));

            while let Ok(command) = rx.recv() {
                match command {
                    BgCommand::Stop => break,
                    BgCommand::Call { name, payload, reply } => {
                        let result = session.call(&name, payload, Duration::from_secs(30));
                        let _ = reply.send(result);
                    }
                    BgCommand::Channel { event, from, data } => {
                        let json_text = data.to_string();
                        let _ = session.dispatch(&event, &from, &json_text);
                    }
                }
            }
            let mut guard = hub.background.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&(app_id_owned.clone(), user_id_owned.clone()));
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(BgHandle { tx }),
            Ok(Err(message)) => {
                let mut guard = self.background.lock().unwrap_or_else(|e| e.into_inner());
                guard.remove(&(app_id.to_string(), user_id.to_string()));
                Err(crate::apps::runtime::RunError::new("E_RUNTIME", &message))
            }
            Err(_) => Err(crate::apps::runtime::RunError::new("E_RUNTIME", "后台脚本启动失败")),
        }
    }

    pub fn ws_open(
        self: &Arc<Self>,
        app_id: &str,
        user_id: &str,
        dev: bool,
        url: &str,
        headers: Vec<(String, String)>,
        reconnect: bool,
        reconnect_delay_ms: u64,
    ) -> Result<String, crate::apps::runtime::RunError> {
        if !(url.starts_with("ws://") || url.starts_with("wss://")) {
            return Err(crate::apps::runtime::RunError::new("E_PARAM", "只支持 ws/wss"));
        }
        let bg_tx = if dev {
            self.ensure_dev_background(app_id, user_id)?.tx
        } else {
            self.ensure_background(app_id, user_id)?.tx
        };
        let id = format!("ws-{}", uuid::Uuid::new_v4());
        let client = Arc::new(ExternalWsClient {
            id: id.clone(),
            app_id: app_id.to_string(),
            user_id: user_id.to_string(),
            dev,
            url: url.to_string(),
            headers,
            reconnect,
            reconnect_delay_ms: reconnect_delay_ms.clamp(500, 60_000),
            bg_tx,
            out_tx: Mutex::new(None),
            closed: AtomicBool::new(false),
            started: AtomicBool::new(false),
        });
        self.ws_clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.clone(), client);
        Ok(id)
    }

    pub fn ws_start(
        self: &Arc<Self>,
        app_id: &str,
        user_id: &str,
        id: &str,
    ) -> Result<(), crate::apps::runtime::RunError> {
        let client = self
            .ws_clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_PARAM", "WebSocket 不存在"))?;
        if client.app_id != app_id || client.user_id != user_id {
            return Err(crate::apps::runtime::RunError::new("E_PERM", "WebSocket 不属于当前应用"));
        }
        if client.started.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let handle = self
            .ws_runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_RUNTIME", "WebSocket 运行时不可用"))?;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<WsCommand>();
        *client.out_tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let hub = Arc::clone(self);
        handle.spawn(run_external_ws(hub, client, rx));
        Ok(())
    }

    pub fn ws_send(
        &self,
        app_id: &str,
        user_id: &str,
        id: &str,
        text: &str,
    ) -> Result<(), crate::apps::runtime::RunError> {
        if text.len() > 256 * 1024 {
            return Err(crate::apps::runtime::RunError::new("E_PARAM", "消息过长"));
        }
        let client = self
            .ws_clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_PARAM", "WebSocket 不存在"))?;
        if client.app_id != app_id || client.user_id != user_id {
            return Err(crate::apps::runtime::RunError::new("E_PERM", "WebSocket 不属于当前应用"));
        }
        if client.closed.load(Ordering::SeqCst) {
            return Err(crate::apps::runtime::RunError::new("E_STATE", "WebSocket 已关闭"));
        }
        let sender = client
            .out_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_STATE", "WebSocket 未启动"))?;
        sender
            .send(WsCommand::Send(text.to_string()))
            .map_err(|_| crate::apps::runtime::RunError::new("E_STATE", "WebSocket 已关闭"))
    }

    pub fn ws_close(&self, app_id: &str, user_id: &str, id: &str) -> Result<(), crate::apps::runtime::RunError> {
        let client = self
            .ws_clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .ok_or_else(|| crate::apps::runtime::RunError::new("E_PARAM", "WebSocket 不存在"))?;
        if client.app_id != app_id || client.user_id != user_id {
            return Err(crate::apps::runtime::RunError::new("E_PERM", "WebSocket 不属于当前应用"));
        }
        client.closed.store(true, Ordering::SeqCst);
        if let Some(tx) = client.out_tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(WsCommand::Close);
        }
        Ok(())
    }

    fn close_ws_for(&self, app_id: &str, user_id: &str, dev: bool) {
        let removed: Vec<Arc<ExternalWsClient>> = {
            let mut guard = self.ws_clients.lock().unwrap_or_else(|e| e.into_inner());
            let ids: Vec<String> = guard
                .iter()
                .filter(|(_, c)| c.app_id == app_id && c.user_id == user_id && c.dev == dev)
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter().filter_map(|id| guard.remove(&id)).collect()
        };
        for client in removed {
            client.closed.store(true, Ordering::SeqCst);
            if let Some(tx) = client.out_tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = tx.send(WsCommand::Close);
            }
        }
    }

    fn dispatch_ws_event(&self, client: &ExternalWsClient, kind: &str, mut data: Value) {
        if let Some(object) = data.as_object_mut() {
            object.insert("id".to_string(), json!(client.id));
        }
        let event = format!("ws:{}:{}", client.id, kind);
        let _ = client.bg_tx.send(BgCommand::Channel {
            event,
            from: "external-ws".to_string(),
            data,
        });
    }

    pub fn stop_background(&self, app_id: &str, user_id: &str) {
        self.close_ws_for(app_id, user_id, false);
        self.cancel_background_jobs(Some(app_id), Some(user_id));
        let mut guard = self.background.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = guard.remove(&(app_id.to_string(), user_id.to_string())) {
            let _ = handle.tx.send(BgCommand::Stop);
        }
    }

    pub fn stop_all_background_for(&self, app_id: &str) {
        let user_ids: Vec<String> = self
            .background
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .filter(|(app, _)| app == app_id)
            .map(|(_, user)| user.clone())
            .collect();
        for user_id in user_ids {
            self.close_ws_for(app_id, &user_id, false);
        }
        self.cancel_background_jobs(Some(app_id), None);
        let mut guard = self.background.lock().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<(String, String)> = guard.keys().filter(|(app, _)| app == app_id).cloned().collect();
        for key in keys {
            if let Some(handle) = guard.remove(&key) {
                let _ = handle.tx.send(BgCommand::Stop);
            }
        }
    }

    /// 生命周期：应用启用 / 下架时触发 start / stop。
    pub fn run_lifecycle(self: &Arc<Self>, app_id: &str, user_id: &str, which: &str) {
        let record = match registry::load(app_id) {
            Some(r) => r,
            None => return,
        };
        let lifecycle = match &record.manifest.lifecycle {
            Some(l) => l,
            None => return,
        };
        let method = if which == "start" { &lifecycle.start } else { &lifecycle.stop };
        if method.is_empty() {
            return;
        }
        let bindings = self.binding_paths(user_id, app_id);
        let exec = Arc::new(ExecCtx {
            app_id: app_id.to_string(),
            user_id: user_id.to_string(),
            hub: Arc::clone(self),
            dirs: bindings.into_iter().map(|(k, (_, p))| (k, p)).collect(),
            source: "lifecycle".to_string(),
            source_name: Some(which.to_string()),
            notify_allowed: record.manifest.permissions.notify,
            udp_allowed: record.manifest.permissions.udp,
            sqlite: Mutex::new(HashMap::new()),
            dev: false,
            imports: record.manifest.imports.clone(),
        });
        let started = Instant::now();
        let result = run_with_session(Arc::clone(&record.package), Arc::clone(&exec), &record.manifest.entry.script, method, json!({}), Duration::from_secs(15));
        let duration = started.elapsed().as_millis() as i64;
        match result {
            Ok(_) => self.log(app_id, user_id, "lifecycle", Some(which), "debug", &format!("生命周期 {} 完成", which), Some(duration), None),
            Err(e) => self.log(
                app_id,
                user_id,
                "lifecycle",
                Some(which),
                "error",
                &format!("生命周期 {} 失败：{}", which, e.message),
                Some(duration),
                Some(json!({ "stack": e.stack })),
            ),
        }
    }

    /// 启用/停用：写偏好 + 起停后台脚本。
    pub fn set_enabled(self: &Arc<Self>, user_id: &str, app_id: &str, enabled: bool) -> Result<(), String> {
        self.models.pref_model.set_enabled(user_id, app_id, enabled)?;
        if enabled {
            self.run_lifecycle(app_id, user_id, "start");
            if registry::load(app_id).and_then(|r| r.manifest.background).is_some() {
                let _ = self.ensure_background(app_id, user_id);
            }
        } else {
            self.run_lifecycle(app_id, user_id, "stop");
            self.stop_background(app_id, user_id);
        }
        Ok(())
    }

    pub fn start_enabled_apps(self: &Arc<Self>) {
        let users: Vec<String> = match self.models.pool.get() {
            Ok(conn) => {
                let mut stmt = match conn.prepare("SELECT id FROM users") {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let collected = match stmt.query_map([], |row| row.get::<_, String>(0)) {
                    Ok(rows) => {
                        let list: Vec<String> = rows.filter_map(|r| r.ok()).collect();
                        list
                    }
                    Err(_) => return,
                };
                collected
            }
            Err(_) => return,
        };
        for user_id in users {
            let prefs = match self.models.pref_model.list(&user_id) {
                Ok(p) => p,
                Err(_) => continue,
            };
            for pref in prefs {
                if !pref.enabled || !self.is_active(&pref.app_id) {
                    continue;
                }
                self.run_lifecycle(&pref.app_id, &user_id, "start");
                if registry::load(&pref.app_id).and_then(|r| r.manifest.background).is_some() {
                    let _ = self.ensure_background(&pref.app_id, &user_id);
                }
            }
        }
    }

    /// 定时任务扫描：每秒一次，匹配上就起一个执行单元。
    pub fn tick_timers(self: Arc<Self>, now: chrono::DateTime<chrono::Local>) {        let users: Vec<String> = match self.models.pool.get() {
            Ok(conn) => {
                let mut stmt = match conn.prepare("SELECT id FROM users") {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let collected = match stmt.query_map([], |row| row.get::<_, String>(0)) {
                    Ok(rows) => {
                        let list: Vec<String> = rows.filter_map(|r| r.ok()).collect();
                        list
                    }
                    Err(_) => return,
                };
                collected
            }
            Err(_) => return,
        };

        let records: HashMap<String, registry::AppRecord> = registry::scan()
            .into_iter()
            .map(|r| (r.app_id.clone(), r))
            .collect();

        for user_id in users {
            let prefs = match self.models.pref_model.list(&user_id) {
                Ok(p) => p,
                Err(_) => continue,
            };
            for pref in prefs {
                if !pref.enabled || self.status_of(&pref.app_id) != "active" {
                    continue;
                }
                let record = match records.get(&pref.app_id) {
                    Some(r) => r,
                    None => continue,
                };
                for timer in &record.manifest.timers {
                    let cron = match Cron::parse(&timer.schedule) {
                        Some(c) => c,
                        None => continue,
                    };
                    if !cron.matches(&now) {
                        continue;
                    }
                    let key = format!("{}:{}:{}", pref.app_id, user_id, timer.name);
                    {
                        let mut guard = self.running_timers.lock().unwrap_or_else(|e| e.into_inner());
                        if !guard.insert(key.clone()) {
                            continue;
                        }
                    }
                    let hub = Arc::clone(&self);
                    let app_id = pref.app_id.clone();
                    let user = user_id.clone();
                    let script = timer.script.clone();
                    let method = timer.method.clone();
                    let timer_name = timer.name.clone();
                    let package = Arc::clone(&record.package);
                    let notify_allowed = record.manifest.permissions.notify;
                    let udp_allowed = record.manifest.permissions.udp;
                    let imports = record.manifest.imports.clone();
                    std::thread::spawn(move || {
                        let bindings = hub.binding_paths(&user, &app_id);
                        let exec = Arc::new(ExecCtx {
                            app_id: app_id.clone(),
                            user_id: user.clone(),
                            hub: Arc::clone(&hub),
                            dirs: bindings.into_iter().map(|(k, (_, p))| (k, p)).collect(),
                            source: "timer".to_string(),
                            source_name: Some(timer_name.clone()),
                            notify_allowed,
                            udp_allowed,
                            sqlite: Mutex::new(HashMap::new()),
                            dev: false,
                            imports: imports.clone(),
                        });
                        let started = Instant::now();
                        let result = run_with_session(Arc::clone(&package), exec, &script, &method, json!({}), Duration::from_secs(60));
                        let duration = started.elapsed().as_millis() as i64;
                        match result {
                            Ok(_) => hub.log(&app_id, &user, "timer", Some(&timer_name), "debug", &format!("定时任务 {} 完成", timer_name), Some(duration), None),
                            Err(e) => hub.log(
                                &app_id,
                                &user,
                                "timer",
                                Some(&timer_name),
                                "error",
                                &format!("定时任务 {} 失败：{}", timer_name, e.message),
                                Some(duration),
                                Some(json!({ "stack": e.stack })),
                            ),
                        }
                        let mut guard = hub.running_timers.lock().unwrap_or_else(|e| e.into_inner());
                        guard.remove(&format!("{}:{}:{}", app_id, user, timer_name));
                    });
                }
            }
        }
    }

    pub fn start_dev_runtimes(self: Arc<Self>) {
        let sessions = match self.models.dev_session_model.list() {
            Ok(s) => s,
            Err(_) => return,
        };
        for session in sessions {
            if !session.running || !self.models.dev_session_model.is_available(&session.app_id).unwrap_or(false) {
                continue;
            }
            let package = match crate::handlers::apps::dev_package(&session.app_id, &session.target) {
                Ok(p) => p,
                Err(_) => continue,
            };
            let bindings = match crate::handlers::apps::ensure_dev_dirs(&session.app_id, &package.record.manifest.dirs) {
                Ok(dirs) => dirs,
                Err(_) => continue,
            };
            self.start_dev_runtime(
                &session.app_id,
                &session.owner_user_id,
                package.record.dir.clone(),
                package.record.manifest.clone(),
                bindings,
            );
        }
    }

    pub fn tick_dev_timers(self: Arc<Self>, now: chrono::DateTime<chrono::Local>) {
        let sessions = match self.models.dev_session_model.list() {
            Ok(s) => s,
            Err(_) => return,
        };
        for session in sessions {
            if !session.running || !self.models.dev_session_model.is_available(&session.app_id).unwrap_or(false) {
                continue;
            }
            let package = match crate::handlers::apps::dev_package(&session.app_id, &session.target) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if package.record.manifest.timers.is_empty() {
                continue;
            }
            let bindings = match crate::handlers::apps::ensure_dev_dirs(&session.app_id, &package.record.manifest.dirs) {
                Ok(dirs) => dirs,
                Err(_) => continue,
            };
            if !self.has_dev_runtime(&session.app_id, &session.owner_user_id) {
                self.start_dev_runtime(
                    &session.app_id,
                    &session.owner_user_id,
                    package.record.dir.clone(),
                    package.record.manifest.clone(),
                    bindings.clone(),
                );
            }
            for timer in &package.record.manifest.timers {
                let cron = match Cron::parse(&timer.schedule) {
                    Some(c) => c,
                    None => continue,
                };
                if !cron.matches(&now) {
                    continue;
                }
                let key = format!("dev:{}:{}:{}", session.app_id, session.owner_user_id, timer.name);
                {
                    let mut guard = self.running_timers.lock().unwrap_or_else(|e| e.into_inner());
                    if !guard.insert(key.clone()) {
                        continue;
                    }
                }
                let hub = Arc::clone(&self);
                let app_id = session.app_id.clone();
                let user = session.owner_user_id.clone();
                let script = timer.script.clone();
                let method = timer.method.clone();
                let timer_name = timer.name.clone();
                let package_ref = Arc::clone(&package.record.package);
                let notify_allowed = package.record.manifest.permissions.notify;
                let udp_allowed = package.record.manifest.permissions.udp;
                let imports = package.record.manifest.imports.clone();
                let timer_bindings = bindings.clone();
                std::thread::spawn(move || {
                    let exec = Arc::new(ExecCtx {
                        app_id: app_id.clone(),
                        user_id: user.clone(),
                        hub: Arc::clone(&hub),
                        dirs: timer_bindings,
                        source: "timer".to_string(),
                        source_name: Some(timer_name.clone()),
                        notify_allowed,
                        udp_allowed,
                        sqlite: Mutex::new(HashMap::new()),
                        dev: true,
                        imports,
                    });
                    let started = Instant::now();
                    let result = run_with_session(Arc::clone(&package_ref), exec, &script, &method, json!({}), Duration::from_secs(60));
                    let duration = started.elapsed().as_millis() as i64;
                    match result {
                        Ok(_) => hub.log_with_dev(&app_id, &user, "timer", Some(&timer_name), "debug", &format!("定时任务 {} 完成", timer_name), Some(duration), None, true),
                        Err(e) => hub.log_with_dev(
                            &app_id,
                            &user,
                            "timer",
                            Some(&timer_name),
                            "error",
                            &format!("定时任务 {} 失败：{}", timer_name, e.message),
                            Some(duration),
                            Some(json!({ "stack": e.stack })),
                            true,
                        ),
                    }
                    let mut guard = hub.running_timers.lock().unwrap_or_else(|e| e.into_inner());
                    guard.remove(&format!("dev:{}:{}:{}", app_id, user, timer_name));
                });
            }
        }
    }
}

fn build_ws_request(client: &ExternalWsClient) -> Result<tokio_tungstenite::tungstenite::http::Request<()>, String> {
    let mut request = client
        .url
        .as_str()
        .into_client_request()
        .map_err(|e| e.to_string())?;
    for (name, value) in &client.headers {
        let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|e| e.to_string())?;
        let header_value = HeaderValue::from_str(value).map_err(|e| e.to_string())?;
        request.headers_mut().insert(header_name, header_value);
    }
    Ok(request)
}

async fn run_external_ws(
    hub: Arc<AppHub>,
    client: Arc<ExternalWsClient>,
    mut rx: UnboundedReceiver<WsCommand>,
) {
    let mut attempt: u32 = 0;
    loop {
        if client.closed.load(Ordering::SeqCst) {
            break;
        }
        attempt = attempt.saturating_add(1);
        hub.dispatch_ws_event(&client, "connecting", json!({ "attempt": attempt }));
        let request = match build_ws_request(&client) {
            Ok(request) => request,
            Err(error) => {
                hub.dispatch_ws_event(&client, "error", json!({ "attempt": attempt, "error": error }));
                hub.dispatch_ws_event(&client, "close", json!({ "attempt": attempt, "code": 1006, "error": error }));
                break;
            }
        };
        let connection = match tokio::time::timeout(Duration::from_secs(15), connect_async(request)).await {
            Ok(Ok((socket, _))) => Ok((socket, ())),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Err("连接超时".to_string()),
        };
        match connection {
            Ok((socket, _)) => {
                attempt = 0;
                hub.dispatch_ws_event(&client, "open", json!({ "attempt": 0 }));
                let (mut sink, mut stream) = socket.split();
                let mut close_event = json!({ "attempt": 0, "code": 1006 });
                loop {
                    tokio::select! {
                        command = rx.recv() => {
                            match command {
                                Some(WsCommand::Send(text)) => {
                                    if let Err(error) = sink.send(Message::Text(text.into())).await {
                                        close_event = json!({ "attempt": attempt, "code": 1006, "error": error.to_string() });
                                        hub.dispatch_ws_event(&client, "error", close_event.clone());
                                        break;
                                    }
                                }
                                Some(WsCommand::Close) | None => {
                                    let _ = sink.close().await;
                                    client.closed.store(true, Ordering::SeqCst);
                                    close_event = json!({ "attempt": attempt, "code": 1000, "reason": "closed by app" });
                                    break;
                                }
                            }
                        }
                        incoming = stream.next() => {
                            match incoming {
                                Some(Ok(Message::Text(text))) => {
                                    let text = text.to_string();
                                    if text.len() <= 256 * 1024 {
                                        hub.dispatch_ws_event(&client, "message", json!({ "text": text, "binary": false }));
                                    }
                                }
                                Some(Ok(Message::Binary(bytes))) => {
                                    if bytes.len() <= 256 * 1024 {
                                        let text = String::from_utf8_lossy(&bytes).to_string();
                                        hub.dispatch_ws_event(&client, "message", json!({ "text": text, "binary": true }));
                                    }
                                }
                                Some(Ok(Message::Ping(payload))) => {
                                    let _ = sink.send(Message::Pong(payload)).await;
                                }
                                Some(Ok(Message::Pong(_))) | Some(Ok(Message::Frame(_))) => {}
                                Some(Ok(Message::Close(frame))) => {
                                    let (code, reason) = match frame {
                                        Some(frame) => (u16::from(frame.code), frame.reason.to_string()),
                                        None => (1000, String::new()),
                                    };
                                    close_event = json!({ "attempt": attempt, "code": code, "reason": reason });
                                    break;
                                }
                                Some(Err(error)) => {
                                    close_event = json!({ "attempt": attempt, "code": 1006, "error": error.to_string() });
                                    hub.dispatch_ws_event(&client, "error", close_event.clone());
                                    break;
                                }
                                None => break,
                            }
                        }
                    }
                }
                hub.dispatch_ws_event(&client, "close", close_event);
            }
            Err(message) => {
                hub.dispatch_ws_event(&client, "error", json!({ "attempt": attempt, "error": message }));
                hub.dispatch_ws_event(&client, "close", json!({ "attempt": attempt, "code": 1006, "error": message }));
            }
        }
        if client.closed.load(Ordering::SeqCst) || !client.reconnect {
            break;
        }
        tokio::time::sleep(Duration::from_millis(client.reconnect_delay_ms)).await;
    }
    let mut guard = hub.ws_clients.lock().unwrap_or_else(|e| e.into_inner());
    if guard.get(&client.id).map(|c| Arc::ptr_eq(c, &client)).unwrap_or(false) {
        guard.remove(&client.id);
    }
}
