//! 工具桥：Agent 子进程调用网盘自定义工具的**唯一**入口。
//!
//! Agent 侧的 shim（见 `shim.rs`）不承载业务逻辑，只把工具调用转发到
//! `POST /api/ai/tool/call`，并带上启动时注入的一次性 token。token 与
//! 「一次会话（一个业务空间的某一轮）」一一对应，因此：
//! - 进程被回收 / 本轮结束即失效，不用额外传 `space_id` 让服务端去猜；
//! - 不同的业务空间天然拿不到彼此的 token，不会互相调用。

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::ai::tools::{AiToolContext, AiToolRegistry, ToolDef, ToolResult};

/// token 的兜底有效期。正常运行中本轮结束就会主动撤销，这个上限只防止
/// 异常路径（进程被杀、handler 提前 return）漏撤销导致 token 长期有效。
const TOKEN_TTL: Duration = Duration::from_secs(2 * 60 * 60);

struct BridgeEntry {
    ctx: AiToolContext,
    expires_at: Instant,
}

pub struct ToolBridge {
    /// 环回地址，服务真正监听后才拿得到，因此启动后由 `main` 回填。
    base_url: RwLock<String>,
    sessions: RwLock<HashMap<String, BridgeEntry>>,
    registry: Arc<AiToolRegistry>,
}

impl ToolBridge {
    pub fn new(registry: Arc<AiToolRegistry>) -> Arc<Self> {
        Arc::new(ToolBridge {
            base_url: RwLock::new(String::new()),
            sessions: RwLock::new(HashMap::new()),
            registry,
        })
    }

    pub fn set_base_url(&self, url: &str) {
        if let Ok(mut guard) = self.base_url.write() {
            *guard = url.trim_end_matches('/').to_string();
        }
    }

    pub fn base_url(&self) -> String {
        self.base_url
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// 为本轮签发一次性 token。token 与「业务空间的某一次会话」绑定，
    /// 因此不再单独记录 space_id——token 本身就是空间边界。
    pub fn issue(&self, ctx: AiToolContext) -> String {
        let token = uuid::Uuid::new_v4().simple().to_string();
        if let Ok(mut map) = self.sessions.write() {
            map.insert(
                token.clone(),
                BridgeEntry {
                    ctx,
                    expires_at: Instant::now() + TOKEN_TTL,
                },
            );
        }
        token
    }

    /// 本轮结束时撤销 token。幂等。
    pub fn revoke(&self, token: &str) {
        if let Ok(mut map) = self.sessions.write() {
            map.remove(token);
        }
    }

    /// 取出 token 对应的业务上下文。顺带清理过期条目。
    pub fn resolve(&self, token: &str) -> Option<AiToolContext> {
        let mut map = self.sessions.write().ok()?;
        map.retain(|_, entry| entry.expires_at > Instant::now());
        map.get(token).map(|entry| entry.ctx.clone())
    }

    /// 该业务类型当前可用的工具定义。
    pub fn definitions(&self, biz_type: &str) -> Vec<ToolDef> {
        self.registry
            .get(biz_type)
            .map(|p| p.tool_definitions())
            .unwrap_or_default()
    }

    /// 执行一次工具调用。
    pub async fn execute(
        &self,
        ctx: &AiToolContext,
        name: &str,
        arguments: &str,
    ) -> Result<ToolResult, String> {
        let provider = self
            .registry
            .get(&ctx.biz_type)
            .ok_or_else(|| "该业务类型未注册工具".to_string())?;
        provider.execute(ctx, name, arguments).await
    }
}

/// 供 `main` 在 HTTP 服务启动后回填环回地址。
pub fn loopback_base_url(port: u16) -> String {
    format!("http://127.0.0.1:{}", port)
}
