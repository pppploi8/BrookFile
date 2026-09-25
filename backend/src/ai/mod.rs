//! 业务侧 AI 工具的注册与执行。
//!
//! 这里只负责「业务工具是什么、怎么执行」；至于这些工具如何被宿主机上的 Agent 调用，
//! 由 `crate::agent` 负责（物化 shim + 工具桥）。

pub mod images;
pub mod tools;

pub use images::{read_image_data_url, save_image, save_image_bytes};
pub use tools::{
    resolve_page_query, AiToolContext, AiToolProvider, AiToolRegistry, PageQueryBridge, ToolDef,
    ToolResult,
};
