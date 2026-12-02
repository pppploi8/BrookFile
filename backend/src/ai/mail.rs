use crate::models::SystemConfigModel;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};

#[derive(Clone, Debug, Default)]
pub struct MailConfig {
    pub host: String,
    pub port: u16,
    pub security: String,
    pub account: String,
    pub password: String,
    pub from_name: String,
    pub from_address: String,
}

impl MailConfig {
    pub fn load(config_model: &SystemConfigModel) -> Self {
        let get = |key: &str| config_model.get_config(key).ok().flatten().unwrap_or_default();
        MailConfig {
            host: get("mail_smtp_host"),
            port: get("mail_smtp_port").parse::<u16>().unwrap_or(465),
            security: {
                let value = get("mail_smtp_security");
                if value.is_empty() {
                    "ssl".to_string()
                } else {
                    value
                }
            },
            account: get("mail_smtp_user"),
            password: get("mail_smtp_password"),
            from_name: get("mail_from_name"),
            from_address: get("mail_from_address"),
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.host.trim().is_empty() && !self.from_address.trim().is_empty()
    }

    fn build_transport(&self) -> Result<SmtpTransport, String> {
        let mut builder = match self.security.as_str() {
            "ssl" => SmtpTransport::relay(&self.host).map_err(|e| e.to_string())?,
            "starttls" => SmtpTransport::starttls_relay(&self.host).map_err(|e| e.to_string())?,
            _ => SmtpTransport::builder_dangerous(&self.host),
        };
        builder = builder.port(self.port).timeout(Some(std::time::Duration::from_secs(15)));
        if !self.account.trim().is_empty() {
            builder = builder.credentials(Credentials::new(self.account.clone(), self.password.clone()));
        }
        Ok(builder.build())
    }

    fn build_message(&self, to: &str, subject: &str, body: &str) -> Result<Message, String> {
        let from = if self.from_name.trim().is_empty() {
            self.from_address.clone()
        } else {
            format!("{} <{}>", self.from_name.trim(), self.from_address.trim())
        };
        Message::builder()
            .from(from.parse().map_err(|_| "MAIL_FROM_INVALID".to_string())?)
            .to(to.parse().map_err(|_| "MAIL_TO_INVALID".to_string())?)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_string())
            .map_err(|e| e.to_string())
    }

    pub fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), String> {
        if !self.is_configured() {
            return Err("MAIL_NOT_CONFIGURED".to_string());
        }
        let message = self.build_message(to, subject, body)?;
        let transport = self.build_transport()?;
        transport.send(&message).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 只做连接与认证测试，不真正投递邮件。
    pub fn test_connection(&self) -> Result<(), String> {
        if self.host.trim().is_empty() {
            return Err("MAIL_HOST_EMPTY".to_string());
        }
        let transport = self.build_transport()?;
        transport.test_connection().map(|_| ()).map_err(|e| e.to_string())
    }
}
