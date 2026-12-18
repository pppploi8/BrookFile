# AI 开放与应用数据表

数据库版本：`19`。迁移只追加表与列，旧版本可忽略新结构运行。

## AI 连接表 (ai_connections)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 连接ID，UUID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 授权用户 |
| client_name | TEXT | NOT NULL | 客户端名称，用于通知来源与连接列表 |
| token_hash | TEXT | UNIQUE | 访问令牌的 SHA-256，明文只在签发时返回一次 |
| status | TEXT | NOT NULL DEFAULT 'pending' CHECK IN ('pending','active','expired') | 待授权 / 有效 / 已过期 |
| expires_at | TIMESTAMP | NULL | 有效期；为空表示长期有效 |
| last_seen_at | TIMESTAMP | NULL | 最近调用时间 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |
| expired_at | TIMESTAMP | NULL | 过期时间 |

索引：`idx_ai_connections_token_hash (token_hash)`、`idx_ai_connections_user (user_id, created_at)`。

## AI 活动记录表 (ai_activities)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 记录ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 用户 |
| connection_id | TEXT | REFERENCES ai_connections(id) ON DELETE CASCADE | 来源连接；应用可为空 |
| app_id | TEXT | NULL | 来源应用 |
| action | TEXT | NOT NULL | 动作：`list` / `upload` / `download` / `delete` / `rename` / `notify` / `submitApp` 等 |
| path | TEXT | NULL | 涉及路径，相对用户根目录 |
| result | TEXT | NOT NULL CHECK IN ('success','denied','failed') | 结果 |
| reason | TEXT | NULL | 拒绝或失败原因 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 时间 |

索引：`(user_id, created_at)`、`(connection_id, created_at)`、`(app_id, created_at)`、`(created_at)`。

## AI 目录授权表 (ai_user_dirs)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 授权ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 用户 |
| path | TEXT | NOT NULL | 相对用户根目录的路径 |
| permission | TEXT | NOT NULL CHECK IN ('readonly','readwrite','all') | 只读 / 读写 / 读写且可删除 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |

索引：唯一 `(user_id, path)`、普通 `(user_id)`。

## AI 用户配置表 (ai_user_config)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| user_id | TEXT | PRIMARY KEY REFERENCES users(id) | 用户 |
| memory_dir | TEXT | NULL | 记忆目录，独立于目录授权，仅需位于用户根目录内 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

## 通知表 (notifications)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 通知ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 收件人 |
| source_kind | TEXT | NOT NULL CHECK IN ('client','app','system') | 来源类型 |
| source_id | TEXT | NULL | 连接ID或应用ID |
| source_name | TEXT | NOT NULL | 展示用来源名 |
| level | TEXT | NOT NULL DEFAULT 'info' CHECK IN ('info','warn','error') | 提示 / 警告 / 异常 |
| title | TEXT | NOT NULL | 标题 |
| body | TEXT | NOT NULL | 纯文本正文 |
| link | TEXT | NULL | 站内打开路由；由服务端按来源生成 |
| read_at | TIMESTAMP | NULL | 已读时间，空表示未读 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |

索引：`(user_id, created_at)`、`(user_id, read_at)`、`(created_at)`。

## 应用状态表 (app_states)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| app_id | TEXT | PRIMARY KEY | 应用ID |
| status | TEXT | NOT NULL CHECK IN ('active','offline') | 上架 / 下架 |
| published_at | TIMESTAMP | NULL | 上架时间 |
| offline_at | TIMESTAMP | NULL | 下架时间 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

## 应用目录绑定表 (app_bindings)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 绑定ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 用户 |
| app_id | TEXT | NOT NULL | 应用ID |
| dir_key | TEXT | NOT NULL | 清单中的目录键 |
| path | TEXT | NOT NULL | 相对用户根目录的目录路径 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

索引：唯一 `(user_id, app_id, dir_key)`、普通 `(user_id, app_id)`。

## 应用程序绑定表 (app_program_bindings)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 绑定ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 用户 |
| app_id | TEXT | NOT NULL | 应用ID |
| program_key | TEXT | NOT NULL | 清单 `programs[].key` |
| path | TEXT | NOT NULL | 用户手选的程序绝对路径；为空记录不会写入，删除记录表示恢复自动查找 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

索引：唯一 `(user_id, app_id, program_key)`、普通 `(user_id, app_id)`。表在每次启动时 `CREATE TABLE IF NOT EXISTS`，已有数据库无需提升 schema 版本。

## 应用调试会话表 (app_dev_sessions)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| app_id | TEXT | PRIMARY KEY | 应用ID |
| owner_user_id | TEXT | NOT NULL REFERENCES users(id) | 创建调试会话的用户 |
| connection_id | TEXT | NULL | 创建会话的 CLI 连接 |
| target | TEXT | NOT NULL DEFAULT 'root' | `root` 调试主包，`pending` 调试待确认更新包 |
| revision | TEXT | NULL | 本次上传的版本标识 |
| ttl_minutes | INTEGER | NOT NULL DEFAULT 10 | 无访问休眠时间，范围 1–1440 |
| running | INTEGER | NOT NULL DEFAULT 1 | 接口是否可访问 |
| last_access_at | TIMESTAMP | NOT NULL DEFAULT CURRENT_TIMESTAMP | 最近一次运行访问 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

TTL 到期只把 `running` 置 0，不删除包、日志或用户数据。调试目录不在数据库保存，由后端按 `app.json.dirs` 在工作目录全局 `dev-apps/<app_id>/<dir_key>` 自动创建。旧版本遗留的 `app_dev_bindings` 表不再创建或读取。

## 应用调试数据表 (app_dev_data)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| app_id | TEXT | PRIMARY KEY | 应用ID |
| last_used_at | TIMESTAMP | NOT NULL DEFAULT CURRENT_TIMESTAMP | 最近一次启用或访问调试的时间；用于 30 天过期判断 |

调试会话结束、转正或接受/拒绝更新时只删除 `app_dev_sessions`，不清理 `dev-apps/<app_id>`；下次 `--dev` 复用同一目录。`last_used_at` 在创建调试会话、启动/恢复调试、访问 dev 页面或方法、上传调试文件和设置 TTL 时刷新；后台维护任务与启动时检查超过 30 天未启用的记录，强制清理对应调试目录和记录；`app dev clean`、`app dev destroy` 或管理员删除应用时立即删除记录并清理目录。表在每次启动时 `CREATE TABLE IF NOT EXISTS`，已有数据库无需提升 schema 版本。

## 用户应用偏好表 (app_user_prefs)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 偏好ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 用户 |
| app_id | TEXT | NOT NULL | 应用ID |
| enabled | INTEGER | NOT NULL DEFAULT 0 | 是否启用；启用才运行定时任务与后台脚本 |
| sort_order | INTEGER | NOT NULL DEFAULT 0 | 列表排序 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

索引：唯一 `(user_id, app_id)`、排序 `(user_id, sort_order)`。

## 首页布局表 (app_launcher_layouts)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| user_id | TEXT | PRIMARY KEY REFERENCES users(id) | 用户 |
| pc_layout | TEXT | NOT NULL DEFAULT '' | PC 端首页布局 JSON（条目顺序、文件夹与应用归属、文件夹名称） |
| mobile_layout | TEXT | NOT NULL DEFAULT '' | 移动端首页布局 JSON |
| background_image | TEXT | NOT NULL DEFAULT '' | 当前用户选中的共享桌面背景 data URL，空串表示使用默认背景 |
| open_mode | TEXT | NOT NULL DEFAULT 'double' | PC 桌面图标打开模式：`double` 双击打开（默认）或 `single` 单击打开 |
| appearance | TEXT | NOT NULL DEFAULT 'windows' | PC 桌面外观样式：`windows` 当前风格（默认）或 `mac` Dock 风格多任务栏 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

每位用户一条记录，PC 与移动端分别覆盖保存各自的布局，当前选中的桌面背景也按用户独立保存。版本 16 升级时会将旧版 `layout` 同时复制到 `pc_layout` 和 `mobile_layout`；版本 17 增加 `background_image` 列；版本 19 将桌面背景图片列表改为全用户共享的 `app_launcher_backgrounds` 表，并把历史图片并入共享表；同时新增全用户共享的 `app_launcher_icons` 图标库与按用户保存的 `app_launcher_icon_overrides` 表；版本 20 增加 PC 桌面设置列 `open_mode` 与 `appearance`。

## 桌面背景共享表 (app_launcher_backgrounds)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | INTEGER | PRIMARY KEY AUTOINCREMENT | 自增 ID |
| image | TEXT | NOT NULL UNIQUE | 背景图片 data URL |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 上传时间 |

背景图片列表全用户共享；每个用户只在 `app_launcher_layouts.background_image` 保存自己选中的图片。删除共享图片时会同步清空所有用户对该图片的选中状态，用户下次读取时降级为默认背景。

## 图标共享表 (app_launcher_icons)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | INTEGER | PRIMARY KEY AUTOINCREMENT | 自增 ID |
| icon | TEXT | NOT NULL UNIQUE | 图标 data URL（SVG 或 PNG/JPEG/WebP/GIF） |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 上传时间 |

## 用户图标配置表 (app_launcher_icon_overrides)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 用户 |
| app_key | TEXT | NOT NULL | 应用键（`app:{id}` 或 `sys:{id}`） |
| icon | TEXT | NOT NULL | 当前用户选中的共享图标 data URL |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |

主键：`(user_id, app_key)`。图标列表全用户共享，每个用户独立保存各应用选中的图标；删除共享图标时会清空所有用户对该图标的引用，读取时也会清理已失效引用并降级为应用默认图标。

## 应用执行日志表 (app_logs)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 日志ID |
| app_id | TEXT | NOT NULL | 应用ID |
| user_id | TEXT | NOT NULL REFERENCES users(id) | 触发用户 |
| source | TEXT | NOT NULL CHECK IN ('http','timer','background','lifecycle') | 来源 |
| source_name | TEXT | NULL | 定时任务名或隧道名 |
| level | TEXT | NOT NULL CHECK IN ('debug','warn','error') | 级别；debug 仅调试会话落库 |
| message | TEXT | NOT NULL | 一行摘要 |
| duration_ms | INTEGER | NULL | 调用耗时 |
| detail | TEXT | NULL | JSON 详情，单条截断到 16 KB |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |

索引：`(app_id, created_at)`、`(app_id, user_id, created_at)`、`(app_id, level, created_at)`、`(created_at)`。

## 开放接口密钥表 (open_api_keys)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 密钥ID，UUID |
| user_id | TEXT | NOT NULL REFERENCES users(id) ON DELETE CASCADE | 密钥归属用户 |
| name | TEXT | NOT NULL | 用户可读名称，≤64 字 |
| token_prefix | TEXT | NOT NULL | 展示用前缀，仅用于识别，不参与认证 |
| token_hash | TEXT | NOT NULL UNIQUE | 完整密钥的 SHA-256；明文只在创建/轮换时返回一次 |
| enabled | INTEGER | NOT NULL DEFAULT 1 | 启用 / 停用 |
| last_used_at | TIMESTAMP | NULL | 最近一次通过开放接口调用 |
| generated_at | TIMESTAMP | NULL | 最近一次生成或轮换时间 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |

索引：唯一 `token_hash`、普通 `(user_id, created_at)`。

## 开放接口授权表 (open_api_scopes)

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| id | TEXT | PRIMARY KEY | 授权项ID，UUID |
| key_id | TEXT | NOT NULL REFERENCES open_api_keys(id) ON DELETE CASCADE | 所属密钥 |
| kind | TEXT | NOT NULL CHECK IN ('app','system') | 应用接口 / 系统能力 |
| app_id | TEXT | NULL | 应用接口的 app_id；系统能力为空 |
| method | TEXT | NOT NULL | 方法名；系统能力当前为 `notify` |

索引：唯一 `(key_id, kind, COALESCE(app_id,''), method)`、普通 `(key_id)`。一个密钥可同时包含多个应用的方法和系统能力；服务端在每次调用时按 `kind + app_id + method` 精确校验，不做应用级或全局放行。

## users 表新增列

| 字段名 | 数据类型 | 约束 | 描述 |
| --- | --- | --- | --- |
| mail_address | TEXT | NULL | 收件邮箱；为空表示未配置 |
| mail_enabled | INTEGER | NOT NULL DEFAULT 1 | 关闭后只落站内消息 |

迁移通过 `pragma_table_info('users')` 判断缺列后 `ALTER TABLE`，可重复执行。

## system_config 新增键

| key | 默认值 | 说明 |
| --- | --- | --- |
| mail_smtp_host | 空 | SMTP 主机 |
| mail_smtp_port | 465 | SMTP 端口 |
| mail_smtp_security | ssl | ssl / starttls / none |
| mail_smtp_user | 空 | 发信账号 |
| mail_smtp_password | 空 | 发信密码 |
| mail_from_name | 网盘通知 | 发件人名称 |
| mail_from_address | 空 | 发件地址 |
| notice_retention_days | 30 | 通知保留天数 |
| ai_activity_retention_days | 30 | 活动记录与应用执行日志保留天数 |

清理由 `AiHub::maintenance()` 每 60 秒分批执行；备份失败通知在任务结束时写入，不依赖清理。
