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
| `/api/ai/access/get` | `{}` | `{ dirs: [{ path, permission }], memoryDir }` |
| `/api/ai/access/save` | `{ dirs, memory_dir }` | 保存目录授权；记忆目录独立于目录授权，只需位于用户根目录内；不存在返回 `PATH_NOT_FOUND`，越界返回 `PATH_INVALID` |
| `/api/ai/device/info` | `{ code }` | `{ clientName, expiresIn }`；设备码不存在或过期返回 `DEVICE_CODE_EXPIRED` |
| `/api/ai/device/authorize` | `{ code, client_name, validity_days }` | 批准设备码并签发令牌；目录权限复用当前账号的 `/api/ai/access/save` 配置 |
| `/api/ai/device/authorize_reject` | `{ code }` | 拒绝设备码，客户端轮询得到 `rejected` |

权限三档：`readonly` 只读、`readwrite` 可写、`all` 可删除。路径都相对用户根目录，最长前缀匹配；软链接逃逸会被拒绝。检查顺序为先权限、后路径。

## 用户应用

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/apps/list` | `{}` | `{ items, prefs }`；只返回已上架应用，并带当前用户的绑定、启用状态、日志摘要以及 `exports` / `imports` 声明 |
| `/api/ai/apps/enable` | `{ id, enabled }` | 启用/停用；启用时触发 `onStart` 和后台脚本，停用时触发 `onStop` |
| `/api/ai/apps/order` | `{ items: [appId] }` | 保存应用排序 |
| `/api/ai/apps/bindings/get` | `{ id }` | `{ dirs: [{ key, purpose, required }], bindings }`；`dirs` 来自清单（`required` 默认 `true`），`bindings` 为用户已绑定路径 |
| `/api/ai/apps/bindings/save` | `{ id, bindings: [{ dir_key, path }] }` | 保存目录绑定；绑定必须位于用户根目录内，`/` 表示用户根目录 |
| `/api/ai/apps/runner_info` | `{ id }` | 运行器信息：`pageUrl`、`entryUrl`、`tunnelReady`、`enabled` 等 |

内置应用 `notes`、`passwords`、`ebooks`、`schedule` 随网盘启动自动同步并上架；`/api/ai/apps/list` 对没有启用偏好的内置应用自动写入并返回 `enabled=true`。管理员删除内置应用返回 `BUILTIN_APP_PROTECTED`，下架/重新上架不受限。

## 管理员应用管理

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/admin/apps/list` | `{}` | 全部应用（含待上架、待确认更新）；含 `renderMode`、`devName`、`devRenderMode` |
| `/api/ai/admin/apps/publish` | `{ id }` | 上架；上架后才对普通用户可见 |
| `/api/ai/admin/apps/unpublish` | `{ id }` | 下架并停止该应用的后台脚本与连接 |
| `/api/ai/admin/apps/delete` | `{ id }` | 删除应用；运行中的后台脚本一并停止 |
| `/api/ai/admin/apps/accept_update` | `{ id }` | 接受 `pending/` 更新并替换当前版本 |
| `/api/ai/admin/apps/reject_update` | `{ id }` | 拒绝更新并删除 `pending/` |
| `/api/ai/admin/apps/export` | `{ id? }` | 返回 `application/zip` 包；不带 `id` 时导出全部 |
| `/api/ai/admin/apps/import` | `multipart/form-data`，字段 `package` | 导入 zip；`meta.json` 决定 `app_id`，重复返回 `APP_ID_TAKEN` |
| `/api/ai/admin/apps/backup_all` | `{ dir }` | 把所有非内置应用的当前版本打包为 `apps-backup-<时间>.zip`，写入用户根目录下的 `dir` |
| `/api/ai/admin/apps/backup_inspect` | `{ path }` | 读取备份 zip，返回其中可恢复的应用列表（含 `exists` / `builtin`） |
| `/api/ai/admin/apps/restore` | `{ path, ids, overwrite? }` | 从备份 zip 恢复一个或多个应用；同名应用需 `overwrite`，新应用进入待上架 |

## 日志

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/logs/list` | `{ id, page, page_size, level, source, keyword }` | 分页返回 `{ items, total }`；普通用户只看自己的日志 |
| `/api/ai/logs/clear` | `{ id }` | 清空当前用户在该应用的日志 |

日志来源 `source`：`http` / `timer` / `background` / `lifecycle`；级别仅 `debug` / `warn` / `error`。`debug` 只在调试会话中落库，正式运行丢弃。

## 通知

| 接口 | 请求 | 说明 |
| --- | --- | --- |
| `/api/ai/notices/list` | `{ unread_only, limit, offset }` | `{ items, unread }`；`items` 含 `client`、`sourceKind`、`level`、`link`、`read` |
| `/api/ai/notices/unread` | `{}` | `{ count }` |
| `/api/ai/notices/read` | `{ id }` | 标记单条已读 |
| `/api/ai/notices/read_all` | `{}` | 全部标记已读 |
| `/api/ai/notices/delete` | `{ id }` | 删除站内消息，不影响保留策略 |

通知来源由服务端确定：客户端为连接名、轻应用为应用名、系统为「备份」。打开路由由服务端生成，客户端不能传任意地址。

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
