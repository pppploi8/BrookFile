pub mod access;
pub mod device;
pub mod mail;
pub mod notify;
pub mod qq;

use crate::database::Pool;
use crate::models::{
    AiActivityModel, AiConnection, AiConnectionModel, AiUserConfigModel, AiUserDirModel, AppBindingModel,
    AppDevDataModel, AppDevSessionModel, AppLauncherModel, AppLogModel, AppProgramBindingModel, AppStateModel, AppUserPrefModel, NotificationModel, SystemConfigModel, UserModel,
};
use std::sync::Arc;

pub struct AiModels {
    pub pool: Pool,
    pub user_model: UserModel,
    pub conn_model: AiConnectionModel,
    pub open_api_model: crate::models::OpenApiKeyModel,
    pub dir_model: AiUserDirModel,
    pub config_model: AiUserConfigModel,
    pub notice_model: NotificationModel,
    pub activity_model: AiActivityModel,
    pub app_state_model: AppStateModel,
    pub binding_model: AppBindingModel,
    pub program_binding_model: AppProgramBindingModel,
    pub dev_session_model: AppDevSessionModel,
    pub dev_data_model: AppDevDataModel,
    pub pref_model: AppUserPrefModel,
    pub launcher_model: AppLauncherModel,
    pub app_log_model: AppLogModel,
    pub sys_config: SystemConfigModel,
}

impl AiModels {
    pub fn new(pool: &Pool) -> Self {
        AiModels {
            pool: pool.clone(),
            user_model: UserModel::new(pool),
            conn_model: AiConnectionModel::new(pool),
            open_api_model: crate::models::OpenApiKeyModel::new(pool),
            dir_model: AiUserDirModel::new(pool),
            config_model: AiUserConfigModel::new(pool),
            notice_model: NotificationModel::new(pool),
            activity_model: AiActivityModel::new(pool),
            app_state_model: AppStateModel::new(pool),
            binding_model: AppBindingModel::new(pool),
            program_binding_model: AppProgramBindingModel::new(pool),
            dev_session_model: AppDevSessionModel::new(pool),
            dev_data_model: AppDevDataModel::new(pool),
            pref_model: AppUserPrefModel::new(pool),
            launcher_model: AppLauncherModel::new(pool),
            app_log_model: AppLogModel::new(pool),
            sys_config: SystemConfigModel::new(pool),
        }
    }
}

pub struct AiHub {
    pub models: Arc<AiModels>,
    pub device: Arc<device::DeviceStore>,
    pub notify: Arc<notify::NotifyService>,
    pub qq: Arc<qq::QqService>,
}

pub fn hash_token(token: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn new_token() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..60)
        .map(|_| {
            let v: u8 = rng.gen_range(0..16);
            char::from_digit(v as u32, 16).unwrap_or('0')
        })
        .collect()
}

pub fn now_string() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn expiry_from_days(days: Option<i64>) -> Option<String> {
    let days = days?;
    if days <= 0 {
        return None;
    }
    Some((chrono::Utc::now() + chrono::Duration::days(days)).format("%Y-%m-%d %H:%M:%S").to_string())
}

impl AiHub {
    pub fn new(pool: &Pool) -> Self {
        let models = Arc::new(AiModels::new(pool));
        let notify = Arc::new(notify::NotifyService::new(Arc::clone(&models)));
        notify::NotifyService::install_global(&notify);
        AiHub {
            models,
            device: Arc::new(device::DeviceStore::new()),
            notify,
            qq: Arc::new(qq::QqService::new()),
        }
    }

    /// `Authorization: Bearer <token>` 校验：状态必须为 active，且未过期。
    pub fn authenticate(&self, token: &str) -> Option<AiConnection> {
        if token.is_empty() {
            return None;
        }
        let hash = hash_token(token);
        let conn = self.models.conn_model.get_by_token_hash(&hash).ok().flatten()?;
        if conn.status != "active" {
            return None;
        }
        if let Some(expires_at) = &conn.expires_at {
            if expires_at.as_str() < now_string().as_str() {
                let _ = self.models.conn_model.mark_expired();
                return None;
            }
        }
        let _ = self.models.conn_model.touch(&conn.id);
        Some(conn)
    }

    pub fn maintenance(&self) {
        self.device.cleanup();
        self.qq.cleanup_expired();
        let _ = self.models.conn_model.delete_stale_pending();
        let _ = self.models.conn_model.mark_expired();

        let notice_days = self
            .models
            .sys_config
            .get_config("notice_retention_days")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(30);
        let activity_days = self
            .models
            .sys_config
            .get_config("ai_activity_retention_days")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(30);

        if notice_days > 0 {
            let _ = self.models.notice_model.cleanup_batch(notice_days, 2000);
        }
        if activity_days > 0 {
            let _ = self.models.activity_model.cleanup_batch(activity_days, 2000);
            let _ = self.models.app_log_model.cleanup_batch(activity_days, 2000);
        }
    }
}

pub fn extract_bearer(header: Option<&str>) -> String {
    match header {
        Some(value) => {
            let value = value.trim();
            if let Some(rest) = value.strip_prefix("Bearer ") {
                rest.trim().to_string()
            } else {
                String::new()
            }
        }
        None => String::new(),
    }
}
