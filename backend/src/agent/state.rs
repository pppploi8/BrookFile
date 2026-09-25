//! pi 的能力状态：安装探测、启用开关、模型清单缓存。
//!
//! 这里的所有方法都是**同步阻塞**的（探测与枚举要起子进程），调用方必须放进
//! 阻塞线程池（`web::block`）。

use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::database::Pool;
use crate::models::SystemConfigModel;

use super::types::{DetectResult, ModelOption};
use super::{errors, pi, space};

/// 启用开关在 `system_config` 中的键。**存在即启用**，停用时把该行删掉。
const ENABLED_KEY: &str = "ai_enabled";

/// 模型快照的结构版本：条目字段语义变化时递增，旧快照会被判为失效并重新枚举。
const CACHE_VERSION: u32 = 3;

/// 探测快照的结构版本：格式或字段语义变化时递增，旧快照会被判为失效并重新探测。
const DETECT_VERSION: u32 = 1;

/// 磁盘上的探测快照。
///
/// **必须带结构版本**：早期版本的 `detect.json` 是「以 id 为键的映射」形状
/// （`{"<id>":{…},"<id>":{…}}`）。`DetectResult` 的字段全带 `#[serde(default)]`，
/// 这份文件会被「成功」解析成字段全默认的结果——于是明明装了也报未安装，而且
/// `detected` 还是 `true`，界面不会再去重探，用户只能手动点「重新读取状态」。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct DetectCache {
    #[serde(default)]
    detect_version: u32,
    result: DetectResult,
}

/// 模型清单快照。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CachedModels {
    /// 写入该快照的结构版本
    #[serde(default)]
    pub cache_version: u32,
    /// 产出该快照时的 pi 版本，用于判断是否需要重新枚举
    #[serde(default)]
    pub agent_version: Option<String>,
    /// Unix 毫秒
    pub fetched_at: i64,
    pub models: Vec<ModelOption>,
}

/// 设置页用的状态快照。
#[derive(Debug, Clone, serde::Serialize)]
pub struct AgentStatus {
    pub name: String,
    pub program: String,
    /// 是否已探测过安装状态。为 `false` 时 `installed` 只代表「还不知道」，不代表没装
    pub detected: bool,
    pub installed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub enabled: bool,
    /// 固定思考等级词汇表
    pub fixed_thinking_levels: Vec<String>,
    /// 已缓存快照的元信息（没有快照时为 None，前端据此显示「尚未更新」）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_cached_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub models_count: Option<usize>,
}

pub struct AgentState {
    config: SystemConfigModel,
    /// 安装状态探测结果的缓存（启动时从磁盘载入，每次探测后写回）
    detect_cache: RwLock<Option<DetectResult>>,
    mem_models: RwLock<Option<CachedModels>>,
}

/// 解析探测快照文本。**结构版本对不上或结构不认识，一律当「没有快照」**，
/// 交给调用方重新探测——宁可多起一次子进程，也不能把「没装」这种错误结论
/// 当成有效快照缓存下来。
fn parse_detect_cache(text: &str) -> Option<DetectResult> {
    let cache: DetectCache = serde_json::from_str(text).ok()?;
    (cache.detect_version == DETECT_VERSION).then_some(cache.result)
}

/// 读磁盘上的探测快照；缺失、旧格式或损坏时按「没有」处理。
fn load_detect_cache() -> Option<DetectResult> {
    let path = space::detect_cache_path();
    let text = std::fs::read_to_string(&path).ok()?;
    match parse_detect_cache(&text) {
        Some(result) => Some(result),
        None => {
            // 旧格式或损坏的快照直接删掉，避免每次启动都白读一遍
            let _ = std::fs::remove_file(&path);
            None
        }
    }
}

impl AgentState {
    pub fn new(pool: &Pool) -> Arc<Self> {
        Arc::new(AgentState {
            config: SystemConfigModel::new(pool),
            detect_cache: RwLock::new(load_detect_cache()),
            mem_models: RwLock::new(None),
        })
    }

    /// 启动时补齐「尚未探测过」的状态。
    ///
    /// 已经探测过就不重探——否则每次启动都要白起一遍子进程，正是要避免的开销。
    /// 放后台线程，不拖慢启动。
    pub fn spawn_warm_up(state: Arc<Self>) {
        std::thread::spawn(move || {
            if state.cached_detect().is_none() {
                let _ = state.probe();
            }
        });
    }

    // ==================== 安装状态探测 ====================

    /// 读缓存，**不起任何子进程**。`None` 表示从未探测过。
    pub fn cached_detect(&self) -> Option<DetectResult> {
        self.detect_cache.read().ok()?.clone()
    }

    /// 现场探测一次并写回内存 + 磁盘快照。设置页的「重新读取状态」走这里。
    pub fn probe(&self) -> Result<DetectResult, String> {
        let fresh = pi::detect();
        if let Ok(mut cache) = self.detect_cache.write() {
            *cache = Some(fresh.clone());
        }
        self.save_detect_cache();
        Ok(fresh)
    }

    /// 取探测结果：命中缓存直接用，从未探测过才现场探一次。
    pub fn detect(&self) -> Result<DetectResult, String> {
        match self.cached_detect() {
            Some(hit) => Ok(hit),
            None => self.probe(),
        }
    }

    fn save_detect_cache(&self) {
        let path = space::detect_cache_path();
        let snapshot = match self.detect_cache.read() {
            Ok(cache) => cache.clone(),
            Err(_) => return,
        };
        let Some(snapshot) = snapshot else {
            return;
        };
        let envelope = DetectCache {
            detect_version: DETECT_VERSION,
            result: snapshot,
        };
        let Ok(text) = serde_json::to_string(&envelope) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // 写失败不算本次失败：内存里已经有结果，下次探测再写
        let _ = std::fs::write(&path, text);
    }

    // ==================== 启用状态 ====================

    pub fn enabled(&self) -> bool {
        self.config
            .get_config(ENABLED_KEY)
            .ok()
            .flatten()
            .is_some_and(|v| !v.trim().is_empty())
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        if enabled {
            if !self.detect()?.installed {
                return Err(errors::PI_NOT_INSTALLED.to_string());
            }
            self.config.set_config(ENABLED_KEY, "1")
        } else {
            self.config.delete_config(ENABLED_KEY)
        }
    }

    // ==================== 概览 ====================

    /// 概览：**只读快照，不起任何子进程**，设置页与对话界面打开时都能立刻拿到数据。
    ///
    /// 从未探测过时 `detected = false`，由界面触发 `/api/ai/agent/detect`。
    pub fn status(&self) -> AgentStatus {
        let detect = self.cached_detect();
        let snapshot = self.read_snapshot().ok().flatten();
        AgentStatus {
            name: pi::NAME.to_string(),
            program: pi::PROGRAM.to_string(),
            detected: detect.is_some(),
            installed: detect.as_ref().is_some_and(|d| d.installed),
            version: detect.and_then(|d| d.version),
            enabled: self.enabled(),
            fixed_thinking_levels: pi::thinking_levels(),
            models_cached_at: snapshot.as_ref().map(|s| s.fetched_at),
            models_count: snapshot.as_ref().map(|s| s.models.len()),
        }
    }

    // ==================== 模型清单 ====================

    /// 读快照。
    fn read_snapshot(&self) -> Result<Option<CachedModels>, String> {
        let path = space::models_cache_path();
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        match serde_json::from_str::<CachedModels>(&text) {
            Ok(cached) => Ok(Some(cached)),
            // 快照损坏时按「没有快照」处理并删掉，避免每次读都报错
            Err(_) => {
                let _ = std::fs::remove_file(&path);
                Ok(None)
            }
        }
    }

    fn write_snapshot(&self, cached: &CachedModels) -> Result<(), String> {
        let path = space::models_cache_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string(cached).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("写入模型缓存失败: {}", e))
    }

    /// 只读获取模型清单：内存 → 磁盘快照 → 现场枚举一次并落盘。
    ///
    /// 结构版本或 pi 版本变化视为快照失效，会重新枚举。
    pub fn models(&self) -> Result<CachedModels, String> {
        let version = self.detect().ok().and_then(|d| d.version);

        if let Ok(mem) = self.mem_models.read() {
            if let Some(cached) = mem.as_ref() {
                if cached.cache_version == CACHE_VERSION && cached.agent_version == version {
                    return Ok(cached.clone());
                }
            }
        }
        if let Some(cached) = self.read_snapshot()? {
            if cached.cache_version == CACHE_VERSION && cached.agent_version == version {
                self.remember(&cached);
                return Ok(cached);
            }
        }
        self.fetch_and_store(version)
    }

    /// 忽略缓存强制重新枚举（设置页的「重新更新模型列表」）。
    ///
    /// 不动安装状态：那是「重新读取状态」的事，两个动作互不牵连。
    pub fn refresh_models(&self) -> Result<CachedModels, String> {
        let detect = self.detect()?;
        if !detect.installed {
            return Err(errors::PI_NOT_INSTALLED.to_string());
        }
        self.fetch_and_store(detect.version)
    }

    fn fetch_and_store(&self, version: Option<String>) -> Result<CachedModels, String> {
        // 内部报错原文只进错误日志：接口的 fail_code 必须是**单一错误码**，前端按
        // `errors.<code>` 取文案，拼接原因会让文案查找失配（把原文显示给用户）。
        let models = pi::list_models().map_err(|e| {
            if errors::is_known_code(&e) {
                e
            } else {
                crate::error_logger::log_error("/api/ai/agent/models", &e);
                errors::PI_MODEL_LIST_FAILED.to_string()
            }
        })?;
        let cached = CachedModels {
            cache_version: CACHE_VERSION,
            agent_version: version,
            fetched_at: now_ms(),
            models,
        };
        // 落盘失败不算本次失败：清单已经拿到，下次再写
        let _ = self.write_snapshot(&cached);
        self.remember(&cached);
        Ok(cached)
    }

    fn remember(&self, cached: &CachedModels) {
        if let Ok(mut mem) = self.mem_models.write() {
            *mem = Some(cached.clone());
        }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_snapshot_round_trips() {
        let envelope = DetectCache {
            detect_version: DETECT_VERSION,
            result: DetectResult {
                installed: true,
                version: Some("0.85.1".into()),
                path: None,
            },
        };
        let text = serde_json::to_string(&envelope).unwrap();
        let parsed = parse_detect_cache(&text).expect("当前格式应当能读回");
        assert!(parsed.installed);
        assert_eq!(parsed.version.as_deref(), Some("0.85.1"));
    }

    /// 早期「以 id 为键的映射」形状必须被判为「没有快照」，绝不能被解析成
    /// `installed = false` —— 那会让装了 pi 的机器一直显示「未安装」。
    #[test]
    fn legacy_multi_id_snapshot_is_rejected() {
        let legacy = r#"{"a":{"installed":true,"version":"0.85.1"},"b":{"installed":false}}"#;
        assert!(parse_detect_cache(legacy).is_none());
    }

    /// 无版本号的单对象格式同样不可信。
    #[test]
    fn unversioned_snapshot_is_rejected() {
        assert!(parse_detect_cache(r#"{"installed":true,"version":"0.85.1"}"#).is_none());
    }

    #[test]
    fn future_snapshot_is_rejected() {
        let text = r#"{"detect_version":99,"result":{"installed":true}}"#;
        assert!(parse_detect_cache(text).is_none());
    }
}
