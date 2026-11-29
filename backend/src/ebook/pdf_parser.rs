//! PDF 元数据提取。
//!
//! 只负责标题：PDF 没有可靠的章节结构，
//! 阅读器用的总页数来自 pdf.js。这里不再按文件内容猜页数与分组，避免同一事实两处计算。

use std::path::Path;

pub struct PdfParseResult {
    pub title: String,
}

pub fn parse_pdf(file_path: &Path) -> Result<PdfParseResult, String> {
    // 打开一次确认文件可读，标题取文件名
    std::fs::File::open(file_path).map_err(|e| e.to_string())?;

    let title = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown")
        .to_string();

    Ok(PdfParseResult { title })
}
