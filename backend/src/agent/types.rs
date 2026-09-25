//! 中间层的数据类型：探测结果、模型候选、会话元信息、归一化消息与事件流。
//!
//! 这些类型是 pi 的输出与网盘内部表示之间的唯一边界——上层（handlers）只认它们，
//! 不解析 pi 的原始 JSON。

use std::path::PathBuf;

use super::process::ProcessControl;

/// 工具集模式：由业务代码声明，不暴露到设置页。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolMode {
    /// 仅网盘自定义工具；内置文件 / 检索 / 命令工具全部关闭。
    ReadOnly,
    /// 自定义工具 + 基础文件工具（read / write / ls / grep）。
    FileEdit,
}

/// 探测结果。会原样落盘缓存，所以字段带 `#[serde(default)]` 以兼容旧快照。
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DetectResult {
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub version: Option<String>,
    /// 解析到的可执行文件路径，排查「装在哪」时用
    #[serde(default)]
    pub path: Option<String>,
}

/// 模型候选。`thinking_levels` 为 `None` 表示用固定集合（见 `pi::THINKING_LEVELS`）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModelOption {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_levels: Option<Vec<String>>,
    /// 所属分组（pi 的供应商 / 分区名）。同一个 id 可能来自不同分组，
    /// 界面据此把候选分栏展示。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// pi 给出的补充说明（描述文字 / 显示名），用于辨认 id 相近的候选。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// 该模型能否看图。`None` = pi 没有提供这项信息（界面按「未知」处理）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<bool>,
}

/// 归一化会话元信息。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionMeta {
    pub id: String,
    pub title: String,
    /// Unix 毫秒
    pub created_at: i64,
    pub updated_at: i64,
}

/// 归一化消息（角色取值：user / assistant / tool）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct NormalizedMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    /// 该条消息里的图片（data URL），从 pi 自己的转写里读回；没有图片时为空
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    pub created_at: i64,
}

/// 会话历史 + 该会话当前生效的模型 / 思考等级（用于界面回填）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoryResult {
    pub messages: Vec<NormalizedMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<String>,
}

/// 归一化事件：一次 `send` 产生一个事件流。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentEvent {
    /// 本轮会话 id（首次发送时为新会话）
    Session { id: String },
    TextDelta { text: String },
    ThinkingDelta { text: String },
    ToolStart { call_id: String, name: String, args_digest: Option<String> },
    ToolEnd { call_id: String, name: String, ok: bool },
    Usage { input: i64, output: i64, total: i64 },
    /// `detail` 尽量透传 pi 的原始报错
    Error { code: String, detail: Option<String> },
    Done { stop_reason: String },
}

/// 工具桥注入信息（环回地址 + 一次性 token + 空间 id）。
#[derive(Debug, Clone, Default)]
pub struct ToolBridgeInfo {
    pub base_url: String,
    pub token: String,
    pub space_id: String,
}

/// 一次 spawn 的全部入参。
#[derive(Debug, Clone)]
pub struct RunRequest {
    /// 业务空间工作目录（已 ensure 存在）
    pub workdir: PathBuf,
    /// 续聊的会话 id；None 表示新建会话
    pub session_id: Option<String>,
    /// 模型 id；None 表示不传参数、沿用它自己的默认模型
    pub model: Option<String>,
    /// 思考等级；None 表示不传参数
    pub thinking_level: Option<String>,
    /// 本轮用户文本
    pub message: String,
    /// 用户随本轮消息附带的截图（已落盘的**绝对路径**）。以附件参数随消息下发，
    /// 不进消息文本。
    pub images: Vec<PathBuf>,
    pub tool_mode: ToolMode,
    /// 该业务空间当前可用的自定义工具（为空表示该业务未接入工具）
    pub tool_defs: Vec<crate::ai::tools::ToolDef>,
    pub tool_bridge: Option<ToolBridgeInfo>,
}

/// 运行句柄：事件流 + 取消能力。
pub struct RunHandle {
    pub rx: tokio::sync::mpsc::Receiver<AgentEvent>,
    pub control: ProcessControl,
}

/// 会话标题派生：取用户自己写的第一段 → 折叠换行与连续空白 → 截断 40 字符。
///
/// 消息按「附件在前、正文在后」的顺序发给模型，因此取材前先把消息开头的**引用块**
/// （`[引用: <被引原文>]`）剥掉，否则标题会变成引用原文。截图不走消息正文（见
/// `handlers::agent::chat_send` 的 `images` 字段），不需要在这里处理。
/// 剥完取**第一段**——多段提问得到的是提问的第一段，与用户预期一致。
pub fn derive_title(text: &str) -> Option<String> {
    let folded = title_source(text)?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if folded.is_empty() {
        return None;
    }
    let mut out = String::new();
    for ch in folded.chars().take(40) {
        out.push(ch);
    }
    if folded.chars().count() > 40 {
        out.push('…');
    }
    Some(out)
}

/// 标题取材：剥掉引用块后取第一段文字；用户只发了引用、没写正文时，退回引用内容。
fn title_source(text: &str) -> Option<String> {
    let (body, quote) = strip_quotes(text);
    first_paragraph(body).or_else(|| quote.as_deref().and_then(first_paragraph))
}

/// 取第一段非空文字。
fn first_paragraph(text: &str) -> Option<String> {
    text.split("\n\n")
        .map(str::trim)
        .find(|para| !para.is_empty())
        .map(str::to_string)
}

/// 剥掉消息开头的引用块，返回（用户正文, 第一段引用内容）。
fn strip_quotes(text: &str) -> (&str, Option<String>) {
    let mut rest = text;
    let mut quote: Option<String> = None;
    while let Some((payload, r)) = quoted_block(rest.trim_start()) {
        if quote.is_none() && !payload.is_empty() {
            quote = Some(payload.to_string());
        }
        rest = r;
    }
    (rest, quote)
}

/// 剥掉开头的引用块 `[标签: <被引原文>]`，返回（引用内容, 其余部分）。
///
/// 结束位置找 `>]` 而不是 `]`——被引原文里出现 `]` 时不会提前截断。
fn quoted_block(text: &str) -> Option<(&str, &str)> {
    let (label, rest) = text.strip_prefix('[')?.split_once(": <")?;
    if !QUOTE_LABELS.contains(&label.trim()) {
        return None;
    }
    let close = rest.find(">]")?;
    Some((rest[..close].trim(), &rest[close + 2..]))
}

/// 引用块的标签（随界面语言）。
const QUOTE_LABELS: &[&str] = &["引用", "Quote"];

/// 无有效标题时的回退文案（取会话创建时间）。
pub fn fallback_title(created_at_ms: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_millis_opt(created_at_ms).single() {
        Some(t) => format!("新会话 · {}", t.format("%m-%d %H:%M")),
        None => "新会话".to_string(),
    }
}

/// 把 pi 的原始报错夹断到合理长度，避免把整段响应体塞给前端。
pub fn clip_detail(text: &str) -> String {
    let one_line = text.replace(['\r', '\n'], " ");
    let trimmed = one_line.trim();
    let mut out: String = trimmed.chars().take(300).collect();
    if trimmed.chars().count() > 300 {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_skips_quote_blocks() {
        // 引用块在前、用户正文在后：取用户的话
        assert_eq!(
            derive_title("[引用: <一段被引用的原文>]\n这段话是什么意思？"),
            Some("这段话是什么意思？".to_string())
        );
        // 多个引用块连着也能全部剥掉
        assert_eq!(
            derive_title("[引用: <原文一>]\n\n[引用: <原文二>]\n\n这段怎么理解？"),
            Some("这段怎么理解？".to_string())
        );
        // 界面语言为英文时的标记同样识别
        assert_eq!(
            derive_title("[Quote: <some text>]\nWhat does this mean?"),
            Some("What does this mean?".to_string())
        );
        // 载荷里出现的 `]` 不会提前截断（结束符是 `>]`）
        assert_eq!(
            derive_title("[引用: <数组 a[0] 是什么意思>]\n这里为什么越界？"),
            Some("这里为什么越界？".to_string())
        );
        // 正文里出现 `[` 开头的方括号不影响取材
        assert_eq!(
            derive_title("[2024] 年发生了什么？"),
            Some("[2024] 年发生了什么？".to_string())
        );
        // 多段提问取第一段
        assert_eq!(
            derive_title("这道题怎么做？\n\n补充：我只关心第三章。"),
            Some("这道题怎么做？".to_string())
        );
        // 只发了引用没写正文：用引用内容兜底
        assert_eq!(
            derive_title("[引用: <一段被引用的原文>]\n"),
            Some("一段被引用的原文".to_string())
        );
        // 单段折叠空白并截断
        assert_eq!(derive_title("  你好   世界  "), Some("你好 世界".to_string()));
        assert_eq!(derive_title("   "), None);
        assert_eq!(derive_title(&"字".repeat(41)).unwrap().chars().count(), 41);
    }
}
