use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

pub const APP_API_VERSION: u32 = 1;
pub const MAX_SVG_ICON_BYTES: usize = 64 * 1024;
pub const MAX_IMAGE_ICON_BYTES: usize = 512 * 1024;

pub fn icon_extension(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        Some("svg")
    } else if lower.ends_with(".png") {
        Some("png")
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        Some("jpg")
    } else if lower.ends_with(".webp") {
        Some("webp")
    } else if lower.ends_with(".gif") {
        Some("gif")
    } else {
        None
    }
}

pub fn icon_max_bytes(path: &str) -> Option<usize> {
    let ext = icon_extension(path)?;
    Some(if ext == "svg" { MAX_SVG_ICON_BYTES } else { MAX_IMAGE_ICON_BYTES })
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct TunnelDecl {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub r#type: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct DirDecl {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub required: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct EntryDecl {
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub method: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct LifecycleDecl {
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub stop: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct BackgroundDecl {
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub module: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct TimerDecl {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub schedule: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub method: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct FileHookDecl {
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub method: String,
    /// 留空表示 create/update/delete/rename 全部监听。
    #[serde(default)]
    pub events: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CliDecl {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct OpenApiDecl {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ExportDecl {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ProgramDecl {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub command: String,
    #[serde(default = "default_true")]
    pub required: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct WidgetDecl {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub settings: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub min_width: Option<u32>,
    #[serde(default)]
    pub min_height: Option<u32>,
    #[serde(default)]
    pub max_width: Option<u32>,
    #[serde(default)]
    pub max_height: Option<u32>,
    #[serde(default)]
    pub actions: Vec<String>,
}

impl WidgetDecl {
    pub fn min_width(&self) -> u32 {
        self.min_width.unwrap_or(1)
    }

    pub fn min_height(&self) -> u32 {
        self.min_height.unwrap_or(1)
    }

    pub fn max_width(&self) -> u32 {
        self.max_width.unwrap_or(8)
    }

    pub fn max_height(&self) -> u32 {
        self.max_height.unwrap_or(8)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Permissions {
    #[serde(default)]
    pub notify: bool,
    #[serde(default)]
    pub udp: bool,
    #[serde(default)]
    pub process: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Manifest {
    #[serde(default)]
    pub api: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: String,
    /// 值域：`static`（页面）/ `tunnel`（通道）
    #[serde(default)]
    pub form: String,
    #[serde(default)]
    pub tunnels: Vec<TunnelDecl>,
    #[serde(default)]
    pub dirs: Vec<DirDecl>,
    #[serde(default)]
    pub programs: Vec<ProgramDecl>,
    #[serde(default)]
    pub widgets: Vec<WidgetDecl>,
    #[serde(default)]
    pub entry: EntryDecl,
    #[serde(default)]
    pub page: String,
    /// 值域：`full`（全屏）/ `embedded`（局部）
    #[serde(default)]
    pub render: String,
    #[serde(default)]
    pub lifecycle: Option<LifecycleDecl>,
    #[serde(default)]
    pub background: Option<BackgroundDecl>,
    #[serde(default)]
    pub timers: Vec<TimerDecl>,
    /// 监听绑定目录内的文件变化，命中后调用脚本导出函数。
    #[serde(default, alias = "fileHooks")]
    pub file_hooks: Vec<FileHookDecl>,
    #[serde(default)]
    pub cli: Vec<CliDecl>,
    /// 对外暴露的 HTTP API，由用户创建 key 后按方法授权。
    #[serde(default)]
    pub openapi: Vec<OpenApiDecl>,
    /// 对外暴露给其他应用的函数
    #[serde(default)]
    pub exports: Vec<ExportDecl>,
    /// 依赖的其他应用 app_id，只有声明后才能调用其 exports
    #[serde(default)]
    pub imports: Vec<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub permissions: Permissions,
}

fn relative_ok(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains("..")
        && !path.contains('\\')
        && !path.contains('\0')
}

fn valid_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn valid_key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn valid_app_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

impl Manifest {
    pub fn render_mode(&self) -> &str {
        if self.render == "full" {
            "full"
        } else {
            "embedded"
        }
    }

    /// 校验 app.json；返回全部错误，便于 CLI 一次报全。
    pub fn validate(&self, app_dir: &Path) -> Vec<String> {
        let mut errors: Vec<String> = Vec::new();
        if self.api != APP_API_VERSION {
            errors.push(format!("api 必须为 {}", APP_API_VERSION));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 32 {
            errors.push("name 必填且不超过 32 个字符".to_string());
        }
        if !is_semver(&self.version) {
            errors.push("version 必须形如 1.0.0".to_string());
        }
        if self.form != "static" && self.form != "tunnel" {
            errors.push("form 只能是 static 或 tunnel".to_string());
        }
        if !self.render.is_empty() && self.render != "full" && self.render != "embedded" {
            errors.push("render 只能是 full 或 embedded".to_string());
        }
        if !self.page.is_empty() && !relative_ok(&self.page) {
            errors.push("page 必须是包内相对路径".to_string());
        }
        if self.icon.trim().is_empty() {
            errors.push("icon 必填".to_string());
        } else if !relative_ok(&self.icon) || icon_extension(&self.icon).is_none() {
            errors.push("icon 必须是包内 SVG 或 PNG/JPEG/WebP/GIF 相对路径".to_string());
        } else if !app_dir.join(&self.icon).is_file() {
            errors.push(format!("icon 不存在：{}", self.icon));
        } else if let (Some(max), Ok(meta)) = (icon_max_bytes(&self.icon), std::fs::metadata(app_dir.join(&self.icon))) {
            if meta.len() as usize > max {
                errors.push(format!("icon 文件过大：{}", self.icon));
            }
        }
        if self.form == "static" {
            if self.page.is_empty() {
                errors.push("页面形态必须声明 page".to_string());
            } else if !app_dir.join(&self.page).is_file() {
                errors.push(format!("page 不存在：{}", self.page));
            }
        }
        if self.entry.script.is_empty() || self.entry.method.is_empty() {
            errors.push("entry.script 与 entry.method 必填".to_string());
        } else if !relative_ok(&self.entry.script) {
            errors.push("entry.script 必须是包内相对路径".to_string());
        } else if !app_dir.join(&self.entry.script).is_file() {
            errors.push(format!("entry.script 不存在：{}", self.entry.script));
        }
        if !valid_identifier(&self.entry.method) {
            errors.push("entry.method 必须是合法函数名".to_string());
        }

        let mut dir_keys: HashSet<&str> = HashSet::new();
        if self.dirs.len() > 8 {
            errors.push("dirs 最多 8 项".to_string());
        }
        for dir in &self.dirs {
            if !valid_key(&dir.key) {
                errors.push(format!("dirs.key 非法：{}", dir.key));
            }
            if dir.name.trim().is_empty() || dir.name.chars().count() > 16 {
                errors.push(format!("dirs.name 必填且不超过 16 字：{}", dir.key));
            }
            if !dir_keys.insert(&dir.key) {
                errors.push(format!("dirs.key 重复：{}", dir.key));
            }
        }

        let mut file_hook_names: HashSet<String> = HashSet::new();
        if self.file_hooks.len() > 16 {
            errors.push("file_hooks 最多 16 项".to_string());
        }
        for hook in &self.file_hooks {
            if !valid_key(&hook.dir) || !dir_keys.contains(hook.dir.as_str()) {
                errors.push(format!("file_hooks.dir 必须是已声明的 dirs.key：{}", hook.dir));
            }
            if hook.script.is_empty() || !relative_ok(&hook.script) {
                errors.push(format!("file_hooks.script 必须是包内相对路径：{}", hook.script));
            } else if !app_dir.join(&hook.script).is_file() {
                errors.push(format!("file_hooks.script 不存在：{}", hook.script));
            }
            if !valid_identifier(&hook.method) {
                errors.push(format!("file_hooks.method 必须是合法函数名：{}", hook.method));
            }
            if !file_hook_names.insert(format!("{}:{}", hook.dir, hook.method)) {
                errors.push(format!("file_hooks 的 dir + method 重复：{}:{}", hook.dir, hook.method));
            }
            let mut events: HashSet<&str> = HashSet::new();
            for event in &hook.events {
                if !matches!(event.as_str(), "create" | "update" | "delete" | "rename") {
                    errors.push(format!("file_hooks.events 只能是 create/update/delete/rename：{}", event));
                }
                if !events.insert(event.as_str()) {
                    errors.push(format!("file_hooks.events 重复：{}", event));
                }
            }
        }

        let mut tunnel_names: HashSet<&str> = HashSet::new();
        if self.form == "tunnel" && self.tunnels.is_empty() {
            errors.push("通道形态必须至少声明一个 tunnel".to_string());
        }
        for tunnel in &self.tunnels {
            if !valid_key(&tunnel.name) {
                errors.push(format!("tunnels.name 非法：{}", tunnel.name));
            }
            if !tunnel_names.insert(&tunnel.name) {
                errors.push(format!("tunnels.name 重复：{}", tunnel.name));
            }
            if !matches!(tunnel.r#type.as_str(), "http" | "ws" | "tcp") {
                errors.push(format!("tunnels.type 只能是 http/ws/tcp：{}", tunnel.name));
            }
        }

        if let Some(lifecycle) = &self.lifecycle {
            for (field, value) in [("start", &lifecycle.start), ("stop", &lifecycle.stop)] {
                if !value.is_empty() && !valid_identifier(value) {
                    errors.push(format!("lifecycle.{} 必须是合法函数名", field));
                }
            }
        }

        if let Some(background) = &self.background {
            if background.script.is_empty() || !relative_ok(&background.script) {
                errors.push("background.script 必须是包内相对路径".to_string());
            } else if !app_dir.join(&background.script).is_file() {
                errors.push(format!("background.script 不存在：{}", background.script));
            }
        }

        let mut timer_names: HashSet<&str> = HashSet::new();
        if self.timers.len() > 16 {
            errors.push("timers 最多 16 项".to_string());
        }
        for timer in &self.timers {
            if !valid_key(&timer.name) {
                errors.push(format!("timers.name 非法：{}", timer.name));
            }
            if !timer_names.insert(&timer.name) {
                errors.push(format!("timers.name 重复：{}", timer.name));
            }
            if crate::apps::cron::Cron::parse(&timer.schedule).is_none() {
                errors.push(format!("timers.schedule 非法（六段 cron）：{}", timer.schedule));
            }
            if timer.script.is_empty() || !relative_ok(&timer.script) {
                errors.push(format!("timers.script 必须是包内相对路径：{}", timer.name));
            } else if !app_dir.join(&timer.script).is_file() {
                errors.push(format!("timers.script 不存在：{}", timer.script));
            }
            if !valid_identifier(&timer.method) {
                errors.push(format!("timers.method 必须是合法函数名：{}", timer.name));
            }
        }

        let mut cli_names: HashSet<&str> = HashSet::new();
        if self.cli.len() > 32 {
            errors.push("cli 最多 32 项".to_string());
        }
        for item in &self.cli {
            if !valid_identifier(&item.name) {
                errors.push(format!("cli.name 必须是合法函数名：{}", item.name));
            }
            if !cli_names.insert(&item.name) {
                errors.push(format!("cli.name 重复：{}", item.name));
            }
            if item.description.trim().is_empty() || item.description.chars().count() > 120 {
                errors.push(format!("cli.description 必填且不超过 120 字：{}", item.name));
            }
            if item.input.chars().count() > 400 {
                errors.push(format!("cli.input 不超过 400 字：{}", item.name));
            }
        }

        let mut openapi_names: HashSet<&str> = HashSet::new();
        if self.openapi.len() > 32 {
            errors.push("openapi 最多 32 项".to_string());
        }
        for item in &self.openapi {
            if !valid_identifier(&item.name) {
                errors.push(format!("openapi.name 必须是合法函数名：{}", item.name));
            }
            if !openapi_names.insert(&item.name) {
                errors.push(format!("openapi.name 重复：{}", item.name));
            }
            if !item.title.trim().is_empty() && item.title.chars().count() > 40 {
                errors.push(format!("openapi.title 不超过 40 字：{}", item.name));
            }
            if item.description.trim().is_empty() || item.description.chars().count() > 120 {
                errors.push(format!("openapi.description 必填且不超过 120 字：{}", item.name));
            }
            if item.input.chars().count() > 400 {
                errors.push(format!("openapi.input 不超过 400 字：{}", item.name));
            }
        }

        for module in &self.requires {
            if !matches!(module.as_str(), "fs" | "sqlite" | "text" | "http" | "notify" | "push" | "channel" | "background" | "hash" | "log" | "ws" | "udp" | "process") {
                errors.push(format!("requires 含未定义模块：{}", module));
            }
        }

        if self.programs.len() > 8 {
            errors.push("programs 最多 8 项".to_string());
        }
        let mut program_keys = HashSet::new();
        for program in &self.programs {
            if !valid_key(&program.key) {
                errors.push(format!("programs.key 非法：{}", program.key));
            } else if !program_keys.insert(&program.key) {
                errors.push(format!("programs.key 重复：{}", program.key));
            }
            if program.name.trim().is_empty() || program.name.chars().count() > 40 {
                errors.push(format!("programs.name 必填且不超过 40 字：{}", program.key));
            }
            if program.command.trim().is_empty()
                || program.command.len() > 128
                || program.command.contains('/')
                || program.command.contains('\\')
                || program.command.contains('\0')
            {
                errors.push(format!("programs.command 非法：{}", program.key));
            }
        }

        if self.exports.len() > 32 {
            errors.push("exports 最多 32 项".to_string());
        }
        let mut export_names: HashSet<&str> = HashSet::new();
        for item in &self.exports {
            if !valid_identifier(&item.name) {
                errors.push(format!("exports.name 必须是合法函数名：{}", item.name));
            }
            if !export_names.insert(&item.name) {
                errors.push(format!("exports.name 重复：{}", item.name));
            }
            if item.description.trim().is_empty() || item.description.chars().count() > 120 {
                errors.push(format!("exports.description 必填且不超过 120 字：{}", item.name));
            }
        }

        if self.widgets.len() > 16 {
            errors.push("widgets 最多 16 项".to_string());
        }
        let mut widget_ids: HashSet<String> = HashSet::new();
        for widget in &self.widgets {
            if !valid_key(&widget.id) {
                errors.push(format!("widgets.id 非法：{}", widget.id));
            }
            if !widget_ids.insert(widget.id.clone()) {
                errors.push(format!("widgets.id 重复：{}", widget.id));
            }
            if widget.name.trim().is_empty() || widget.name.chars().count() > 32 {
                errors.push(format!("widgets.name 必填且不超过 32 字：{}", widget.id));
            }
            if widget.description.chars().count() > 120 {
                errors.push(format!("widgets.description 不超过 120 字：{}", widget.id));
            }
            if !relative_ok(&widget.entry) {
                errors.push(format!("widgets.entry 必须是包内相对路径：{}", widget.id));
            } else if !app_dir.join(&widget.entry).is_file() {
                errors.push(format!("widgets.entry 不存在：{}", widget.entry));
            }
            if !widget.settings.is_empty() {
                if !relative_ok(&widget.settings) {
                    errors.push(format!("widgets.settings 必须是包内相对路径：{}", widget.id));
                } else if !app_dir.join(&widget.settings).is_file() {
                    errors.push(format!("widgets.settings 不存在：{}", widget.settings));
                }
            }
            let size_ok = (1..=8).contains(&widget.width) && (1..=8).contains(&widget.height);
            if !size_ok {
                errors.push(format!("widgets 宽高必须在 1-8 之间：{}", widget.id));
                continue;
            }
            let min_w = widget.min_width();
            let min_h = widget.min_height();
            let max_w = widget.max_width();
            let max_h = widget.max_height();
            if min_w < 1 || max_w > 8 || min_w > widget.width || widget.width > max_w {
                errors.push(format!("widgets 宽度范围非法：{}", widget.id));
            }
            if min_h < 1 || max_h > 8 || min_h > widget.height || widget.height > max_h {
                errors.push(format!("widgets 高度范围非法：{}", widget.id));
            }
            if widget.actions.len() > 16 {
                errors.push(format!("widgets.actions 最多 16 项：{}", widget.id));
            }
            let mut action_names: HashSet<String> = HashSet::new();
            for action in &widget.actions {
                if !valid_identifier(action) {
                    errors.push(format!("widgets.actions 必须是合法函数名：{}:{}", widget.id, action));
                } else if !action_names.insert(action.clone()) {
                    errors.push(format!("widgets.actions 重复：{}:{}", widget.id, action));
                }
            }
        }

        if self.imports.len() > 16 {
            errors.push("imports 最多 16 项".to_string());
        }
        let mut import_ids: HashSet<&str> = HashSet::new();
        for app_id in &self.imports {
            if !valid_app_id(app_id) {
                errors.push(format!("imports 含非法 app_id：{}", app_id));
            }
            if !import_ids.insert(app_id) {
                errors.push(format!("imports.app_id 重复：{}", app_id));
            }
        }

        errors
    }
}

fn is_semver(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}
