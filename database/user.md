# 用户模块数据表

## 用户表 (users)

| 字段名 | 数据类型 | 约束 | 描述 |
|-------|---------|------|------|
| id | TEXT | PRIMARY KEY | 用户ID，UUID格式 |
| username | TEXT | UNIQUE NOT NULL | 用户名，唯一且非空 |
| password_hash | TEXT | NOT NULL | 密码哈希值，非空 |
| root_path | TEXT | NULL | 用户根路径 |
| is_admin | INTEGER | DEFAULT 0 | 是否为管理员（0否/1是） |
| expire_at | TIMESTAMP | NULL | 到期时间，null表示永久有效 |
| remark | TEXT | NULL | 备注信息 |
| recycle_bin_path | TEXT | | 回收站路径 |
| feature_order | TEXT | DEFAULT 'file,ai' | 侧边栏功能排序，逗号分隔 |
| created_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 创建时间 |
| updated_at | TIMESTAMP | DEFAULT CURRENT_TIMESTAMP | 更新时间 |
| mail_address | TEXT | NULL | 通知收件邮箱；为空表示未配置 |
| mail_enabled | INTEGER | NOT NULL DEFAULT 1 | 兼容字段：与 `push_channel = 'mail'` 同步；关闭后只落站内消息 |
| push_channel | TEXT | NOT NULL DEFAULT 'off' | 当前启用的外部推送渠道：`mail` / `qq` / `off`，仅保存后生效；未启用的渠道配置保留 |
| qq_app_id | TEXT | NULL | QQ 机器人 AppID；未保存配置时为空 |
| qq_app_secret | TEXT | NULL | QQ 机器人 AppSecret；服务端保存，任何接口不回显 |
| qq_push_id | TEXT | NULL | QQ 私聊绑定的推送 ID；重新绑定或清空绑定后为空，此时若启用 QQ 则处于暂停状态 |

迁移说明：服务启动时幂等检查并补充 `push_channel`、`qq_app_id`、`qq_app_secret`、`qq_push_id` 四列（不提升数据库结构版本）。首次新增 `push_channel` 时，原 `mail_enabled = 1` 且 `mail_address` 非空的用户回填为 `mail`，其余为 `off`；原有邮箱地址保留。
