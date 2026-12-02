use rand::Rng;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const DEVICE_CODE_TTL: u64 = 600;

#[derive(Clone)]
pub struct DeviceCode {
    pub client_name: String,
    pub created_at: Instant,
    pub user_id: Option<String>,
    pub connection_id: Option<String>,
    pub token: Option<String>,
    pub token_expires_at: Option<String>,
    pub rejected: bool,
}

pub struct DeviceStore {
    codes: Mutex<HashMap<String, DeviceCode>>,
}

impl DeviceStore {
    pub fn new() -> Self {
        DeviceStore {
            codes: Mutex::new(HashMap::new()),
        }
    }

    fn generate_code() -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..8)
            .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
            .collect()
    }

    pub fn start(&self, client_name: &str) -> String {
        let mut guard = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        guard.retain(|_, v| now.duration_since(v.created_at) < Duration::from_secs(DEVICE_CODE_TTL));
        let mut code = Self::generate_code();
        while guard.contains_key(&code) {
            code = Self::generate_code();
        }
        guard.insert(
            code.clone(),
            DeviceCode {
                client_name: client_name.to_string(),
                created_at: now,
                user_id: None,
                connection_id: None,
                token: None,
                token_expires_at: None,
                rejected: false,
            },
        );
        code
    }

    pub fn get(&self, code: &str) -> Option<DeviceCode> {
        let guard = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard.get(&code.to_uppercase())?;
        if entry.created_at.elapsed() > Duration::from_secs(DEVICE_CODE_TTL) {
            return None;
        }
        Some(entry.clone())
    }

    pub fn approve(&self, code: &str, user_id: &str, connection_id: &str, token: &str, token_expires_at: Option<&str>) -> bool {
        let mut guard = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get_mut(&code.to_uppercase()) {
            Some(entry) => {
                entry.user_id = Some(user_id.to_string());
                entry.connection_id = Some(connection_id.to_string());
                entry.token = Some(token.to_string());
                entry.token_expires_at = token_expires_at.map(|s| s.to_string());
                true
            }
            None => false,
        }
    }

    pub fn reject(&self, code: &str) -> bool {
        let mut guard = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get_mut(&code.to_uppercase()) {
            Some(entry) => {
                entry.rejected = true;
                true
            }
            None => false,
        }
    }

    pub fn cleanup(&self) {
        let mut guard = self.codes.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        guard.retain(|_, v| now.duration_since(v.created_at) < Duration::from_secs(DEVICE_CODE_TTL + 60));
    }
}
