use crate::ai::{mail::MailConfig, AiModels};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub const RECENT_LIMIT: usize = 10;
pub const RATE_LIMIT_PER_MINUTE: usize = 10;
static GLOBAL: OnceLock<Arc<NotifyService>> = OnceLock::new();

#[derive(Clone, Serialize)]
pub struct MailSendRecord {
    pub time: String,
    pub subject: String,
    pub status: String,
}

#[derive(Clone)]
pub struct NoticeEvent {
    pub user_id: String,
    pub payload: serde_json::Value,
}

pub struct NotifyService {
    models: Arc<AiModels>,
    recent: Arc<Mutex<VecDeque<MailSendRecord>>>,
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

fn new_record(subject: &str, status: &str) -> MailSendRecord {
    MailSendRecord {
        time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        subject: subject.to_string(),
        status: status.to_string(),
    }
}

impl NotifyService {
    pub fn new(models: Arc<AiModels>) -> Self {
        let (events, _) = broadcast::channel(256);
        NotifyService {
            models,
            recent: Arc::new(Mutex::new(VecDeque::new())),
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
        self.deliver_mail(input.user_id, input.title, input.body);
        Ok(id)
    }

    fn record_pending(&self, subject: &str) -> Arc<Mutex<VecDeque<MailSendRecord>>> {
        {
            let mut guard = self.recent.lock().unwrap_or_else(|e| e.into_inner());
            guard.push_front(new_record(subject, "pending"));
            while guard.len() > RECENT_LIMIT {
                guard.pop_back();
            }
        }
        Arc::clone(&self.recent)
    }

    fn set_status(recent: &Arc<Mutex<VecDeque<MailSendRecord>>>, subject: &str, status: &str) {
        let mut guard = recent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = guard.iter_mut().find(|r| r.subject == subject) {
            item.status = status.to_string();
        }
    }

    pub fn history(&self) -> Vec<MailSendRecord> {
        let guard = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().cloned().collect()
    }

    pub fn mail_config(&self) -> MailConfig {
        MailConfig::load(&self.models.sys_config)
    }

    /// 站内消息落库后异步补发邮件；失败只更新渠道状态，不影响调用方。
    fn deliver_mail(&self, user_id: &str, subject: &str, body: &str) {
        let config = self.mail_config();
        if !config.is_configured() {
            return;
        }
        let (address, enabled) = match self.models.user_model.get_mail_settings(user_id) {
            Ok(v) => v,
            Err(_) => return,
        };
        let address = match address {
            Some(a) if enabled && !a.trim().is_empty() => a,
            _ => return,
        };

        let recent = self.record_pending(subject);
        let subject_owned = subject.to_string();
        let body_owned = body.to_string();
        std::thread::spawn(move || {
            let ok = config.send(&address, &subject_owned, &body_owned).is_ok();
            Self::set_status(&recent, &subject_owned, if ok { "success" } else { "failed" });
        });
    }

    pub fn test_mail(&self, config: &MailConfig) -> Result<(), String> {
        config.test_connection()
    }

    pub fn send_test_mail(&self, config: &MailConfig, to: &str) -> Result<(), String> {
        let subject = "网盘通知测试";
        let body = "这是一封来自 BrookFile 的测试邮件，收到即表示邮件通道可用。";
        let recent = self.record_pending(subject);
        let result = config.send(to, subject, body);
        Self::set_status(&recent, subject, if result.is_ok() { "success" } else { "failed" });
        result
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
