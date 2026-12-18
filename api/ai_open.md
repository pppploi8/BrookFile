# AI 开放接口

所有接口统一 `POST`，请求体 JSON，响应 `{ "success": true, "data": ... }` 或 `{ "success": false, "fail_code": "..." }`。除特别说明外，均需登录会话；仅管理员接口额外要求管理员身份。

## 连接管理

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/connections/list` | `{}` | 列出当前用户的连接：`id`、`clientName`、`expiresDays`、`lastUsed`、`status` |
| `/api/ai/connections/update` | `{ id, expires_days }` | 修改有效期；`0` 表示长期有效 |
| `/api/ai/connections/delete` | `{ id }` | 吊销并删除连接，关联活动记录级联删除 |

## 目录授权与设备授权

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/access/get` | `{}` | `{ dirs: [{ path, permission }], memoryDir }`；用户根目录授权以 `"/"` 表示 |
| `/api/ai/access/save` | `{ dirs, memory_dir }` | 保存目录授权，支持根目录 `"/"`；记忆目录独立于目录授权，只需位于用户根目录内；路径不存在返回 `PATH_NOT_FOUND`，越界或格式无效返回 `PATH_INVALID`，重复返回 `DIR_DUPLICATED`，同时附带 `field`（`dirs` / `memory_dir`）与出错路径 `path` |
| `/api/ai/device/info` | `{ code }` | `{ clientName, expiresIn }`；设备码不存在或过期返回 `DEVICE_CODE_EXPIRED` |
| `/api/ai/device/authorize` | `{ code, client_name, validity_days }` | 批准设备码并签发令牌；目录权限复用当前账号的 `/api/ai/access/save` 配置 |
| `/api/ai/device/authorize_reject` | `{ code }` | 拒绝设备码，客户端轮询得到 `rejected` |

权限三档：`readonly` 只读、`readwrite` 可写、`all` 可删除。路径都相对用户根目录，根目录 `"/"` 可单独授权，最长前缀匹配；软链接逃逸会被拒绝。检查顺序为先权限、后路径。

## 用户应用

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/apps/list` | `{}` | `{ items, prefs }`；只返回已上架应用，并带当前用户的绑定、启用状态、日志摘要以及 `exports` / `imports`、`programNeeds`、`dirReady`、`programReady`、`settingsReady` 声明；`settingsReady` 仅表示 required 目录已绑定，程序可留空走自动查找 |
| `/api/ai/apps/enable` | `{ id, enabled }` | 启用/停用；启用前要求所有 required 目录已绑定（否则返回 `APP_NO_DATA_DIR`），程序项不阻塞启用；启用时触发 `onStart` 和后台脚本，停用时触发 `onStop`，并停止该用户在该应用下启动的常驻进程 |
| `/api/ai/apps/order` | `{ items: [appId] }` | 保存应用排序 |
| `/api/ai/launcher/get` | `{ platform }` | `{ layout }`；`platform` 为 `pc`（缺省）或 `mobile`，返回对应端首页布局 JSON 字符串，未保存过返回空串；非法值返回 `INVALID_PLATFORM` |
| `/api/ai/launcher/save` | `{ platform, layout }` | 按端整份覆盖保存首页布局，`platform` 缺省按 `pc`，非法返回 `INVALID_PLATFORM`；`layout` 超过 64KB 返回 `LAYOUT_TOO_LARGE` |
| `/api/ai/launcher/widgets/list` | `{}` | 返回当前用户可添加的小部件目录 `{ items }`：只包含已上架、已启用且 required 目录已绑定的应用所声明的小部件；每项含 `id`、`appId`、`widgetId`、`name`、`description`、`appName`、`iconUrl`（复用应用图标，小部件不单独上传图标）、`entryUrl`、`settingsUrl`（未声明设置页时为 `null`）、`width`、`height`、`minWidth`、`minHeight`、`maxWidth`、`maxHeight`、`actions` |
| `/api/ai/launcher/background/get` | `{}` | 返回当前登录用户的桌面背景状态 `{ image, images }`：`images` 为全用户共享的已上传背景 data URL 列表；`image` 为当前用户选中的背景，未设置或其图片已被删除时为空串（降级为默认背景） |
| `/api/ai/launcher/settings/get` | `{}` | 返回当前登录用户的 PC 桌面设置 `{ openMode, appearance }`：`openMode` 为 `double`（默认，双击打开）或 `single`；`appearance` 为 `windows`（默认，当前任务栏风格）或 `mac`（Dock 风格多任务栏） |
| `/api/ai/launcher/settings/save` | `{ open_mode, appearance }` | 保存当前登录用户的 PC 桌面设置；`open_mode` 可选 `double` / `single`，`appearance` 可选 `windows` / `mac`，非法值返回 `INVALID_SETTINGS` |
| `/api/ai/launcher/background/upload` | `{ image }` | 向全用户共享背景列表追加一张图片并返回 `{ images }`；`image` 为图片 data URL（PNG/JPEG/WebP/GIF），超过长度上限返回 `BACKGROUND_TOO_LARGE`，格式非法返回 `INVALID_BACKGROUND_IMAGE` |
| `/api/ai/launcher/background/delete` | `{ image }` | 从全用户共享背景列表删除指定图片，同时将所有选中该图片的用户背景清空（降级默认背景），返回当前用户的 `{ image, images }`；空值返回 `INVALID_BACKGROUND_IMAGE`，超长返回 `BACKGROUND_TOO_LARGE` |
| `/api/ai/launcher/background/save` | `{ image }` | 保存当前登录用户选中的桌面背景，`image` 为空串表示切换默认背景，非空时必须是共享列表中的 data URL（否则返回 `INVALID_BACKGROUND_IMAGE`）；超过长度上限返回 `BACKGROUND_TOO_LARGE`，格式非法返回 `INVALID_BACKGROUND_IMAGE` |
| `/api/ai/launcher/icons/get` | `{}` | 返回当前登录用户的图标状态 `{ icons, overrides }`：`icons` 为全用户共享的已上传图标 data URL 列表；`overrides` 为当前用户的 `app_key -> icon` 映射，引用的图标已不存在时自动清理并降级为默认图标 |
| `/api/ai/launcher/icons/upload` | `{ icon }` | 向全用户共享图标列表追加一个图标并返回 `{ icons }`；`icon` 支持 SVG（≤64 KB）或 PNG/JPEG/WebP/GIF（≤512 KB）data URL，格式非法返回 `APP_ICON_INVALID`，超限返回 `APP_ICON_TOO_LARGE` |
| `/api/ai/launcher/icons/delete` | `{ icon }` | 从全用户共享图标列表删除指定图标，同时清空所有用户对该图标的引用（降级默认图标），返回当前用户的 `{ icons, overrides }` |
| `/api/ai/launcher/icons/save` | `{ app_key, icon }` | 保存当前登录用户某个应用键（`app:{id}` 或 `sys:{id}`）的图标，`icon` 为空串表示切回默认图标，非空时必须是共享列表中的图标（否则返回 `APP_ICON_NOT_FOUND`）；`app_key` 非法返回 `APP_KEY_INVALID` |
| `/api/ai/apps/bindings/get` | `{ id }` | `{ dirs, programs, bindings, root }`；`dirs` 来自清单（`required` 默认 `true`）；`programs` 每项含 `{ key, purpose, command, required, path, detected }`，`path` 是用户手选路径，`detected` 是自动查找结果 |
| `/api/ai/apps/bindings/save` | `{ id, bindings: [{ dir_key, path }], programs: [{ program_key, path }] }` | 保存目录和程序路径；目录必须在用户根目录内，`/` 表示用户根目录；`programs[].path` 置空表示恢复自动查找，非空必须是绝对路径、真实文件且可执行 |
| `/api/ai/apps/runner_info` | `{ id }` | 运行器信息：`pageUrl`、`entryUrl`、`tunnelReady`、`enabled` 等 |

首页布局 JSON 的 `items` 除应用、文件夹外支持小部件条目 `{ "type": "widget", "id", "appId", "widgetId", "w", "h", "x?", "y?" }`：PC 布局保存绝对格坐标 `x/y`（相对桌面内容区左上角 `0,0`），可覆盖应用图标并由用户拖动、按整格缩放；移动端布局按数组顺序在 4 列网格中流式排布。尺寸 `w/h` 统一为占用格数。PC 布局中的小部件实例与坐标只保存在 `pc_layout`，移动端实例保存在 `mobile_layout`，互不影响。

内置应用 `notes`、`passwords`、`ebooks`、`schedule`、`downloads` 随发布包的 `builtin-apps/*.tar` 提供，启动时建立索引并上架；所有应用（包括内置应用）首次出现时默认停用，用户完成必需目录设置后手动启用；程序项允许留空并在运行时自动查找。管理员删除内置应用返回 `BUILTIN_APP_PROTECTED`，下架/重新上架不受限。

## 开放接口密钥

用户自行创建密钥，一个密钥可同时授权系统能力和多个应用的具体 API 方法。密钥字符串只在创建或轮换后返回一次，服务端只保存 SHA-256。新生成的 token 为 `bfk_` + 60 位十六进制，共 64 字符；历史已签发 token 不受影响。管理入口在「个人中心 → API 管理」，每位用户只能看到并管理自己的密钥。

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/open-api/endpoints` | `{}` | 返回可授权端点：`kind`、`app_id`、`app_name`、`method`、`name`、`description`、`input`、`path`、`available`。`method` 是调用方法名；`name` 是给用户看的显示名（应用声明了 `title` 时优先使用 `title`）。前端按“系统能力 / 各应用”组织为树 |
| `/api/ai/open-api/keys` | `{}` | 返回 `{ items }`；每项含 `id`、`name`、`token_prefix`、`enabled`、`last_used_at`、`generated_at`、`created_at`、`scopes`。`scopes` 每项含 `app_name`、`name`（显示名）、`description`、`path`、`available` |
| `/api/ai/open-api/keys/create` | `{ name, scopes: [{ kind, app_id?, method }] }` | 返回 `{ key, token }`；`token` 仅此一次可见。`scopes` 可为系统能力、应用方法或两者混合 |
| `/api/ai/open-api/keys/update` | `{ id, name?, enabled?, scopes? }` | 改名、启停或整组替换授权；传 `scopes` 时按新列表覆盖，不传则保持不变 |
| `/api/ai/open-api/keys/rotate` | `{ id }` | 生成新密钥并返回 `{ id, name, token, token_prefix }`；旧密钥立即失效 |
| `/api/ai/open-api/keys/delete` | `{ id }` | 删除密钥，授权项级联删除 |

`scopes` 的唯一键是 `(kind, app_id, method)`；系统能力的 `app_id` 为空。当前系统能力只有 `notify`，路径为 `/api/open/v1/system/notify`。

## 开放接口调用

公共接口不要求登录会话，但要求 `Authorization: Bearer bfk_...`，且系统已初始化：

| 接口 | 说明 |
| --- | --- |
| `POST /api/open/v1/apps/{app_id}/{method}` | 调用应用在 `app.json.openapi` 中声明的方法；请求体原样作为 payload |
| `POST /api/open/v1/system/notify` | `{ title, body, level?: info\|warn\|error, link? }`，写入站内通知并按用户配置发送邮件；完整用法见下文「消息推送（系统能力）」 |

应用接口要求：应用已上架、当前用户已启用、required 目录已绑定、方法在 `openapi` 中声明且密钥拥有精确 scope。调用失败返回 `APP_NOT_FOUND`、`APP_METHOD_INVALID`、`APP_NOT_AVAILABLE`、`APP_NOT_ENABLED`、`APP_NO_DATA_DIR` 或 `OPEN_API_SCOPE_DENIED`；认证失败返回 `OPEN_API_KEY_MISSING`、`OPEN_API_KEY_INVALID`、`OPEN_API_KEY_DISABLED`。

### 消息推送（系统能力）

消息推送是内置能力，不需要开发应用。适合让外部脚本、监控程序或自动化任务把结果推送到站内通知；在「个人中心 → 消息推送」配置邮箱后，同一标题和正文也会发送邮件。

**1. 创建并授权密钥**

在「个人中心 → API 管理 → 新建密钥」中勾选「系统能力 → 消息推送」，保存后复制完整密钥（只展示一次）。

**2. 调用接口**

```bash
curl -X POST https://你的域名/api/open/v1/system/notify \
  -H "Authorization: Bearer bfk_..." \
  -H "Content-Type: application/json" \
  -d '{"title":"备份完成","body":"今晚备份成功","level":"info","link":"/notifications"}'
```

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `title` | 是 | 通知标题，1–120 字 |
| `body` | 是 | 通知正文，1–2000 字 |
| `level` | 否 | `info`、`warn`、`error`，默认 `info`；影响通知级别样式 |
| `link` | 否 | 点击通知后打开的站内路径，必须以 `/` 开头且不能以 `//` 开头；例如 `/notifications` |

成功响应：

```json
{"success":true,"data":{"id":"通知 id","source":"webhook"}}
```

**3. 投递规则**

- 通知会写入站内通知中心，可通过顶部铃铛或 `/notifications` 查看；`link` 决定点击后跳转的页面。
- 邮件是否发送取决于当前用户配置；未配置邮箱时只发站内通知。
- 同一密钥每分钟最多 10 条，超过返回 `NOTIFY_RATE_LIMITED`。
- 参数错误分别返回 `NOTIFY_TITLE_INVALID`、`NOTIFY_BODY_INVALID`、`NOTIFY_LEVEL_INVALID`、`NOTIFY_LINK_INVALID`；密钥缺少该 scope 返回 `OPEN_API_SCOPE_DENIED`。

应用接口的授权树显示应用声明的 `title`（缺省回退 `name`），`name` 仅作为函数名和 URL 方法名，不直接展示给用户。

## 管理员应用管理

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/admin/apps/list` | `{}` | 全部应用（含待上架、待确认更新）；含 `renderMode`、`devName`、`devRenderMode`、`permissions`、`pendingPermissions`、`devPermissions` |
| `/api/ai/admin/apps/dev_open` | `{ id }` | 启动或唤醒调试会话，自动生成全局调试目录、启动 dev 运行时并刷新 TTL；会话不存在返回 `DEV_SESSION_NOT_FOUND` |
| `/api/ai/admin/apps/publish` | `{ id }` | 上架；上架后才对普通用户可见，保留全局调试数据供后续调试复用 |
| `/api/ai/admin/apps/unpublish` | `{ id }` | 下架并停止该应用的后台脚本与连接 |
| `/api/ai/admin/apps/delete` | `{ id }` | 删除应用；运行中的后台脚本一并停止，并清理全局调试数据 |
| `/api/ai/admin/apps/accept_update` | `{ id }` | 接受 `pending/` 更新并替换当前版本，保留全局调试数据 |
| `/api/ai/admin/apps/reject_update` | `{ id }` | 拒绝更新并删除 `pending/` |
| `/api/ai/admin/apps/export` | `{ id? }` | 返回 `application/zip` 包；不带 `id` 时导出全部 |
| `/api/ai/admin/apps/import` | `multipart/form-data`，字段 `package` | 导入 zip；`meta.json` 决定 `app_id`，重复返回 `APP_ID_TAKEN` |
| `/api/ai/admin/apps/backup_all` | `{ dir }` | 把所有非内置应用的当前版本打包为 `apps-backup-<时间>.zip`，写入用户根目录下的 `dir` |
| `/api/ai/admin/apps/backup_inspect` | `{ path }` | 读取备份 zip，返回其中可恢复的应用列表（含 `exists` / `builtin`） |
| `/api/ai/admin/apps/restore` | `{ path, ids, overwrite? }` | 从备份 zip 恢复一个或多个应用；同名应用需 `overwrite`，新应用进入待上架 |
| `/api/ai/admin/apps/icon` | `{ id, svg }` 或 `{ id, image }` | 上传替换非内置应用图标；`svg` 为安全 SVG 文本（≤64 KB），`image` 为 `data:image/{png,jpeg,webp,gif};base64,...`（≤512 KB）；返回 `{ iconUrl }` |

## 日志

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/logs/list` | `{ id, page, page_size, level, source, keyword }` | 分页返回 `{ items, total }`；普通用户只看自己的日志 |
| `/api/ai/logs/clear` | `{ id }` | 清空当前用户在该应用的日志 |

日志来源 `source`：`http` / `timer` / `background` / `lifecycle` / `file_hook`；级别仅 `debug` / `warn` / `error`。`debug` 只在调试会话中落库，正式运行丢弃。

## 通知

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/notices/list` | `{ unread_only, limit, offset }` | `{ items, unread }`；`items` 含 `client`、`sourceKind`、`level`、`link`、`read` |
| `/api/ai/notices/stream` | `GET`，`text/event-stream` | SSE 长连接；新通知事件名为 `notice`，`data` 为单条通知对象；连接恢复后客户端应重新拉取列表 |
| `/api/ai/notices/unread` | `{}` | `{ count }` |
| `/api/ai/notices/read` | `{ id }` | 标记单条已读 |
| `/api/ai/notices/read_all` | `{}` | 全部标记已读 |
| `/api/ai/notices/delete` | `{ id }` | 删除站内消息，不影响保留策略 |

通知来源由服务端确定：客户端为连接名、应用为应用名、系统为「备份」。打开路由由服务端生成，客户端不能传任意地址。

## 活动记录

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/activities/list` | `{ client, action, path, page, page_size }` | `{ items, total, clients }`；`clients` 为当前用户出现过的来源名 |

活动记录只读，不提供删除接口；按 `ai_activity_retention_days` 自动清理。动作值包括 `list`、`upload`、`download`、`delete`、`rename`、`notify`、`submitApp` 等。

## 邮件

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/mail/config/get` | `{}` | 管理员读取全局 SMTP 配置 |
| `/api/ai/mail/config/save` | `{ sender, host, port, security, account, password }` | 保存全局发信配置；`security` 为 `ssl` / `starttls` / `none` |
| `/api/ai/mail/config/test` | 同上 | 测试 SMTP 连接 |
| `/api/ai/mail/history` | `{}` | 最近 10 条邮件发送结果 |
| `/api/ai/mail/user/get` | `{}` | `{ address, enabled, configured }` |
| `/api/ai/mail/user/save` | `{ address, enabled }` | 保存当前用户收件邮箱 |
| `/api/ai/mail/user/test` | `{ address }` | 使用请求中的收件地址发送测试邮件，不读取已保存配置 |

## 系统设置

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/settings/get` | `{}` | `{ noticeRetentionDays, activityRetentionDays }` |
| `/api/ai/settings/save` | `{ notice_retention_days, activity_retention_days }` | 保留天数限制 1–365 |

## 备份失败通知

备份任务结束且未取消时：任务失败写一条 `level=error`；任务完成但存在失败文件写一条 `level=warn`。同一次任务只写一条，`link` 为 `/profile?tab=backup&logs={rule_id}`。
