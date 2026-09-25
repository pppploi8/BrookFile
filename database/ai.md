# AI模块数据

AI 能力由宿主机上已安装的 **pi** CLI 提供，网盘侧**没有任何 AI 相关数据表**：不存供应商、不存模型、不存会话与消息。

## 数据库中的 AI 相关内容

仅一项：启用开关存于既有 `system_config` 表。

| key | 值 | 描述 |
|-----|-----|------|
| ai_enabled | `1` | 该行**存在即表示已启用**，删除即停用 |

启用状态为系统级全局配置，与账户无关（见 `api/ai.md` 接口 2）。

## 数据库之外的数据

| 数据 | 位置 | 说明 |
|------|------|------|
| 安装状态探测快照 | `{data_root}/ai-agents/detect.json` | 装没装、版本与可执行文件路径；**没有过期时间**，只有「重新读取状态」才重探 |
| 模型清单快照 | `{data_root}/ai-agents/models.cache.json` | 含 `agent_version` 与 `fetched_at`；从 pi 枚举后落盘，**不落库**。命中即返回，不起进程 |
| 业务空间工作目录 | `{data_root}/ai-agents/{safe(用户id:空间id)}/` | 一个业务空间一个目录，目录即 pi 的文件与工具权限边界；目录名带用户 id 保证隔离 |
| 会话与消息 | 由 pi 自持 | `{workdir}/pi-sessions/*.jsonl`（扁平 JSONL，首行 header 带会话 id 与 cwd） |
| 工具桥扩展 | `{workdir}/shim/index.ts` | pi 的原生 TypeScript 扩展，物化方式由 `api/ai.md` 的「配置物化与启动参数」定义 |
| 工具图片 | `{workdir}/images/` | 用户随消息发的截图按会话前缀命名（`user_<会话>_N.ext`），落盘后以原生图片附件随消息交给 pi，pi 自己会把图片存进会话转写；工具（如 PDF 页截图）产出的图片以 data URL 内联返回给 pi，不留孤儿文件 |

**旧版数据不迁移**：早前的 `ai_providers` / `ai_models` 表与 `users.ai_chat_path` 列在数据库迁移中删除（`SCHEMA_VERSION` 10），旧会话文件不再被读取。数据库损坏后，AI 侧的会话只需直接打开上述工作目录即可恢复。

## 迁移记录

| 版本 | 变更 |
|------|------|
| 10 | 删除 `ai_models`、`ai_providers` 表；移除 `users.ai_chat_path` 列。`users` 被 notebooks / shares / recycle_bin 等表以外键引用且连接开启了 `PRAGMA foreign_keys = ON`，无法用「建新表 → 拷数据 → 换名」重建，故用 `ALTER TABLE users DROP COLUMN`（元数据操作、不重建表） |
