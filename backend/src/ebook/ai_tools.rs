use std::path::Path;

use async_trait::async_trait;

use crate::ai::{AiToolContext, AiToolProvider, ToolDef, ToolResult};
use crate::database::Pool;
use crate::ebook::ebook_db::{ebook_meta_dir, BookRecord, EbookDb};
use crate::ebook::reading_notes::{
    book_assets_dir, book_notes_dir, extract_asset_refs, note_file_name, note_title,
};
use crate::ebook::{epub_parser, txt_parser};
use crate::models::UserModel;

const MAX_CHAPTER_CONTENT_CHARS: usize = 8000;
const MAX_SEARCH_HITS: usize = 20;
/// 未引用笔记时的统一拒绝措辞：不透露该笔记是否存在
const NOTE_NOT_REFERENCED: &str = "用户本次未引用该笔记";

pub struct EbookToolProvider {
    user_model: UserModel,
}

impl EbookToolProvider {
    pub fn new(pool: &Pool) -> Self {
        EbookToolProvider {
            user_model: UserModel::new(pool),
        }
    }

    /// 用户配置的电子书数据目录（相对用户根目录）
    fn ebook_path(&self, ctx: &AiToolContext) -> Result<String, String> {
        self.user_model
            .get_user_full(&ctx.user_id)
            .map_err(|e| e.to_string())?
            .and_then(|u| u.ebook_path)
            .filter(|p| !p.is_empty())
            .ok_or_else(|| "EBOOK_NOT_CONFIGURED".to_string())
    }

    /// 打开当前书籍的元数据库：返回 (数据库句柄, 数据目录, 书籍记录)
    fn open_book(&self, ctx: &AiToolContext) -> Result<(EbookDb, String, BookRecord), String> {
        let ebook_path = self.ebook_path(ctx)?;
        let db = EbookDb::open(Path::new(&ctx.root_path), &ebook_path)?;
        let book = db
            .get_book(&ctx.biz_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "BOOK_NOT_FOUND".to_string())?;
        Ok((db, ebook_path, book))
    }

    fn resolve_book(
        &self,
        ctx: &AiToolContext,
    ) -> Result<(std::path::PathBuf, String, String), String> {
        let (_db, ebook_path, book) = self.open_book(ctx)?;
        let source = Path::new(&ctx.root_path)
            .join(&ebook_path)
            .join(&book.source_path);
        Ok((source, book.format, ebook_path))
    }

    fn txt_chapter_texts(
        &self,
        source: &Path,
        ctx: &AiToolContext,
    ) -> Result<Vec<(String, String)>, String> {
        let ebook_path = self.ebook_path(ctx)?;

        let cache_path = ebook_meta_dir(Path::new(&ctx.root_path), &ebook_path)
            .join("cache")
            .join(format!("{}.txt", ctx.biz_id));
        if !cache_path.exists() {
            let encoding = txt_parser::detect_encoding(source)?;
            txt_parser::transcode_to_utf8(source, &encoding, &cache_path)?;
        }
        let content = std::fs::read_to_string(&cache_path).map_err(|e| e.to_string())?;
        let chapters = txt_parser::split_chapters(&content);
        // split_chapters 的偏移是 UTF-16 码元（与前端对齐），切片前需转换为字节偏移
        let targets: Vec<usize> = chapters.iter().map(|(_, off)| *off).collect();
        let byte_offsets = utf16_offsets_to_bytes(&content, targets);
        let mut texts = Vec::with_capacity(chapters.len());
        for (i, (title, _)) in chapters.iter().enumerate() {
            let start = byte_offsets[i];
            let end = byte_offsets.get(i + 1).copied().unwrap_or(content.len());
            texts.push((title.clone().unwrap_or_default(), content[start..end].to_string()));
        }
        Ok(texts)
    }

    fn epub_chapter_texts(source: &Path) -> Result<Vec<(String, String)>, String> {
        let parsed = epub_parser::parse_epub(source)?;
        Ok(parsed
            .chapters
            .into_iter()
            .map(|(title, html)| (title.unwrap_or_default(), strip_html(&html)))
            .collect())
    }

    fn chapter_texts(
        &self,
        source: &Path,
        format: &str,
        ctx: &AiToolContext,
    ) -> Result<Vec<(String, String)>, String> {
        match format {
            "txt" => self.txt_chapter_texts(source, ctx),
            "epub" => Self::epub_chapter_texts(source),
            _ => Err("该格式不支持文本读取，请使用截图引用".to_string()),
        }
    }

    /// 用户当前阅读位置：由阅读页回传界面上的位置标签与 0–1 阅读比例。
    /// 页面未打开或位置未知时返回 None，不影响书名等其它信息。
    async fn reading_position(&self, ctx: &AiToolContext) -> Option<serde_json::Value> {
        let bridge = ctx.page_query.as_ref()?;
        let raw = bridge
            .query(
                "reading_position",
                serde_json::json!({ "biz_id": ctx.biz_id }),
            )
            .await
            .ok()?;
        let reply: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let label = reply
            .get("label")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())?;
        Some(serde_json::json!({
            "label": label,
            "progress": reply.get("progress").and_then(|v| v.as_f64()),
        }))
    }

    /// 本次引用的笔记所在目录（`{root}/{ebook_path}/notes/{book_id}`）
    fn notes_dir(&self, ctx: &AiToolContext) -> Result<std::path::PathBuf, String> {
        let ebook_path = self.ebook_path(ctx)?;
        Ok(book_notes_dir(
            Path::new(&ctx.root_path),
            &ebook_path,
            &ctx.biz_id,
        ))
    }

    /// 笔记截图目录（`{root}/{ebook_path}/notes/{book_id}/assets`）
    fn assets_dir(&self, ctx: &AiToolContext) -> Result<std::path::PathBuf, String> {
        let ebook_path = self.ebook_path(ctx)?;
        Ok(book_assets_dir(
            Path::new(&ctx.root_path),
            &ebook_path,
            &ctx.biz_id,
        ))
    }

    /// 引用集合内的笔记路径。不在这轮引用里的名字一律拒绝，且措辞与「一篇都没引用」相同，
    /// 不透露该名字是否存在。
    fn referenced_note_path(
        &self,
        ctx: &AiToolContext,
        name: &str,
    ) -> Result<std::path::PathBuf, String> {
        let file_name = note_file_name(name);
        if !ctx.notes.iter().any(|n| n == &file_name) {
            return Err(NOTE_NOT_REFERENCED.to_string());
        }
        Ok(self.notes_dir(ctx)?.join(file_name))
    }
}

fn utf16_offsets_to_bytes(content: &str, targets: Vec<usize>) -> Vec<usize> {
    let mut result = vec![content.len(); targets.len()];
    let mut ti = 0usize;
    let mut u16_count = 0usize;
    for (byte_idx, ch) in content.char_indices() {
        while ti < targets.len() && u16_count >= targets[ti] {
            result[ti] = byte_idx;
            ti += 1;
        }
        if ti >= targets.len() {
            break;
        }
        u16_count += ch.len_utf16();
    }
    result
}

fn strip_html(html: &str) -> String {    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let text = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[async_trait]
impl AiToolProvider for EbookToolProvider {
    fn biz_type(&self) -> &str {
        "ebook"
    }

    /// 电子书只读：模型只能通过下面这些自定义工具读内容，不需要任何内置文件/命令工具。
    fn tool_mode(&self) -> crate::agent::ToolMode {
        crate::agent::ToolMode::ReadOnly
    }

    fn tool_definitions(&self) -> Vec<ToolDef> {
        vec![            ToolDef {
                name: "list_chapters".to_string(),
                description: "列出当前书籍的章节目录（章节序号从 1 开始）".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "required": []
                }),
            },
            ToolDef {
                name: "get_chapter_content".to_string(),
                description: "读取指定序号章节的正文内容（超长时截断）".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "chapter_no": {
                            "type": "integer",
                            "description": "章节序号，从 1 开始"
                        }
                    },
                    "required": ["chapter_no"]
                }),
            },
            ToolDef {
                name: "search_content".to_string(),
                description: "在书籍全文中搜索关键词，返回命中的章节与上下文片段".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "keyword": {
                            "type": "string",
                            "description": "要搜索的关键词"
                        }
                    },
                    "required": ["keyword"]
                }),
            },
            ToolDef {
                name: "get_reading_context".to_string(),
                description: "获取用户当前正在阅读的书籍与阅读位置：返回 book（书名、格式）与 position（label 为用户界面上显示的位置标签，如 PDF 的「121 / 297」、EPUB 的「34%」、TXT 的章节标签；progress 为 0–1 阅读比例）。用户提到「这本书」「当前在读什么」「我读到哪了」时先调用本工具；position 为 null 表示用户此刻不在阅读界面".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "required": []
                }),
            },
            ToolDef {
                name: "view_pdf_page".to_string(),
                description: "查看 PDF 指定页码的页面截图（仅 PDF 支持视觉查看）。page 省略时渲染用户当前正在阅读的页".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "page": {
                            "type": "integer",
                            "description": "页码，从 1 开始；省略表示当前阅读页"
                        }
                    },
                    "required": []
                }),
            },
            // 用户随消息引用的截图（阅读界面框选）不走工具：它以原生图片附件随消息下发
            ToolDef {
                name: "list_notes".to_string(),
                description: "列出用户本次随消息引用的阅读笔记（名称与修改时间）。用户没有引用任何笔记时返回提示语；笔记正文要用 get_note 读取".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "required": []
                }),
            },
            ToolDef {
                name: "get_note".to_string(),
                description: "读取用户本次引用的某一篇阅读笔记的正文（超长时截断）。只能读取用户本次引用的笔记".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": {
                            "type": "string",
                            "description": "笔记名称，与 list_notes 返回的一致（可省略 .md）"
                        }
                    },
                    "required": ["name"]
                }),
            },
            ToolDef {
                name: "view_note_image".to_string(),
                description: "查看用户本次引用的某一篇阅读笔记里的截图内容。笔记正文里的截图只是短引用、看不到画面，需要看图时调用本工具；index 按截图在正文中出现的先后顺序编号".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "name": {
                            "type": "string",
                            "description": "笔记名称，与 list_notes 返回的一致（可省略 .md）"
                        },
                        "index": {
                            "type": "integer",
                            "description": "截图序号，从 1 开始；省略表示第 1 张"
                        }
                    },
                    "required": ["name"]
                }),
            },
        ]
    }

    async fn execute(
        &self,
        ctx: &AiToolContext,
        name: &str,
        arguments: &str,
    ) -> Result<ToolResult, String> {
        let args: serde_json::Value =
            serde_json::from_str(arguments).map_err(|_| "工具参数不是合法 JSON".to_string())?;

        match name {
            "list_chapters" => {
                let (source, format, _) = self.resolve_book(ctx)?;
                let texts = self.chapter_texts(&source, &format, ctx)?;
                let mut lines = Vec::with_capacity(texts.len());
                for (i, (title, content)) in texts.iter().enumerate() {
                    let title = if title.is_empty() {
                        content.chars().take(20).collect::<String>()
                    } else {
                        title.clone()
                    };
                    lines.push(format!("{}. {}", i + 1, title));
                }
                Ok(ToolResult::text(if lines.is_empty() {
                    "该书没有识别到章节".to_string()
                } else {
                    lines.join("\n")
                }))
            }
            "get_chapter_content" => {
                let chapter_no = args
                    .get("chapter_no")
                    .and_then(|v| v.as_i64())
                    .ok_or("缺少 chapter_no 参数")?;
                if chapter_no < 1 {
                    return Err("chapter_no 必须从 1 开始".to_string());
                }
                let (source, format, _) = self.resolve_book(ctx)?;
                let texts = self.chapter_texts(&source, &format, ctx)?;
                let text = texts
                    .get((chapter_no - 1) as usize)
                    .map(|(_, content)| content.clone())
                    .ok_or("章节序号超出范围")?;
                let mut result = text;
                if result.chars().count() > MAX_CHAPTER_CONTENT_CHARS {
                    result = result.chars().take(MAX_CHAPTER_CONTENT_CHARS).collect();
                    result.push_str("\n…（内容过长已截断）");
                }
                Ok(ToolResult::text(result))
            }
            "search_content" => {
                let keyword = args
                    .get("keyword")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .ok_or("缺少 keyword 参数")?;
                let (source, format, _) = self.resolve_book(ctx)?;
                let texts = self.chapter_texts(&source, &format, ctx)?;
                let mut hits: Vec<String> = Vec::new();
                for (i, (title, content)) in texts.iter().enumerate() {
                    let mut from = 0;
                    while let Some(pos) = content[from..].find(keyword) {
                        let abs = from + pos;
                        let start = content
                            .char_indices()
                            .map(|(b, _)| b)
                            .take_while(|b| *b <= abs)
                            .count();
                        let snippet: String = content
                            .chars()
                            .skip(start.saturating_sub(30))
                            .take(80)
                            .collect();
                        let title = if title.is_empty() {
                            format!("第 {} 章", i + 1)
                        } else {
                            title.clone()
                        };
                        hits.push(format!(
                            "[第 {} 章 {}] …{}…",
                            i + 1,
                            title,
                            snippet.replace('\n', " ")
                        ));
                        if hits.len() >= MAX_SEARCH_HITS {
                            break;
                        }
                        from = abs + keyword.len();
                    }
                    if hits.len() >= MAX_SEARCH_HITS {
                        hits.push("…（命中过多，已截断）".to_string());
                        break;
                    }
                }
                Ok(ToolResult::text(if hits.is_empty() {
                    format!("未找到关键词「{}」", keyword)
                } else {
                    hits.join("\n")
                }))
            }
            "get_reading_context" => {
                let (_db, _, book) = self.open_book(ctx)?;
                let position = self.reading_position(ctx).await;
                serde_json::to_string(&serde_json::json!({
                    "book": { "title": book.title, "format": book.format },
                    "position": position,
                }))
                .map(ToolResult::text)
                .map_err(|e| e.to_string())
            }
            "view_pdf_page" => {
                let (_, format, _) = self.resolve_book(ctx)?;
                if format != "pdf" {
                    return Err("该格式不支持页面截图，仅 PDF 支持".to_string());
                }
                let bridge = ctx
                    .page_query
                    .as_ref()
                    .ok_or("当前界面不支持页面查询")?;
                let mut params = serde_json::json!({ "biz_id": ctx.biz_id });
                if let Some(p) = args.get("page").and_then(|v| v.as_i64()) {
                    if p < 1 {
                        return Err("page 必须为正整数".to_string());
                    }
                    params["page"] = serde_json::json!(p);
                }
                // page 缺省时由页面回传其当前阅读页；应答格式为 JSON {page, total, image}
                let raw = bridge.query("pdf_page", params).await?;
                let reply: serde_json::Value = serde_json::from_str(&raw)
                    .map_err(|_| "页面回传数据格式错误".to_string())?;
                let page = reply["page"].as_i64().ok_or("页面回传缺少页码")?;
                let image = reply["image"].as_str().ok_or("页面回传缺少截图")?;
                let dir = ctx.image_dir.as_ref().ok_or("图片存储不可用")?;
                let name = crate::ai::save_image(dir, &ctx.session_id, image)?;
                let content = match reply["total"].as_i64() {
                    Some(total) if total > 0 => format!("已渲染第 {} / {} 页截图", page, total),
                    _ => format!("已渲染第 {} 页截图", page),
                };
                Ok(ToolResult {
                    content,
                    images: vec![name],
                })
            }
            "list_notes" => {
                if ctx.notes.is_empty() {
                    return Ok(ToolResult::text("用户本次未引用笔记".to_string()));
                }
                let dir = self.notes_dir(ctx)?;
                let mut lines = Vec::with_capacity(ctx.notes.len());
                for name in &ctx.notes {
                    let label = note_title(name);
                    let path = dir.join(name);
                    if !path.is_file() {
                        lines.push(format!("{}（文件不存在）", label));
                        continue;
                    }
                    let stamp = path
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .map(|t| {
                            let dt: chrono::DateTime<chrono::Local> = t.into();
                            dt.format("%Y-%m-%d %H:%M").to_string()
                        })
                        .unwrap_or_else(|| "时间未知".to_string());
                    lines.push(format!("{}（{}）", label, stamp));
                }
                Ok(ToolResult::text(lines.join("\n")))
            }
            "get_note" => {
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .ok_or("缺少 name 参数")?;
                let path = self.referenced_note_path(ctx, name)?;
                if !path.is_file() {
                    return Err("笔记文件不存在".to_string());
                }
                // 正文里的截图本就是短路径引用，原样返回即可，不需要剥离图片
                let full = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                // 截图数量要在截断前数，否则正文过长时正文里的引用会被一起截掉
                let shots = extract_asset_refs(&full).len();
                let mut result = full;
                if result.chars().count() > MAX_CHAPTER_CONTENT_CHARS {
                    result = result.chars().take(MAX_CHAPTER_CONTENT_CHARS).collect();
                    result.push_str("\n…（内容过长已截断）");
                }
                if shots > 0 {
                    result.push_str(&format!(
                        "\n\n（本笔记含 {} 张截图，可用 view_note_image 查看）",
                        shots
                    ));
                }
                Ok(ToolResult::text(result))
            }
            "view_note_image" => {
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .ok_or("缺少 name 参数")?;
                // 与 get_note 走同一道放行：只有本轮引用过的笔记才认，不在集合内不透露其是否存在
                let path = self.referenced_note_path(ctx, name)?;
                if !path.is_file() {
                    return Err("笔记文件不存在".to_string());
                }
                let label = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(note_title)
                    .unwrap_or_else(|| name.to_string());
                let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let assets = extract_asset_refs(&content);
                if assets.is_empty() {
                    return Err(format!("《{}》里没有截图", label));
                }
                let index = match args.get("index").and_then(|v| v.as_i64()) {
                    Some(i) if i < 1 => return Err("index 必须从 1 开始".to_string()),
                    Some(i) => i as usize,
                    None => 1,
                };
                let total = assets.len();
                let asset = assets
                    .get(index - 1)
                    .ok_or_else(|| format!("《{}》共 {} 张截图，index 超出范围", label, total))?;
                let bytes = std::fs::read(self.assets_dir(ctx)?.join(asset))
                    .map_err(|_| "截图文件不存在".to_string())?;
                let ext = asset.rsplit_once('.').map(|(_, e)| e).unwrap_or("png");
                let dir = ctx.image_dir.as_ref().ok_or("图片存储不可用")?;
                let saved =
                    crate::ai::save_image_bytes(dir, &format!("note_{}", ctx.biz_id), ext, &bytes)?;
                Ok(ToolResult {
                    content: format!("《{}》第 {} / {} 张截图", label, index, total),
                    images: vec![saved],
                })
            }
            _ => Err(format!("未知工具: {}", name)),
        }
    }
}
