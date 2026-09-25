//! 每空间物化点：把网盘自定义工具以 pi 的原生扩展方式落到工作目录。
//!
//! shim 的业务无关性：它只负责把 pi 的工具调用翻译成对工具桥
//! `POST /api/ai/tool/call` 的 HTTP 请求，不承载任何业务逻辑。

use std::path::{Path, PathBuf};

use crate::ai::tools::ToolDef;

const SHIM_DIR: &str = "shim";

pub fn extension_path(workdir: &Path) -> PathBuf {
    workdir.join(SHIM_DIR).join("index.ts")
}

pub fn purge(workdir: &Path) {
    let dir = workdir.join(SHIM_DIR);
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 生成 pi 的 TypeScript 扩展。
///
/// 工具清单在物化时静态写入（该空间可用工具在会话期内不变），运行时只需回调工具桥。
pub fn materialize(workdir: &Path, defs: &[ToolDef]) -> Result<(), String> {
    let path = extension_path(workdir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建 shim 目录失败: {}", e))?;
    }
    let tools_json = serde_json::to_string(&defs).map_err(|e| e.to_string())?;
    let source = TEMPLATE.replace("__BF_TOOLS__", &tools_json);
    std::fs::write(&path, source).map_err(|e| format!("写入 pi 扩展失败: {}", e))?;
    Ok(())
}

/// 只做类型导入（编译期擦除），避免运行时依赖解析。
const TEMPLATE: &str = r#"// 由网盘自动生成，请勿手工修改。
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

const BASE = process.env.BF_AGENT_BASE ?? "";
const TOKEN = process.env.BF_AGENT_TOKEN ?? "";

const TOOLS: { name: string; description: string; parameters: unknown }[] = __BF_TOOLS__;

async function callBridge(name: string, args: unknown): Promise<{ content: unknown[]; details: unknown }> {
  if (!BASE || !TOKEN) {
    return { content: [{ type: "text", text: "工具桥不可用" }], details: {} };
  }
  try {
    const res = await fetch(`${BASE}/api/ai/tool/call`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-BF-Agent-Token": TOKEN },
      body: JSON.stringify({ name, arguments: args ?? {} }),
    });
    const json: any = await res.json();
    if (!json || json.success !== true) {
      const code = json && json.fail_code ? json.fail_code : String(res.status);
      return { content: [{ type: "text", text: `工具执行失败: ${code}` }], details: {} };
    }
    const content: unknown[] = [{ type: "text", text: String(json.result ?? "") }];
    if (Array.isArray(json.images)) {
      for (const img of json.images) {
        if (typeof img === "string" && img.startsWith("data:")) {
          const comma = img.indexOf(",");
          const meta = img.slice(5, comma);
          const data = img.slice(comma + 1);
          content.push({ type: "image", data, mimeType: meta.split(";")[0] });
        }
      }
    }
    return { content, details: {} };
  } catch (e) {
    return { content: [{ type: "text", text: `工具调用异常: ${String(e)}` }], details: {} };
  }
}

export default function (pi: ExtensionAPI) {
  for (const t of TOOLS) {
    pi.registerTool({
      name: t.name,
      label: t.name,
      description: t.description,
      parameters: t.parameters as any,
      async execute(_toolCallId: string, params: unknown) {
        return callBridge(t.name, params);
      },
    });
  }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_embeds_tools() {
        let dir = std::env::temp_dir().join("bf-shim-test");
        let _ = std::fs::remove_dir_all(&dir);
        let defs = vec![ToolDef {
            name: "bf_demo".to_string(),
            description: "示例".to_string(),
            parameters: serde_json::json!({"type":"object","properties":{}}),
        }];
        materialize(&dir, &defs).unwrap();
        let src = std::fs::read_to_string(extension_path(&dir)).unwrap();
        assert!(src.contains("bf_demo"));
        assert!(!src.contains("__BF_TOOLS__"));
        purge(&dir);
        assert!(!extension_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
