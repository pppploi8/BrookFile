//! pi coding agent 的接入实现。
//!
//! 事件源：`pi --mode json -p` 的 stdout（JSONL，逐行一个事件）。
//! 会话：`--session-dir {workdir}/pi-sessions`，扁平存放 `<时间戳>_<uuid>.jsonl`，
//! 首行 header 的 `id` 即会话 id。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tokio::sync::mpsc;

use super::errors;
use super::process::{resolve_program, run_capture, spawn_streaming, write_message};
use super::types::{
    clip_detail, derive_title, fallback_title, AgentEvent, DetectResult, HistoryResult, ModelOption,
    NormalizedMessage, RunHandle, RunRequest, SessionMeta, ToolMode,
};
use super::{shim, space};

/// 展示名，仅用于界面呈现。
pub const NAME: &str = "Pi Coding Agent";

/// 在 PATH 中查找的可执行文件名。
pub const PROGRAM: &str = "pi";

/// pi 自身的思考等级词汇表（代码常量，不随模型收窄）。
pub const THINKING_LEVELS: &[&str] = &["off", "minimal", "low", "medium", "high", "xhigh", "max"];

pub fn thinking_levels() -> Vec<String> {
    THINKING_LEVELS.iter().map(|s| s.to_string()).collect()
}

/// 自定义工具为空时用来占位的工具名：pi 会忽略未知名字，因此工具集为空。
const NO_TOOLS: &str = "__bf_no_tools__";

const SESSIONS_SUBDIR: &str = "pi-sessions";

fn program_path() -> Result<PathBuf, String> {
    resolve_program(PROGRAM).ok_or_else(|| errors::PI_NOT_INSTALLED.to_string())
}

fn sessions_dir(workdir: &Path) -> PathBuf {
    workdir.join(SESSIONS_SUBDIR)
}

/// 找到某个会话 id 对应的文件。
fn session_file(workdir: &Path, session_id: &str) -> Option<PathBuf> {
    let dir = sessions_dir(workdir);
    let entries = std::fs::read_dir(&dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        // 文件名形如 <时间戳>_<uuid>；既支持按 uuid 匹配，也支持整段匹配
        if stem == session_id || stem.ends_with(&format!("_{}", session_id)) {
            return Some(path);
        }
    }
    None
}

/// 解析一条会话 JSONL：返回 (header, 条目列表)。
fn parse_session(path: &Path) -> Result<(Value, Vec<Value>), String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut header = Value::Null;
    let mut entries = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value.get("type").and_then(|t| t.as_str()) == Some("session") {
            header = value.clone();
        }
        entries.push(value);
    }
    Ok((header, entries))
}

/// 拍平一个消息的内容块：正文 / 思考 / 图片（data URL）。
fn flatten_content(content: &Value) -> (String, Option<String>, Vec<String>) {
    let mut text = String::new();
    let mut thinking = String::new();
    let mut images = Vec::new();
    if let Some(arr) = content.as_array() {
        for block in arr {
            match block.get("type").and_then(|t| t.as_str()) {
                Some("text") => {
                    if let Some(t) = block.get("text").and_then(|t| t.as_str()) {
                        text.push_str(t);
                    }
                }
                Some("thinking") => {
                    if let Some(t) = block.get("thinking").and_then(|t| t.as_str()) {
                        thinking.push_str(t);
                    }
                }
                // 用户截图以 base64 直接存在消息里，原样交给界面渲染
                Some("image") => {
                    let mime = block
                        .get("mimeType")
                        .and_then(|m| m.as_str())
                        .unwrap_or("image/png");
                    if let Some(data) = block.get("data").and_then(|d| d.as_str()) {
                        images.push(format!("data:{};base64,{}", mime, data));
                    }
                }
                _ => {}
            }
        }
    } else if let Some(t) = content.as_str() {
        text.push_str(t);
    }
    (
        strip_file_markers(&text),
        if thinking.is_empty() {
            None
        } else {
            Some(thinking)
        },
        images,
    )
}

/// 去掉附件在正文里留下的 `<file name="…"></file>` 标记。
///
/// pi 把 `@路径` 附件记成消息文本的一部分（形如 `问题<file name="C:\…\x.png"></file>`），
/// 那是给模型的引用说明，不是用户写的话，界面与标题派生都不该看到它。
fn strip_file_markers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<file name=\"") {
        out.push_str(&rest[..start]);
        match rest[start..].find("></file>") {
            Some(end) => rest = &rest[start + end + "></file>".len()..],
            None => return out, // 标记不完整时丢掉后半段，避免把路径当正文
        }
    }
    out.push_str(rest);
    out
}

/// 从会话条目里取首条用户消息文本（用于标题派生）。
fn first_user_text(entries: &[Value]) -> Option<String> {
    for entry in entries {
        if entry.get("type").and_then(|t| t.as_str()) != Some("message") {
            continue;
        }
        let message = entry.get("message")?;
        if message.get("role").and_then(|r| r.as_str()) == Some("user") {
            let (text, _, _) = flatten_content(message.get("content").unwrap_or(&Value::Null));
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn iso_to_ms(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|t| t.timestamp_millis())
}

/// PATH 探测 + 版本。
pub fn detect() -> DetectResult {
    let Some(path) = resolve_program(PROGRAM) else {
        return DetectResult::default();
    };
    let version = run_capture(&path, &["--version".to_string()], None, &HashMap::new())
        .ok()
        .and_then(|(_, out, err)| {
            let text = if out.trim().is_empty() { err } else { out };
            let line = text.lines().next().unwrap_or("").trim().to_string();
            if line.is_empty() {
                None
            } else {
                Some(line)
            }
        });
    DetectResult {
        installed: true,
        version,
        path: Some(path.to_string_lossy().to_string()),
    }
}

/// 枚举模型清单（每次调用都会真正起一次进程；缓存由 `AgentState` 负责）。
pub fn list_models() -> Result<Vec<ModelOption>, String> {
    let path = program_path()?;
    let (code, out, err) = run_capture(&path, &["--list-models".to_string()], None, &HashMap::new())?;
    if code != 0 {
        return Err(clip_detail(if err.trim().is_empty() { &out } else { &err }));
    }
    let mut models = Vec::new();
    for line in out.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 2 {
            continue;
        }
        // 表格列：provider model context max-out thinking images
        let id = format!("{}/{}", cols[0], cols[1]);
        let images = cols.get(5).map(|v| v.eq_ignore_ascii_case("yes"));
        models.push(ModelOption {
            id: id.clone(),
            label: Some(id),
            thinking_levels: None,
            group: Some(cols[0].to_string()),
            note: None,
            images,
        });
    }
    Ok(models)
}

/// 列出该工作目录下的会话。
pub fn list_sessions(workdir: &Path) -> Result<Vec<SessionMeta>, String> {
    let dir = sessions_dir(workdir);
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok((header, entries)) = parse_session(&path) else {
            continue;
        };
        let Some(id) = header.get("id").and_then(|i| i.as_str()) else {
            continue;
        };
        let created_at = header
            .get("timestamp")
            .and_then(|t| t.as_str())
            .and_then(iso_to_ms)
            .unwrap_or(0);
        let updated_at = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .map(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(created_at)
            })
            .unwrap_or(created_at);

        // 标题：优先 session_info.name（pi 自己命名的，原样用），其次首条用户消息
        let mut title = None;
        for entry in &entries {
            if entry.get("type").and_then(|t| t.as_str()) == Some("session_info") {
                if let Some(name) = entry.get("name").and_then(|n| n.as_str()) {
                    if !name.trim().is_empty() {
                        title = Some(name.trim().to_string());
                    }
                }
            }
        }
        let title = title
            .or_else(|| first_user_text(&entries).and_then(|t| derive_title(&t)))
            .unwrap_or_else(|| fallback_title(created_at));

        out.push(SessionMeta {
            id: id.to_string(),
            title,
            created_at,
            updated_at,
        });
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

/// 读取某个会话的历史。
pub fn history(workdir: &Path, session_id: &str) -> Result<HistoryResult, String> {
    let path = session_file(workdir, session_id)
        .ok_or_else(|| errors::PI_SESSION_NOT_FOUND.to_string())?;
    let (_, entries) = parse_session(&path)?;
    let mut messages = Vec::new();
    let mut model = None;
    let mut thinking_level = None;
    for (index, entry) in entries.iter().enumerate() {
        match entry.get("type").and_then(|t| t.as_str()) {
            Some("model_change") => {
                let provider = entry.get("provider").and_then(|p| p.as_str()).unwrap_or("");
                let model_id = entry.get("modelId").and_then(|m| m.as_str()).unwrap_or("");
                if !provider.is_empty() && !model_id.is_empty() {
                    model = Some(format!("{}/{}", provider, model_id));
                }
            }
            Some("thinking_level_change") => {
                if let Some(level) = entry.get("thinkingLevel").and_then(|l| l.as_str()) {
                    if !level.is_empty() {
                        thinking_level = Some(level.to_string());
                    }
                }
            }
            Some("message") => {
                let Some(message) = entry.get("message") else {
                    continue;
                };
                let role = match message.get("role").and_then(|r| r.as_str()) {
                    Some("user") => "user",
                    Some("assistant") => "assistant",
                    Some("toolResult") => "tool",
                    _ => continue,
                };
                let (content, reasoning, images) =
                    flatten_content(message.get("content").unwrap_or(&Value::Null));
                let tool_name = message
                    .get("toolName")
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string());
                if content.trim().is_empty()
                    && reasoning.is_none()
                    && tool_name.is_none()
                    && images.is_empty()
                {
                    continue;
                }
                messages.push(NormalizedMessage {
                    id: entry
                        .get("id")
                        .and_then(|i| i.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("pi-{}", index)),
                    role: role.to_string(),
                    content,
                    reasoning,
                    tool_name,
                    images,
                    created_at: message.get("timestamp").and_then(|t| t.as_i64()).unwrap_or(0),
                });
            }
            _ => {}
        }
    }
    Ok(HistoryResult {
        messages,
        model,
        thinking_level,
    })
}

/// 删除某个会话。
///
/// 会话在 pi 侧只有转写文件这一种存储形态（没有索引、也没有删除命令），
/// 所以直接删该文件即可；找不到对应文件按「会话不存在」报错。
pub fn delete_session(workdir: &Path, session_id: &str) -> Result<(), String> {
    let path = session_file(workdir, session_id)
        .ok_or_else(|| errors::PI_SESSION_NOT_FOUND.to_string())?;
    std::fs::remove_file(&path).map_err(|e| format!("删除会话失败 {}: {}", path.display(), e))
}

/// 启动一次调用。
///
/// 先把配置物化到 `workdir`（shim），再启动进程。即使用户中断，事件流也会给出
/// 唯一的终态。
pub async fn run(req: RunRequest) -> Result<RunHandle, String> {
    let program = program_path()?;
    space::ensure(&req.workdir)?;
    let sessions_dir = sessions_dir(&req.workdir);
    std::fs::create_dir_all(&sessions_dir).map_err(|e| e.to_string())?;

    // 物化 shim（自定义工具）
    let tool_names = prepare_tools(&req)?;
    let mut envs: HashMap<String, String> = HashMap::new();

    let mut args: Vec<String> = vec![
        "--mode".into(),
        "json".into(),
        "-p".into(),
        "-ne".into(),
        "--session-dir".into(),
        sessions_dir.to_string_lossy().to_string(),
    ];
    if let Some(id) = &req.session_id {
        args.push("--session".into());
        args.push(id.clone());
    }
    if let Some(model) = req.model.as_ref().filter(|m| !m.is_empty()) {
        args.push("--model".into());
        args.push(model.clone());
    }
    if let Some(level) = req.thinking_level.as_ref().filter(|l| !l.is_empty()) {
        args.push("--thinking".into());
        args.push(level.clone());
    }
    let tools = if tool_names.is_empty() {
        NO_TOOLS.to_string()
    } else {
        tool_names.join(",")
    };
    args.push("--tools".into());
    args.push(tools);
    let extension = shim::extension_path(&req.workdir);
    if extension.exists() {
        args.push("-e".into());
        args.push(extension.to_string_lossy().to_string());
    }
    // 用户截图以 `@<路径>` 位置参数作为真正的图片附件随消息下发：模型直接看图，不必靠
    // 工具取回；pi 会把它以 base64 存进自己的会话，历史据此还原缩略图。`@` 会吞掉其后
    // 的所有参数，所以必须放在最后（用户消息走 stdin，不占位置参数）。
    for image in &req.images {
        args.push(format!("@{}", image.to_string_lossy()));
    }
    // 用户消息走 stdin（见 process::spawn_streaming 的注释）
    let message = req.message.clone();

    if let Some(bridge) = &req.tool_bridge {
        envs.insert("BF_AGENT_BASE".into(), bridge.base_url.clone());
        envs.insert("BF_AGENT_TOKEN".into(), bridge.token.clone());
        envs.insert("BF_AGENT_SPACE".into(), bridge.space_id.clone());
    }

    let mut proc = spawn_streaming(&program, &args, &req.workdir, &envs)?;
    let (tx, rx) = mpsc::channel::<AgentEvent>(256);
    let task_control = proc.control.clone();
    let mut stdout = proc.stdout.take().ok_or("无法接管 stdout")?;
    let mut stderr = proc.stderr.take().ok_or("无法接管 stderr")?;
    let mut stdin = proc.stdin.take();

    tokio::spawn(async move {
        write_message(&mut stdin, &message).await;
        let mut last_total = 0i64;
        let mut done_sent = false;
        // stderr 只作诊断：进程退出后并入 error detail
        let err_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            while let Ok(Some(line)) = stderr.next_line().await {
                buf.push(line);
                if buf.len() > 200 {
                    buf.remove(0);
                }
            }
            buf
        });

        while let Ok(Some(line)) = stdout.next_line().await {
            let line = line.trim().to_string();
            if line.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let kind = value.get("type").and_then(|t| t.as_str()).unwrap_or("");
            match kind {
                "session" => {
                    if let Some(id) = value.get("id").and_then(|i| i.as_str()) {
                        if tx.send(AgentEvent::Session { id: id.to_string() }).await.is_err() {
                            break;
                        }
                    }
                }
                "message_update" => {
                    if let Some(event) = value.get("assistantMessageEvent") {
                        match event.get("type").and_then(|t| t.as_str()) {
                            Some("text_delta") => {
                                if let Some(delta) = event.get("delta").and_then(|d| d.as_str()) {
                                    if tx
                                        .send(AgentEvent::TextDelta {
                                            text: delta.to_string(),
                                        })
                                        .await
                                        .is_err()
                                    {
                                        break;
                                    }
                                }
                            }
                            Some("thinking_delta") => {
                                if let Some(delta) = event.get("delta").and_then(|d| d.as_str()) {
                                    if tx
                                        .send(AgentEvent::ThinkingDelta {
                                            text: delta.to_string(),
                                        })
                                        .await
                                        .is_err()
                                    {
                                        break;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(usage) = value.get("usage") {
                        let total = usage.get("totalTokens").and_then(|t| t.as_i64()).unwrap_or(0);
                        if total > 0 && total != last_total {
                            last_total = total;
                            let _ = tx
                                .send(AgentEvent::Usage {
                                    input: usage.get("input").and_then(|v| v.as_i64()).unwrap_or(0),
                                    output: usage
                                        .get("output")
                                        .and_then(|v| v.as_i64())
                                        .unwrap_or(0),
                                    total,
                                })
                                .await;
                        }
                    }
                }
                "tool_execution_start" => {
                    let call_id = value
                        .get("toolCallId")
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .to_string();
                    let name = value
                        .get("toolName")
                        .and_then(|n| n.as_str())
                        .unwrap_or("")
                        .to_string();
                    let digest = value.get("args").map(|a| clip_detail(&a.to_string()));
                    if tx
                        .send(AgentEvent::ToolStart {
                            call_id,
                            name,
                            args_digest: digest,
                        })
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                "tool_execution_end" => {
                    let call_id = value
                        .get("toolCallId")
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .to_string();
                    let name = value
                        .get("toolName")
                        .and_then(|n| n.as_str())
                        .unwrap_or("")
                        .to_string();
                    let ok = !value.get("isError").and_then(|e| e.as_bool()).unwrap_or(false);
                    if tx
                        .send(AgentEvent::ToolEnd { call_id, name, ok })
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                "message_end" => {
                    let message = value.get("message").cloned().unwrap_or(Value::Null);
                    if message.get("role").and_then(|r| r.as_str()) == Some("assistant") {
                        if message.get("stopReason").and_then(|r| r.as_str()) == Some("error") {
                            let detail = message
                                .get("errorMessage")
                                .and_then(|m| m.as_str())
                                .map(clip_detail);
                            let _ = tx
                                .send(AgentEvent::Error {
                                    code: errors::PI_RUN_FAILED.to_string(),
                                    detail,
                                })
                                .await;
                        }
                    }
                }
                "agent_settled" => {
                    done_sent = true;
                    let _ = tx
                        .send(AgentEvent::Done {
                            stop_reason: "stop".to_string(),
                        })
                        .await;
                }
                _ => {}
            }
        }

        let status = task_control.exit_status().await;
        let err_lines = err_task.await.unwrap_or_default();
        if !done_sent {
            // 进程异常结束（模型不存在等）：stderr 的报错原样透传
            let stderr_text = err_lines.join("\n");
            let detail = if stderr_text.trim().is_empty() {
                None
            } else {
                Some(clip_detail(&stderr_text))
            };
            if let Some(err) = status.as_ref().and_then(|s| s.error.clone()) {
                let _ = tx
                    .send(AgentEvent::Error {
                        code: errors::PI_SPAWN_FAILED.to_string(),
                        detail: Some(clip_detail(&err)),
                    })
                    .await;
            } else {
                let code = status.as_ref().map(|s| s.exit_code).unwrap_or(-1);
                let _ = tx
                    .send(AgentEvent::Error {
                        code: errors::PI_RUN_FAILED.to_string(),
                        detail: detail.or_else(|| Some(format!("进程退出码 {}", code))),
                    })
                    .await;
            }
        }
    });

    Ok(RunHandle {
        rx,
        control: proc.control,
    })
}

/// 物化自定义工具 shim，返回要加入工具白名单的名字。
fn prepare_tools(req: &RunRequest) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    if !req.tool_defs.is_empty() {
        shim::materialize(&req.workdir, &req.tool_defs)?;
        names.extend(req.tool_defs.iter().map(|d| d.name.clone()));
    } else {
        shim::purge(&req.workdir);
    }

    // 工具集模式在 shim 已就绪后确定最终白名单
    let mut allow: Vec<String> = Vec::new();
    if req.tool_mode == ToolMode::FileEdit {
        allow.extend(["read", "write", "ls", "grep"].iter().map(|s| s.to_string()));
    }
    allow.extend(names);
    Ok(allow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_file_markers_from_user_text() {
        // pi 把 `@路径` 附件记进消息文本，界面与标题派生都不该看到这个标记
        let text = r#"图里的数字是多少？只回答数字<file name="C:/tmp/a b.png"></file>
"#;
        assert_eq!(strip_file_markers(text), "图里的数字是多少？只回答数字
");
        assert_eq!(strip_file_markers("纯文本"), "纯文本");
        // 标记不完整时丢掉后半段，别把路径当正文
        assert_eq!(strip_file_markers(r#"正文<file name="C:/x.png"#), "正文");
        assert_eq!(
            strip_file_markers(r#"<file name="a.png"></file>前文<file name="b.png"></file>后文"#),
            "前文后文"
        );
    }

    #[test]
    fn flattens_image_blocks_into_data_urls() {
        let content = serde_json::json!([
            { "type": "text", "text": "看图" },
            { "type": "image", "mimeType": "image/png", "data": "iVBORw0KGgo=" }
        ]);
        let (text, thinking, images) = flatten_content(&content);
        assert_eq!(text, "看图");
        assert!(thinking.is_none());
        assert_eq!(images, vec!["data:image/png;base64,iVBORw0KGgo="]);
    }

    fn temp_workdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bf_pi_test_{}_{}",
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(sessions_dir(&dir)).unwrap();
        dir
    }

    /// 写一份最小可解析的转写：首行 header 带会话 id，文件名形如 `<时间戳>_<id>`。
    fn write_session(workdir: &Path, stem: &str, id: &str) {
        let content = format!(
            "{}\n{}\n",
            serde_json::json!({ "type": "session", "id": id }),
            serde_json::json!({
                "type": "message",
                "message": { "role": "user", "content": "问题" }
            })
        );
        std::fs::write(sessions_dir(workdir).join(format!("{}.jsonl", stem)), content).unwrap();
    }

    #[test]
    fn deletes_session_by_uuid_and_by_full_stem() {
        let stem = "2026-09-25T05-40-02-438Z_aaaabbbb";
        // 两种写法都指向同一个文件：界面拿到的是 header 里的 id，而文件名带时间戳前缀
        for key in ["aaaabbbb", stem] {
            let dir = temp_workdir("delete");
            write_session(&dir, stem, "aaaabbbb");
            delete_session(&dir, key).unwrap();
            assert!(session_file(&dir, "aaaabbbb").is_none(), "key={}", key);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn deleting_unknown_session_reports_not_found() {
        let dir = temp_workdir("delete-missing");
        assert_eq!(
            delete_session(&dir, "no-such-session").unwrap_err(),
            errors::PI_SESSION_NOT_FOUND
        );
        // 目录不存在时同样只是「找不到」，不当作内部错误
        let empty = temp_workdir("delete-no-dir");
        let _ = std::fs::remove_dir_all(&empty);
        assert_eq!(
            delete_session(&empty, "no-such-session").unwrap_err(),
            errors::PI_SESSION_NOT_FOUND
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
