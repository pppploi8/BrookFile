//! AI 接口：状态 / 启用 / 模型清单 / 会话列表 / 历史 / 删除 / 发送（SSE）/ 工具桥。

use std::time::Duration;

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use serde::{Deserialize, Serialize};

use crate::agent::{errors, pi, space, AgentEvent, RunRequest, ToolBridgeInfo, ToolMode};
use crate::ai::{AiToolContext, PageQueryBridge};
use crate::app_state::AppState;
use crate::error_logger;
use crate::handlers::response::{get_current_user_id, get_user_root_path, ApiResponse};

// ==================== 通用小工具 ====================

fn ok_json(value: serde_json::Value) -> HttpResponse {
    HttpResponse::Ok().json(value)
}

fn fail(code: &str) -> HttpResponse {
    HttpResponse::Ok().json(ApiResponse {
        success: false,
        fail_code: Some(code.to_string()),
    })
}

fn internal(api_path: &str, message: &str) -> HttpResponse {
    error_logger::log_error(api_path, message);
    HttpResponse::Ok().json(ApiResponse {
        success: false,
        fail_code: Some(errors::INTERNAL_ERROR.to_string()),
    })
}

/// 把阻塞式探测 / 枚举放到线程池，避免卡住 event loop。
///
/// 内部出于 SQLite / IO 等原因返回的原文不能直接当 `fail_code`——前端要按
/// `errors.<code>` 取文案，原文只会原样显示给用户。非错误码的失败记为 `INTERNAL_ERROR`，
/// 原文进错误日志。详见 `agent::errors::is_known_code`。
async fn blocking<T, F>(api_path: &str, f: F) -> Result<T, HttpResponse>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(code)) => Err(if errors::is_known_code(&code) {
            fail(&code)
        } else {
            internal(api_path, &code)
        }),
        Err(e) => Err(internal(api_path, &e.to_string())),
    }
}

/// 解析业务空间：`space_id` 形如 `ebook:123`。
///
/// 首段是业务类型，用于取该业务已注册的工具与工具集模式；没有对应业务时
/// 视为纯对话空间（无自定义工具）。
struct ResolvedSpace {
    workdir: std::path::PathBuf,
    tool_defs: Vec<crate::ai::ToolDef>,
    tool_mode: ToolMode,
    biz_type: String,
    biz_id: String,
}

fn resolve_space(app_state: &AppState, user_id: &str, space_id: &str) -> ResolvedSpace {
    let (biz_type, biz_id) = match space_id.split_once(':') {
        Some((t, i)) => (t.to_string(), i.to_string()),
        None => (String::new(), space_id.to_string()),
    };
    let provider = app_state.ai_tools.get(&biz_type);
    ResolvedSpace {
        workdir: space::workdir(user_id, space_id),
        tool_defs: provider
            .as_ref()
            .map(|p| p.tool_definitions())
            .unwrap_or_default(),
        tool_mode: provider.map(|p| p.tool_mode()).unwrap_or(ToolMode::ReadOnly),
        biz_type,
        biz_id,
    }
}

// ==================== 状态 / 启用 / 模型清单 ====================

/// 状态概览：**只读快照，不起任何子进程**，设置页与对话界面打开时都能立刻拿到数据。
pub async fn agent_status(app_state: web::Data<AppState>) -> impl Responder {
    let state = std::sync::Arc::clone(&app_state.ai_agent);
    match blocking("/api/ai/agent/status", move || Ok(state.status())).await {
        Ok(agent) => ok_json(serde_json::json!({ "success": true, "agent": agent })),
        Err(resp) => resp,
    }
}

#[derive(Deserialize)]
pub struct AgentEnableRequest {
    pub enabled: bool,
}

pub async fn agent_enable(
    body: web::Json<AgentEnableRequest>,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let state = std::sync::Arc::clone(&app_state.ai_agent);
    let enabled = body.enabled;
    match blocking("/api/ai/agent/enable", move || state.set_enabled(enabled)).await {
        Ok(()) => ok_json(serde_json::json!({ "success": true })),
        Err(resp) => resp,
    }
}

/// 重新读取安装状态：忽略缓存强制探测一次，返回最新状态。
pub async fn agent_detect(app_state: web::Data<AppState>) -> impl Responder {
    let state = std::sync::Arc::clone(&app_state.ai_agent);
    match blocking("/api/ai/agent/detect", move || {
        state.probe()?;
        Ok(state.status())
    })
    .await
    {
        Ok(agent) => ok_json(serde_json::json!({ "success": true, "agent": agent })),
        Err(resp) => resp,
    }
}

/// 读取模型清单：命中缓存即返回，缺失时同步枚举一次并落盘快照。
pub async fn agent_models(app_state: web::Data<AppState>) -> impl Responder {
    let state = std::sync::Arc::clone(&app_state.ai_agent);
    match blocking("/api/ai/agent/models", move || state.models()).await {
        Ok(cached) => ok_json(serde_json::json!({
            "success": true,
            "models": cached.models,
            "cached_at": cached.fetched_at,
            "agent_version": cached.agent_version,
        })),
        Err(resp) => resp,
    }
}

/// 忽略缓存重新枚举模型清单，覆写快照。
pub async fn agent_models_refresh(app_state: web::Data<AppState>) -> impl Responder {
    let state = std::sync::Arc::clone(&app_state.ai_agent);
    match blocking("/api/ai/agent/models/refresh", move || state.refresh_models()).await {
        Ok(cached) => ok_json(serde_json::json!({
            "success": true,
            "models": cached.models,
            "cached_at": cached.fetched_at,
            "agent_version": cached.agent_version,
        })),
        Err(resp) => resp,
    }
}

// ==================== 会话列表 / 历史 / 删除 ====================

#[derive(Deserialize)]
pub struct SpaceRequest {
    pub space_id: String,
}

pub async fn session_list(
    body: web::Json<SpaceRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let user_id = match get_current_user_id(&http_req, &app_state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if body.space_id.trim().is_empty() {
        return fail(errors::PARAM_INVALID);
    }
    let dir = space::workdir(&user_id, &body.space_id);
    match blocking("/api/ai/session/list", move || pi::list_sessions(&dir)).await {
        Ok(sessions) => ok_json(serde_json::json!({ "success": true, "sessions": sessions })),
        Err(resp) => resp,
    }
}

#[derive(Deserialize)]
pub struct SessionRequest {
    pub space_id: String,
    pub session_id: String,
}

pub async fn session_history(
    body: web::Json<SessionRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let user_id = match get_current_user_id(&http_req, &app_state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if body.space_id.trim().is_empty() || body.session_id.trim().is_empty() {
        return fail(errors::PARAM_INVALID);
    }
    let dir = space::workdir(&user_id, &body.space_id);
    let session_id = body.session_id.clone();
    match blocking("/api/ai/session/history", move || {
        pi::history(&dir, &session_id)
    })
    .await
    {
        Ok(history) => ok_json(serde_json::json!({
            "success": true,
            "messages": history.messages,
            "model": history.model,
            "thinking_level": history.thinking_level,
        })),
        Err(resp) => resp,
    }
}

/// 删除一个历史会话。会话在 pi 侧只有转写文件，删除即彻底移除、不进回收站。
pub async fn session_delete(
    body: web::Json<SessionRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let user_id = match get_current_user_id(&http_req, &app_state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if body.space_id.trim().is_empty() || body.session_id.trim().is_empty() {
        return fail(errors::PARAM_INVALID);
    }
    let dir = space::workdir(&user_id, &body.space_id);
    let session_id = body.session_id.clone();
    match blocking("/api/ai/session/delete", move || {
        pi::delete_session(&dir, &session_id)
    })
    .await
    {
        Ok(()) => ok_json(serde_json::json!({ "success": true })),
        Err(resp) => resp,
    }
}

// ==================== 发送（SSE） ====================

#[derive(Deserialize)]
pub struct ChatSendRequest {
    pub space_id: String,
    pub content: String,
    /// 用户随消息引用的截图（data URL），落盘后作为原生图片附件随消息交给模型
    #[serde(default)]
    pub images: Vec<String>,
    /// 用户本轮引用的阅读笔记（文件名）。笔记正文不随消息下发，模型只能通过工具读取被引用的那几篇
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking_level: Option<String>,
}

fn sse_frame(event: &str, data: &serde_json::Value) -> web::Bytes {
    web::Bytes::from(format!("event: {}\ndata: {}\n\n", event, data))
}

/// 把 `AgentEvent` 翻译成 SSE 帧。
fn event_frame(event: &AgentEvent) -> web::Bytes {
    match event {
        AgentEvent::Session { id } => sse_frame("session", &serde_json::json!({ "session_id": id })),
        AgentEvent::TextDelta { text } => sse_frame("text", &serde_json::json!({ "delta": text })),
        AgentEvent::ThinkingDelta { text } => {
            sse_frame("thinking", &serde_json::json!({ "delta": text }))
        }
        AgentEvent::ToolStart {
            call_id,
            name,
            args_digest,
        } => sse_frame(
            "tool_start",
            &serde_json::json!({ "call_id": call_id, "name": name, "args_digest": args_digest }),
        ),
        AgentEvent::ToolEnd { call_id, name, ok } => sse_frame(
            "tool_end",
            &serde_json::json!({ "call_id": call_id, "name": name, "ok": ok }),
        ),
        AgentEvent::Usage {
            input,
            output,
            total,
        } => sse_frame(
            "usage",
            &serde_json::json!({ "input": input, "output": output, "total": total }),
        ),
        AgentEvent::Error { code, detail } => {
            let mut payload = serde_json::json!({ "fail_code": code });
            if let Some(detail) = detail {
                payload["detail"] = serde_json::json!(detail);
            }
            sse_frame("error", &payload)
        }
        AgentEvent::Done { stop_reason } => {
            sse_frame("done", &serde_json::json!({ "stop_reason": stop_reason }))
        }
    }
}

pub async fn chat_send(
    body: web::Json<ChatSendRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let user_id = match get_current_user_id(&http_req, &app_state) {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    if body.content.trim().is_empty() {
        return fail(errors::PARAM_INVALID);
    }
    if body.space_id.trim().is_empty() {
        return fail(errors::PARAM_INVALID);
    }
    if !app_state.ai_agent.enabled() {
        return fail(errors::PI_NOT_ENABLED);
    }
    // 未安装时不起进程，直接把原因给前端
    {
        let state = std::sync::Arc::clone(&app_state.ai_agent);
        let detected = blocking("/api/ai/chat/send", move || state.detect()).await;
        match detected {
            Ok(d) if d.installed => {}
            Ok(_) => return fail(errors::PI_NOT_INSTALLED),
            Err(resp) => return resp,
        }
    }

    let resolved = resolve_space(&app_state, &user_id, &body.space_id);
    if let Err(e) = space::ensure(&resolved.workdir) {
        return internal("/api/ai/chat/send", &e);
    }

    // 业务工具需要用户根目录来定位自己的数据（如电子书元数据库
    // `{root_path}/{ebook_path}/.brookfile/metadata.db`）。注意 pi 子进程的工作目录是
    // 业务空间目录而不是后端工作目录，所以这里必须传**绝对路径**，不能留空或传相对路径。
    let root_path = match get_user_root_path(&http_req, &app_state) {
        Ok(path) => path,
        Err(resp) => return resp,
    };

    let (tx, rx) =
        tokio::sync::mpsc::channel::<Result<web::Bytes, actix_web::Error>>(64);

    // 页面查询桥：自定义工具可向页面索取数据（如 PDF 页码截图），
    // 应答经 /api/ai/page_query_result 回传。查询帧走独立通道再由泵任务转发。
    let (query_tx, mut query_rx) = tokio::sync::mpsc::channel::<web::Bytes>(32);
    let page_query = std::sync::Arc::new(PageQueryBridge::new(
        query_tx,
        std::sync::Arc::clone(&app_state.ai_page_query_pending),
    ));

    let session_key = body
        .session_id
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
    let image_dir = resolved.workdir.join("images");
    // 用户随消息引用的截图落盘到空间 images/，作为原生图片附件随消息下发（以
    // `@<绝对路径>` 参数引用这些文件）。落不下（格式不支持、超过体积上限）的直接丢弃，
    // 不影响本轮对话。
    let user_images: Vec<std::path::PathBuf> = body
        .images
        .iter()
        .filter_map(|data_url| {
            crate::ai::save_image(&image_dir, &format!("user_{}", session_key), data_url)
                .ok()
                .map(|name| image_dir.join(name))
        })
        .collect();
    let ctx = AiToolContext {
        user_id: user_id.clone(),
        biz_type: resolved.biz_type.clone(),
        biz_id: resolved.biz_id.clone(),
        root_path,
        image_dir: Some(image_dir),
        session_id: session_key,
        page_query: Some(page_query),
        notes: crate::ebook::reading_notes::sanitize_note_refs(&body.notes),
    };

    // 只有真的接了自定义工具才签发 token，避免无谓的环回入口
    let bridge_info = if resolved.tool_defs.is_empty() {
        None
    } else {
        let token = app_state.tool_bridge.issue(ctx.clone());
        Some(ToolBridgeInfo {
            base_url: app_state.tool_bridge.base_url(),
            token,
            space_id: body.space_id.clone(),
        })
    };
    let issued_token = bridge_info.as_ref().map(|b| b.token.clone());

    // 消息原样下发，不在前面拼接任何业务上下文：模型需要知道自己在什么场景里时，
    // 由业务工具在自己的调用结果中告知（如电子书的 get_reading_context）。
    let message = body.content.clone();

    let req = RunRequest {
        workdir: resolved.workdir.clone(),
        session_id: body.session_id.clone().filter(|s| !s.trim().is_empty()),
        model: body.model.clone().filter(|m| !m.trim().is_empty()),
        thinking_level: body
            .thinking_level
            .clone()
            .filter(|l| !l.trim().is_empty()),
        message,
        images: user_images,
        tool_mode: resolved.tool_mode,
        tool_defs: resolved.tool_defs.clone(),
        tool_bridge: bridge_info,
    };

    let api_path = "/api/ai/chat/send";
    // run 本身只做「物化配置 + 起进程」，不等模型输出，因此可以直接 await
    let mut handle = match pi::run(req).await {
        Ok(h) => h,
        Err(e) => return internal(api_path, &e),
    };

    let tool_bridge = std::sync::Arc::clone(&app_state.tool_bridge);
    actix_web::rt::spawn(async move {
        let mut disconnected = false;
        // 查询帧泵：把页面查询请求转发到 SSE 主通道
        {
            let tx_pump = tx.clone();
            actix_web::rt::spawn(async move {
                while let Some(frame) = query_rx.recv().await {
                    if tokio::time::timeout(Duration::from_millis(500), tx_pump.send(Ok(frame)))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }

        loop {
            let Some(event) = handle.rx.recv().await else {
                break;
            };
            if disconnected {
                continue;
            }
            let frame = event_frame(&event);
            match tokio::time::timeout(Duration::from_millis(500), tx.send(Ok(frame))).await {
                Ok(Ok(())) => {}
                _ => {
                    // 前端断连：杀掉进程树并停止消费，避免留下孤儿进程
                    disconnected = true;
                    handle.control.kill().await;
                }
            }
        }

        // 本轮结束：撤销工具桥 token
        if let Some(token) = issued_token {
            tool_bridge.revoke(&token);
        }
        if disconnected {
            handle.control.kill().await;
        }
    });

    HttpResponse::Ok()
        .content_type("text/event-stream")
        .insert_header(("Cache-Control", "no-cache"))
        .insert_header(("X-Accel-Buffering", "no"))
        .streaming(futures_util::stream::unfold(rx, |mut rx| async move {
            rx.recv().await.map(|item| (item, rx))
        }))
}

// ==================== 页面查询应答 ====================

#[derive(Deserialize)]
pub struct PageQueryResultRequest {
    pub request_id: String,
    /// 页面应答内容，格式由 page_query 的 kind 定义；空串表示应答失败
    pub data: String,
}

pub async fn ai_page_query_result(
    body: web::Json<PageQueryResultRequest>,
    http_req: HttpRequest,
    app_state: web::Data<AppState>,
) -> impl Responder {
    if let Err(resp) = get_current_user_id(&http_req, &app_state) {
        return resp;
    }
    if body.request_id.is_empty() {
        return fail(errors::PARAM_INVALID);
    }
    let delivered = crate::ai::resolve_page_query(
        &app_state.ai_page_query_pending,
        &body.request_id,
        body.data.clone(),
    )
    .await;
    if delivered {
        ok_json(serde_json::json!({ "success": true }))
    } else {
        fail("PAGE_QUERY_NOT_FOUND")
    }
}

// ==================== 工具桥 ====================

const TOKEN_HEADER: &str = "X-BF-Agent-Token";

fn bridge_token(req: &HttpRequest) -> Option<String> {
    req.headers()
        .get(TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
}

#[derive(Serialize)]
struct ToolCallResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fail_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<String>,
}

#[derive(Deserialize)]
pub struct ToolCallRequest {
    pub name: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

pub async fn tool_list(req: HttpRequest, app_state: web::Data<AppState>) -> impl Responder {
    let Some(token) = bridge_token(&req) else {
        return fail(errors::PARAM_INVALID);
    };
    let Some(ctx) = app_state.tool_bridge.resolve(&token) else {
        return fail(errors::PARAM_INVALID);
    };
    ok_json(serde_json::json!({
        "success": true,
        "tools": app_state.tool_bridge.definitions(&ctx.biz_type),
    }))
}

pub async fn tool_call(
    req: HttpRequest,
    body: web::Json<ToolCallRequest>,
    app_state: web::Data<AppState>,
) -> impl Responder {
    let Some(token) = bridge_token(&req) else {
        return HttpResponse::Ok().json(ToolCallResponse {
            success: false,
            fail_code: Some(errors::PARAM_INVALID.to_string()),
            result: None,
            images: Vec::new(),
        });
    };
    let Some(ctx) = app_state.tool_bridge.resolve(&token) else {
        return HttpResponse::Ok().json(ToolCallResponse {
            success: false,
            fail_code: Some(errors::PARAM_INVALID.to_string()),
            result: None,
            images: Vec::new(),
        });
    };
    if body.name.trim().is_empty() {
        return HttpResponse::Ok().json(ToolCallResponse {
            success: false,
            fail_code: Some(errors::PARAM_INVALID.to_string()),
            result: None,
            images: Vec::new(),
        });
    }

    let args = if body.arguments.is_null() {
        "{}".to_string()
    } else {
        body.arguments.to_string()
    };

    let outcome = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(
        app_state.tool_bridge.execute(&ctx, &body.name, &args),
    ))
    .await;

    match outcome {
        Ok(Ok(result)) => {
            // 产出的图片落盘在空间 workdir 的 images/ 下，读回成 data URL 交给 pi
            let images = ctx
                .image_dir
                .as_ref()
                .map(|dir| {
                    result
                        .images
                        .iter()
                        .filter_map(|name| crate::ai::read_image_data_url(dir, name))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            HttpResponse::Ok().json(ToolCallResponse {
                success: true,
                fail_code: None,
                result: Some(result.content),
                images,
            })
        }
        Ok(Err(code)) => HttpResponse::Ok().json(ToolCallResponse {
            success: false,
            fail_code: Some(code),
            result: None,
            images: Vec::new(),
        }),
        Err(panic) => {
            let message = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "工具执行异常".to_string());
            error_logger::log_error("/api/ai/tool/call", &message);
            HttpResponse::Ok().json(ToolCallResponse {
                success: false,
                fail_code: Some(errors::INTERNAL_ERROR.to_string()),
                result: None,
                images: Vec::new(),
            })
        }
    }
}
