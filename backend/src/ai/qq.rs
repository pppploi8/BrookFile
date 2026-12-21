use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

#[derive(Clone, Debug)]
pub struct QqCredentials {
    pub app_id: String,
    pub app_secret: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PendingQqState {
    Waiting,
    Bound,
    Disconnected,
}

impl PendingQqState {
    pub fn as_str(&self) -> &'static str {
        match self {
            PendingQqState::Waiting => "waiting",
            PendingQqState::Bound => "bound",
            PendingQqState::Disconnected => "disconnected",
        }
    }
}

pub struct PendingQqStatus {
    pub state: PendingQqState,
    pub push_id: Option<String>,
}

pub struct PendingBound {
    pub app_id: String,
    pub app_secret: String,
    pub push_id: String,
}

struct PendingSession {
    client_token: String,
    app_id: String,
    app_secret: String,
    state: PendingQqState,
    push_id: Option<String>,
    created_at: Instant,
    task: Option<JoinHandle<()>>,
}

type WsSink = SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, Message>;
type WsStream = SplitStream<WebSocketStream<MaybeTlsStream<TcpStream>>>;

const TOKEN_URL: &str = "https://bots.qq.com/app/getAppAccessToken";
const API_BASE: &str = "https://api.sgroup.qq.com";
const GATEWAY_URL: &str = "https://api.sgroup.qq.com/gateway";
const C2C_INTENTS: u64 = 1 << 25;

fn token_url() -> String {
    std::env::var("BROOKFILE_QQ_TOKEN_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| TOKEN_URL.to_string())
}

fn gateway_url() -> String {
    std::env::var("BROOKFILE_QQ_GATEWAY_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| GATEWAY_URL.to_string())
}

fn api_base() -> String {
    std::env::var("BROOKFILE_QQ_API_BASE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.trim_end_matches('/').to_string())
        .unwrap_or_else(|| API_BASE.to_string())
}
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const WAITING_TTL: Duration = Duration::from_secs(30 * 60);
const BIND_SUCCESS_TEXT: &str = "绑定成功，请回到 BrookFile 页面查看推送 ID 并保存";

pub struct QqService {
    client: Client,
    sessions: Arc<Mutex<HashMap<String, PendingSession>>>,
}

impl QqService {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .unwrap_or_else(|_| Client::new());
        QqService {
            client,
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn cancel_pending(&self, user_id: &str) {
        let removed = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(user_id)
        };
        if let Some(session) = removed {
            if let Some(task) = session.task {
                task.abort();
            }
        }
    }

    pub fn cleanup_expired(&self) {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let expired_ids: Vec<String> = guard
            .iter()
            .filter(|(_, s)| s.state == PendingQqState::Waiting && now.duration_since(s.created_at) > WAITING_TTL)
            .map(|(k, _)| k.clone())
            .collect();
        for user_id in expired_ids {
            if let Some(session) = guard.remove(&user_id) {
                if let Some(task) = session.task {
                    task.abort();
                }
            }
        }
    }

    pub fn pending_status(&self, user_id: &str, client_token: &str) -> Option<PendingQqStatus> {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let expired = {
            let session = guard.get(user_id)?;
            if session.client_token != client_token {
                return None;
            }
            session.state == PendingQqState::Waiting && session.created_at.elapsed() > WAITING_TTL
        };
        if expired {
            if let Some(session) = guard.remove(user_id) {
                if let Some(task) = session.task {
                    task.abort();
                }
            }
            return Some(PendingQqStatus {
                state: PendingQqState::Disconnected,
                push_id: None,
            });
        }
        let session = guard.get(user_id)?;
        if session.client_token != client_token {
            return None;
        }
        Some(PendingQqStatus {
            state: session.state,
            push_id: session.push_id.clone(),
        })
    }

    pub fn pending_bound(&self, user_id: &str, client_token: &str) -> Option<PendingBound> {
        let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let session = guard.get(user_id)?;
        if session.client_token != client_token || session.state != PendingQqState::Bound {
            return None;
        }
        let push_id = session.push_id.clone()?;
        Some(PendingBound {
            app_id: session.app_id.clone(),
            app_secret: session.app_secret.clone(),
            push_id,
        })
    }

    pub async fn test_connection(
        self: &Arc<Self>,
        user_id: &str,
        client_token: &str,
        creds: QqCredentials,
    ) -> Result<(), &'static str> {
        self.cancel_pending(user_id);
        let access_token = match fetch_access_token(&self.client, &creds).await {
            Ok(token) => token,
            Err(err) => return Err(err),
        };
        let gateway_url = match fetch_gateway_url(&self.client, &access_token).await {
            Ok(url) => url,
            Err(err) => return Err(err),
        };
        if !(gateway_url.starts_with("wss://") || gateway_url.starts_with("ws://")) {
            return Err("QQ_CONNECT_FAILED");
        }

        let socket = match tokio::time::timeout(CONNECT_TIMEOUT, connect_async(gateway_url.as_str())).await {
            Ok(Ok((socket, _))) => socket,
            _ => return Err("QQ_CONNECT_FAILED"),
        };
        let (mut sink, mut stream) = socket.split();

        let mut heartbeat_ms: u64 = 30_000;
        let mut identified = false;
        let deadline = tokio::time::Instant::now() + CONNECT_TIMEOUT;
        let ready = loop {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                break false;
            }
            let remaining = deadline - now;
            let next = match tokio::time::timeout(remaining, stream.next()).await {
                Ok(Some(Ok(message))) => message,
                _ => break false,
            };
            let text = match next {
                Message::Text(text) => text.to_string(),
                Message::Ping(payload) => {
                    let _ = sink.send(Message::Pong(payload)).await;
                    continue;
                }
                Message::Close(_) => break false,
                _ => continue,
            };
            let payload: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let op = payload.get("op").and_then(|v| v.as_u64()).unwrap_or(0);
            match op {
                10 => {
                    if let Some(interval) = payload
                        .get("d")
                        .and_then(|d| d.get("heartbeat_interval"))
                        .and_then(|v| v.as_u64())
                        .filter(|v| *v > 0)
                    {
                        heartbeat_ms = interval;
                    }
                    let identify = json!({
                        "op": 2,
                        "d": {
                            "token": format!("QQBot {}", access_token),
                            "intents": C2C_INTENTS,
                            "shard": [0, 1]
                        }
                    });
                    if sink.send(Message::Text(identify.to_string().into())).await.is_err() {
                        break false;
                    }
                    identified = true;
                }
                0 => {
                    let event_type = payload.get("t").and_then(|v| v.as_str()).unwrap_or("");
                    if event_type == "READY" {
                        break identified;
                    }
                }
                7 | 9 => break false,
                _ => {}
            }
        };
        if !ready {
            return Err("QQ_CONNECT_FAILED");
        }

        {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                user_id.to_string(),
                PendingSession {
                    client_token: client_token.to_string(),
                    app_id: creds.app_id.clone(),
                    app_secret: creds.app_secret.clone(),
                    state: PendingQqState::Waiting,
                    push_id: None,
                    created_at: Instant::now(),
                    task: None,
                },
            );
        }

        let sessions = Arc::clone(&self.sessions);
        let client = self.client.clone();
        let owned_user_id = user_id.to_string();
        let owned_token = client_token.to_string();
        let reply_token = access_token.clone();
        let task = tokio::spawn(async move {
            run_session(
                &sessions,
                &client,
                &owned_user_id,
                &owned_token,
                &reply_token,
                heartbeat_ms,
                sink,
                stream,
            )
            .await;
        });
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = guard.get_mut(user_id) {
            if session.client_token == client_token {
                session.task = Some(task);
            } else {
                task.abort();
            }
        } else {
            task.abort();
        }
        Ok(())
    }

    pub async fn send_text(&self, creds: &QqCredentials, openid: &str, content: &str) -> bool {
        let access_token = match fetch_access_token(&self.client, creds).await {
            Ok(token) => token,
            Err(_) => return false,
        };
        send_proactive_with_client(&self.client, &access_token, openid, content).await
    }
}

async fn fetch_access_token(client: &Client, creds: &QqCredentials) -> Result<String, &'static str> {
    let response = client
        .post(token_url())
        .json(&json!({
            "appId": creds.app_id.trim(),
            "clientSecret": creds.app_secret,
        }))
        .send()
        .await
        .map_err(|_| "QQ_CONNECT_FAILED")?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if let Some(token) = body
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|v| !v.trim().is_empty())
    {
        return Ok(token.to_string());
    }
    if status.is_server_error() || status.as_u16() == 429 {
        return Err("QQ_CONNECT_FAILED");
    }
    if body.get("code").is_some() || body.get("message").is_some() {
        return Err("QQ_CREDENTIALS_INVALID");
    }
    if status.is_success() {
        return Err("QQ_CREDENTIALS_INVALID");
    }
    Err("QQ_CONNECT_FAILED")
}

async fn fetch_gateway_url(client: &Client, access_token: &str) -> Result<String, &'static str> {
    let response = client
        .get(gateway_url())
        .header("Authorization", format!("QQBot {}", access_token))
        .send()
        .await
        .map_err(|_| "QQ_CONNECT_FAILED")?;
    if !response.status().is_success() {
        return Err("QQ_CONNECT_FAILED");
    }
    let body: Value = response.json().await.map_err(|_| "QQ_CONNECT_FAILED")?;
    let url = body
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if url.is_empty() {
        return Err("QQ_CONNECT_FAILED");
    }
    Ok(url)
}

async fn send_proactive_with_client(
    client: &Client,
    access_token: &str,
    openid: &str,
    content: &str,
) -> bool {
    let url = format!("{}/v2/users/{}/messages", api_base(), openid);
    let response = match client
        .post(&url)
        .header("Authorization", format!("QQBot {}", access_token))
        .json(&json!({
            "content": content,
            "msg_type": 0
        }))
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(_) => return false,
    };
    if !response.status().is_success() {
        return false;
    }
    true
}

pub fn send_message_blocking(creds: &QqCredentials, openid: &str, content: &str) -> bool {
    let client = match reqwest::blocking::Client::builder().timeout(HTTP_TIMEOUT).build() {
        Ok(c) => c,
        Err(_) => return false,
    };
    let response = match client
        .post(token_url())
        .json(&json!({
            "appId": creds.app_id.trim(),
            "clientSecret": creds.app_secret,
        }))
        .send()
    {
        Ok(resp) => resp,
        Err(_) => return false,
    };
    if !response.status().is_success() {
        return false;
    }
    let body: Value = match response.json() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let access_token = match body
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|v| !v.trim().is_empty())
    {
        Some(token) => token.to_string(),
        None => return false,
    };
    let url = format!("{}/v2/users/{}/messages", api_base(), openid);
    let sent = match client
        .post(&url)
        .header("Authorization", format!("QQBot {}", access_token))
        .json(&json!({
            "content": content,
            "msg_type": 0
        }))
        .send()
    {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    };
    sent
}

async fn run_session(
    sessions: &Arc<Mutex<HashMap<String, PendingSession>>>,
    client: &Client,
    user_id: &str,
    client_token: &str,
    access_token: &str,
    heartbeat_ms: u64,
    mut sink: WsSink,
    mut stream: WsStream,
) {
    let interval_ms = if heartbeat_ms == 0 { 30_000 } else { heartbeat_ms };
    let mut heartbeat = tokio::time::interval(Duration::from_millis(interval_ms));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await;
    let mut awaiting_ack = false;
    let mut last_seq: Option<u64> = None;
    let mut bound = false;

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if awaiting_ack {
                    break;
                }
                awaiting_ack = true;
                let payload = json!({ "op": 1, "d": last_seq });
                if sink.send(Message::Text(payload.to_string().into())).await.is_err() {
                    break;
                }
            }
            incoming = stream.next() => {
                let message = match incoming {
                    Some(Ok(message)) => message,
                    _ => break,
                };
                match message {
                    Message::Text(text) => {
                        let payload: Value = match serde_json::from_str(&text.to_string()) {
                            Ok(v) => v,
                            Err(_) => continue,
                        };
                        if let Some(seq) = payload.get("s").and_then(|v| v.as_u64()) {
                            last_seq = Some(seq);
                        }
                        let op = payload.get("op").and_then(|v| v.as_u64()).unwrap_or(0);
                        match op {
                            11 => {
                                awaiting_ack = false;
                            }
                            1 => {
                                let payload = json!({ "op": 1, "d": last_seq });
                                if sink.send(Message::Text(payload.to_string().into())).await.is_err() {
                                    break;
                                }
                                awaiting_ack = true;
                            }
                            7 | 9 => break,
                            0 => {
                                let event_type = payload.get("t").and_then(|v| v.as_str()).unwrap_or("");
                                if event_type != "C2C_MESSAGE_CREATE" {
                                    continue;
                                }
                                let data = payload.get("d").cloned().unwrap_or(Value::Null);
                                let openid = data
                                    .get("author")
                                    .and_then(|a| a.get("user_openid"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_string();
                                let msg_id = data
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_string();
                                if openid.is_empty() {
                                    continue;
                                }
                                let accepted = {
                                    let mut guard = sessions.lock().unwrap_or_else(|e| e.into_inner());
                                    match guard.get_mut(user_id) {
                                        Some(session)
                                            if session.client_token == client_token
                                                && session.state == PendingQqState::Waiting =>
                                        {
                                            session.state = PendingQqState::Bound;
                                            session.push_id = Some(openid.clone());
                                            true
                                        }
                                        _ => false,
                                    }
                                };
                                if !accepted {
                                    continue;
                                }
                                bound = true;
                                send_bind_reply(client, access_token, &openid, &msg_id).await;
                                break;
                            }
                            _ => {}
                        }
                    }
                    Message::Ping(payload) => {
                        let _ = sink.send(Message::Pong(payload)).await;
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }

    let _ = sink.close().await;
    if !bound {
        let mut guard = sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = guard.get_mut(user_id) {
            if session.client_token == client_token && session.state == PendingQqState::Waiting {
                session.state = PendingQqState::Disconnected;
            }
        }
    }
}

async fn send_bind_reply(client: &Client, access_token: &str, openid: &str, msg_id: &str) {
    let url = format!("{}/v2/users/{}/messages", api_base(), openid);
    let mut body = json!({
        "content": BIND_SUCCESS_TEXT,
        "msg_type": 0,
        "msg_seq": 1
    });
    if !msg_id.is_empty() {
        if let Some(obj) = body.as_object_mut() {
            obj.insert("msg_id".to_string(), Value::String(msg_id.to_string()));
        }
    }
    let _ = client
        .post(&url)
        .header("Authorization", format!("QQBot {}", access_token))
        .json(&body)
        .timeout(Duration::from_secs(8))
        .send()
        .await;
}