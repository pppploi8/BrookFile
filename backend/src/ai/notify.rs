use crate::ai::qq::{self, QqCredentials};
use crate::ai::{mail::MailConfig, AiModels};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub const RECENT_LIMIT: usize = 10;
pub const RATE_LIMIT_PER_MINUTE: usize = 10;
static GLOBAL: OnceLock<Arc<NotifyService>> = OnceLock::new();

#[derive(Clone, Serialize)]
pub struct PushRecord {
    pub id: u64,
    pub time: String,
    pub channel: String,
    pub status: String,
}

#[derive(Clone)]
pub struct PushRecordHandle {
    recent: Arc<Mutex<HashMap<String, VecDeque<PushRecord>>>>,
    user_id: String,
    id: u64,
}

impl PushRecordHandle {
    pub fn finish(&self, ok: bool) {
        Self::set_status(&self.recent, &self.user_id, self.id, if ok { "success" } else { "failed" });
    }

    fn set_status(
        recent: &Arc<Mutex<HashMap<String, VecDeque<PushRecord>>>>,
        user_id: &str,
        id: u64,
        status: &str,
    ) {
        let mut guard = recent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(items) = guard.get_mut(user_id) {
            if let Some(item) = items.iter_mut().find(|r| r.id == id) {
                item.status = status.to_string();
            }
        }
    }
}

#[derive(Clone)]
pub struct NoticeEvent {
    pub user_id: String,
    pub payload: serde_json::Value,
}

pub struct NotifyService {
    models: Arc<AiModels>,
    recent: Arc<Mutex<HashMap<String, VecDeque<PushRecord>>>>,
    record_seq: AtomicU64,
    rates: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
    events: broadcast::Sender<NoticeEvent>,
}

pub struct NotifyInput<'a> {
    pub user_id: &'a str,
    pub source_kind: &'a str,
    pub source_id: Option<&'a str>,
    pub source_name: &'a str,
    pub level: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub link: Option<&'a str>,
}

impl NotifyService {
    pub fn new(models: Arc<AiModels>) -> Self {
        let (events, _) = broadcast::channel(256);
        NotifyService {
            models,
            recent: Arc::new(Mutex::new(HashMap::new())),
            record_seq: AtomicU64::new(1),
            rates: Arc::new(Mutex::new(HashMap::new())),
            events,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NoticeEvent> {
        self.events.subscribe()
    }

    pub fn install_global(service: &Arc<NotifyService>) {
        let _ = GLOBAL.set(Arc::clone(service));
    }

    pub fn push(&self, input: NotifyInput<'_>) -> Result<String, String> {
        if input.source_kind != "system" {
            let key = format!(
                "{}:{}:{}:{}",
                input.user_id,
                input.source_kind,
                input.source_id.unwrap_or(""),
                input.source_name
            );
            let mut guard = self.rates.lock().unwrap_or_else(|e| e.into_inner());
            let bucket = guard.entry(key).or_insert_with(VecDeque::new);
            let now = Instant::now();
            while let Some(front) = bucket.front() {
                if now.duration_since(*front) > Duration::from_secs(60) {
                    bucket.pop_front();
                } else {
                    break;
                }
            }
            if bucket.len() >= RATE_LIMIT_PER_MINUTE {
                return Err("NOTIFY_RATE_LIMITED".to_string());
            }
            bucket.push_back(now);
        }
        let id = self.models.notice_model.insert(
            input.user_id,
            input.source_kind,
            input.source_id,
            input.source_name,
            input.level,
            input.title,
            input.body,
            input.link,
        )?;
        let now = chrono::Local::now();
        let _ = self.events.send(NoticeEvent {
            user_id: input.user_id.to_string(),
            payload: serde_json::json!({
                "id": id,
                "client": input.source_name,
                "sourceKind": input.source_kind,
                "title": input.title,
                "body": input.body,
                "level": input.level,
                "link": input.link,
                "time": format!("今天 {}", now.format("%H:%M")),
                "read": false,
            }),
        });
        self.deliver_external(input.user_id, input.title, input.body);
        Ok(id)
    }

    pub fn begin_record(&self, user_id: &str, channel: &str) -> PushRecordHandle {
        let id = self.record_seq.fetch_add(1, Ordering::Relaxed);
        {
            let mut guard = self.recent.lock().unwrap_or_else(|e| e.into_inner());
            let items = guard.entry(user_id.to_string()).or_insert_with(VecDeque::new);
            items.push_front(PushRecord {
                id,
                time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                channel: channel.to_string(),
                status: "sending".to_string(),
            });
            while items.len() > RECENT_LIMIT {
                items.pop_back();
            }
        }
        PushRecordHandle {
            recent: Arc::clone(&self.recent),
            user_id: user_id.to_string(),
            id,
        }
    }

    pub fn history(&self, user_id: &str) -> Vec<PushRecord> {
        let guard = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .get(user_id)
            .map(|items| items.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn mail_config(&self) -> MailConfig {
        MailConfig::load(&self.models.sys_config)
    }

    /// 站内消息落库后按当前启用渠道异步补发到外部渠道；失败只更新渠道状态，不影响调用方。
    fn deliver_external(&self, user_id: &str, title: &str, body: &str) {
        let settings = match self.models.user_model.get_push_settings(user_id) {
            Ok(v) => v,
            Err(_) => return,
        };
        match settings.active_channel.as_str() {
            "mail" => {
                let address = match settings.mail_address {
                    Some(a) if !a.trim().is_empty() => a,
                    _ => return,
                };
                let config = self.mail_config();
                if !config.is_configured() {
                    return;
                }
                let handle = self.begin_record(user_id, "mail");
                let subject = title.to_string();
                let body = body.to_string();
                std::thread::spawn(move || {
                    let ok = config.send(&address, &subject, &body).is_ok();
                    handle.finish(ok);
                });
            }
            "qq" => {
                let app_id = match settings.qq_app_id {
                    Some(v) if !v.trim().is_empty() => v,
                    _ => return,
                };
                let app_secret = match settings.qq_app_secret {
                    Some(v) if !v.trim().is_empty() => v,
                    _ => return,
                };
                let push_id = match settings.qq_push_id {
                    Some(v) if !v.trim().is_empty() => v,
                    _ => return,
                };
                let handle = self.begin_record(user_id, "qq");
                let content = format!("{}\n{}", title, body);
                let creds = QqCredentials { app_id, app_secret };
                std::thread::spawn(move || {
                    let ok = qq::send_message_blocking(&creds, &push_id, &content);
                    handle.finish(ok);
                });
            }
            _ => {}
        }
    }

    pub fn test_mail(&self, config: &MailConfig) -> Result<(), String> {
        config.test_connection()
    }

    pub fn send_test_mail(&self, user_id: &str, config: &MailConfig, to: &str) -> Result<(), String> {
        let handle = self.begin_record(user_id, "mail");
        if !config.is_configured() {
            handle.finish(false);
            return Err("MAIL_NOT_CONFIGURED".to_string());
        }
        let subject = "网盘通知测试";
        let body = "这是一封来自 BrookFile 的测试邮件，收到即表示邮件通道可用。";
        let result = config.send(to, subject, body);
        let ok = result.is_ok();
        handle.finish(ok);
        if ok {
            Ok(())
        } else {
            Err(result.err().unwrap_or_else(|| "MAIL_SEND_FAILED".to_string()))
        }
    }
}

/// 备份任务结束后的系统通知：失败为异常，完成但有失败文件为警告；取消不发送。
pub fn backup_finished(
    user_id: &str,
    rule_id: &str,
    rule_name: &str,
    failed: bool,
    fail_count: u64,
    reason: Option<&str>,
) {
    let service = match GLOBAL.get() {
        Some(service) => service,
        None => return,
    };
    let (level, title, body) = if failed {
        (
            "error",
            "备份任务失败".to_string(),
            format!(
                "备份规则「{}」执行失败。{}",
                rule_name,
                reason.unwrap_or("未提供失败原因")
            ),
        )
    } else if fail_count > 0 {
        (
            "warn",
            "备份完成但有文件失败".to_string(),
            format!("备份规则「{}」已完成，但有 {} 个文件上传失败。", rule_name, fail_count),
        )
    } else {
        return;
    };
    let link = format!("/profile?tab=backup&logs={}", rule_id);
    let _ = service.push(NotifyInput {
        user_id,
        source_kind: "system",
        source_id: Some("backup"),
        source_name: "备份",
        level,
        title: &title,
        body: &body,
        link: Some(&link),
    });
}