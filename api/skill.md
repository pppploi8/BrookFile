# Skill CLI 接口

`/api/skill/*` 面向外部 Agent CLI。除 `auth/start`、`auth/poll` 与 `docs/*` 外，均需 `Authorization: Bearer <token>`；未初始化系统返回 `SYSTEM_NOT_INITIALIZED`，令牌无效返回 `UNAUTHORIZED`。接口统一 `POST` JSON（上传/应用包为 `multipart/form-data`），响应 `{ success, data }` 或 `{ success:false, fail_code }`。

CLI 每次请求携带 `X-BF-CLI-Version`（值为 cli.py 的 CLI_VERSION 常量）。服务端检测到版本不一致，或请求未携带版本头（旧版 CLI）时，在 JSON 响应顶层追加 `tips` 字段，并附加响应头 `X-BF-CLI-Update` 和 `X-BF-CLI-Notice: CLI script update available; redownload /ai/skill/cli.py`；内容为提示重新下载 `/ai/skill/cli.py` 覆盖当前脚本，CLI 将 `tips` 输出到 stdout。CLI_VERSION 独立于服务端版本，只在代码提交时按相对上一提交的 `cli.py` 功能变化与 SKILL_CLI_VERSION 同步递增一次；未提交的开发阶段不反复升级版本号，CLI 本身无变化时不修改。

## 授权

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/skill/auth/start` | `{ client_name }` | 生成 8 位设备码，有效期 10 分钟；返回 `code`、`verify_url`、`expires_in` |
| `/api/skill/auth/poll` | `{ code }` | 待授权返回 `status=pending`；批准返回 `status=approved`、`token`、`expires_at`；拒绝返回 `DEVICE_CODE_REJECTED` |
| `/api/skill/auth/logout` | `{}` | 吊销当前连接 |

设备授权页路由：`/ai/authorize?code=...`。授权时用户选择目录与记忆目录，权限随连接保存。

## 文件

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/skill/fs/roots` | `{}` | 已授权根与记忆目录 |
| `/api/skill/fs/list` | `{ path }` | 列目录；items 含 `name`、`path`、`type`、`size`、`mtime` |
| `/api/skill/fs/stat` | `{ path }` | 单文件/目录元信息 |
| `/api/skill/fs/read` | `{ path }` | 下载文件，返回二进制流，头 `X-BF-Name` |
| `/api/skill/fs/search` | `{ keyword, path, limit }` | 按名称/内容搜索，默认 50 条 |
| `/api/skill/fs/write` | `{ path, data, encoding }` | 写入/覆盖；`encoding` 支持 `utf8` 与 `base64` |
| `/api/skill/fs/mkdir` | `{ path }` | 建目录 |
| `/api/skill/fs/rename` | `{ path, name }` | 重命名 |
| `/api/skill/fs/move` | `{ from, to }` | 移动 |
| `/api/skill/fs/delete` | `{ paths: [...] }` | 删除到回收站；需要 `all` 权限 |

分块上传：

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/skill/fs/upload_start` | `{ path, size }` | 返回 `upload_id` |
| `/api/skill/fs/upload_chunk` | `{ upload_id, offset, data }` | `data` 为 base64；按偏移写入 |
| `/api/skill/fs/upload_complete` | `{ upload_id }` | 合并并落到目标路径 |

所有路径相对用户根目录；目录授权按最长前缀匹配，`readonly` 只能读，`readwrite` 可写，`all` 可删除。越权返回 `PATH_NOT_AUTHORIZED`，软链接逃逸返回 `PATH_INVALID`。

## 记忆

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/skill/memory/list` | `{}` | 返回 `{ items:[{ title, updated_at }] }`；主索引文件只存标题 |
| `/api/skill/memory/read` | `{ title }` | 返回 `{ title, content, chars, limit, over_limit, updated_at }`；内容完整返回，不截断 |
| `/api/skill/memory/write` | `{ title, content, tags? }` | 新建一条；标题唯一，重复返回 `MEMORY_TITLE_EXISTS`；满 50 条返回 `MEMORY_LIMIT_EXCEEDED`；正文超过 10000 字符返回 `MEMORY_CONTENT_TOO_LARGE` 且不写入 |
| `/api/skill/memory/edit` | `{ title, content, tags? }` | 按标题覆盖内容；不存在返回 `MEMORY_NOT_FOUND`；正文超过 10000 字符返回 `MEMORY_CONTENT_TOO_LARGE` 且不写入 |
| `/api/skill/memory/delete` | `{ title }` | 按标题删除；不存在返回 `MEMORY_NOT_FOUND` |
| `/api/skill/memory/search` | `{ keyword }` | 标题与内容搜索，返回标题与摘要 |

记忆目录未配置返回 `MEMORY_NOT_CONFIGURED`。记忆内容按纯文本处理，每条一个文件，`index.json` 只存标题与文件名；写入后可通过普通文件接口查看与备份。单条正文最多 10000 字符；写入和编辑使用临时文件原子替换，不会留下半截内容。CLI 写记忆必须用 `--file` 上传本地 UTF-8 文件，不接受 `--content`。

## 通知

`POST /api/skill/notify`：`{ title, body, level }`。来源固定为连接名，`level` 为 `info` / `warn` / `error`。同一来源每分钟最多 10 条，超限返回 `NOTIFY_RATE_LIMITED`；系统通知不受限。

## 应用

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/skill/app/list` | `{}` | 已上架应用列表；含 `app_id`、`name`、`version`、`form`、`enabled`、`dirs`、`bound_dirs`、`dir_ready` |
| `/api/skill/app/submit` | `multipart` 字段 `package`；可选 query `dev=1` | 提交新应用包，进入待上架；`dev=1` 创建 dev 会话并自动生成全局调试目录，保持未启动 |
| `/api/skill/app/update` | `multipart` 字段 `package` + `meta.json`；可选 query `dev=1` | 提交更新包到 `pending/`，等待管理员确认；`dev=1` 调试 `pending/`，自动生成全局调试目录 |
| `/api/skill/app/status` | `{ app_id }` | 返回上架状态、版本、待确认更新、dev 会话状态 |
| `/api/skill/app/dev/settings` | `{ app_id, ttl_minutes }` | 设置 dev 无访问休眠时间，1–1440 分钟 |
| `/api/skill/app/dev/status` | `{ app_id }` | 返回 `running`、`available`、`target`、`ttl_minutes`、`dirs`、`preview_url`；`dirs` 为自动生成的全局调试目录绝对路径 |
| `/api/skill/app/dev/close` | `{ app_id }` | 强制休眠；接口不可访问，包和数据保留 |
| `/api/skill/app/dev/resume` | `{ app_id }` | 用同一个包和同一个全局调试目录恢复 dev 会话；目录自动存在，不依赖 AI 授权目录 |
| `/api/skill/app/dev/clean` | `{ app_id }` | 主动清理 `dev-apps/<app_id>` 全局调试目录；运行中会先停止调试，保留调试包与会话，再次 resume 会重新生成空目录 |
| `/api/skill/app/dev/destroy` | `{ app_id }` | 删除 dev 包、会话、`dev-apps/<app_id>` 全局调试目录及调试数据记录；更新包场景只删 `pending/` |
| `/api/skill/app/source` | `{ app_id }` | 下载应用源码包（zip） |
| `/api/skill/app/logs` | `{ app_id, limit, cursor, level, source, user? }` | 增量拉取应用日志；普通连接只返回自己的记录，管理员可传 `user` 查看指定用户 |

CLI 支持 `app logs <app_id> --level error --source timer` 按级别和来源筛选。

应用包格式与清单校验见 `api/apps.md`。提交、更新、源码下载与隧道接入只对管理员连接开放，非管理员返回 `APP_FORBIDDEN`；`app status` 任意有效连接可查。

CLI 调试命令：`app submit <目录> --dev`、`app update <app_id> <目录> --dev`、`app dev status|close|resume|destroy|clean --app-id X`、`app dev settings --app-id X --ttl 30`、`app dev call --app-id X --method ping --body '{"k":1}'`；dev 隧道使用 `tunnel --app dev --name local --type http --upstream http://127.0.0.1:8123 --dev`。dev 页面地址为 `/ai/dev/<app_id>`，SDK 自动指向 `/api/dev-apps`。AI 和用户均可自由启动/关闭调试，不需要也不支持设置目录。全局调试数据保留 30 天；转正、接受或拒绝更新不清理数据，AI 可通过 `app dev clean` 主动清理；30 天未启用过调试由维护任务强制清理；`app dev destroy` 或管理员删除应用时立即清理。

## 皮肤

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/skill/skin/list` | `{}` | 列出全部皮肤，含线上/待确认版本与预览地址 |
| `/api/skill/skin/status` | `{ skin_id }` | 返回某皮肤线上/待确认包详情与预览路径 |
| `/api/skill/skin/submit` | `multipart` 字段 `package`（zip） | 上传或更新皮肤，写入全局 `skins/<skin_id>/pending/`；返回 `skin_id`、`status`（`pending`/`update_pending`）、`preview_url` |

皮肤包格式、CSS 框架与开发规范见 `api/skins.md`。提交只对管理员连接开放，否则返回 `SKIN_FORBIDDEN`。皮肤全局存储在 `skins/<skin_id>/`：已确认版本在根目录，待确认包在 `pending/`，旧版本备份在 `backup/`；当前启用的皮肤 id 记录在 `skins/state.json`。用户通过 `/skins/preview/<skin_id>?target=pending` 预览，确认后才会替换线上版本并自动备份旧版本；确认/放弃/启用/删除通过登录态管理员接口 `/api/skins/accept|reject|activate|delete` 和 `/api/skins/list|detail|state` 完成。CLI 命令：`skin list`、`skin submit <目录>`、`skin status --skin-id <id>`、`docs skin`。

## 文档

| 接口 | 说明 |
| --- | --- |
| `GET /ai/skill` | 安装说明 Markdown；内容以相对地址 `./SKILL.md`、`./cli.py` 指向同目录文件 |
| `GET /ai/skill/SKILL.md` | `SKILL.md` |
| `GET /ai/skill/cli.py` | `cli.py` 源码 |
| `GET /api/skill/docs/install` | 兼容旧地址的安装说明 Markdown |
| `GET /api/skill/docs/skill` | 兼容旧地址的 `SKILL.md` |
| `GET /api/skill/docs/app` | 应用开发文档 Markdown，仅供 `cli.py docs app` 读取 |
| `GET /api/skill/docs/skin` | 皮肤开发文档 Markdown，仅供 `cli.py docs skin` 读取 |
| `GET /api/skill/docs/cli` | 兼容旧地址的 `cli.py` 源码 |
| `GET /api/skill/docs/cli_download` | 兼容旧地址的 `cli.py` 附件下载 |

## 隧道

`GET /api/skill/tunnel` 升级 WebSocket，Bearer 认证；首帧可带 `{"app_id","name","dev":true}` 注册 dev 应用的通道，帧协议见 `api/apps.md` 的「CLI 隧道协议」。
