# 系统模块接口

## 通用错误编码

各接口在未登录状态下统一返回 `NOT_LOGGED_IN`；会话中的存储路径失效时返回 `NO_ROOT_PATH`。公开接口 `/api/system/logo` 与 `/api/system/favicon` 无需登录。

## 1. 系统信息接口

**路径**：POST /api/system/info

**功能**：返回系统状态信息，包括是否已初始化、是否已登录、系统名称以及登录用户信息。此接口不返回 `success` 字段。

**请求参数**：无

**返回值**：

**成功响应**：
```json
{
  "initialized": true,
  "logged_in": true,
  "system_name": "BrookFile",
  "user": {
    "username": "admin",
    "is_admin": true
  }
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| initialized | boolean | 系统是否已初始化 |
| logged_in | boolean | 当前是否已登录 |
| system_name | string | 系统名称 |
| user | object | 登录用户信息（仅当 logged_in 为 true 时返回） |
| user.username | string | 用户名 |
| user.is_admin | boolean | 是否为管理员 |
| user.id | string | 用户ID |
| user.feature_order | string | 功能排序 |
| user.recycle_bin_enabled | boolean | 是否启用回收站 |
| user.has_shares | boolean | 是否有分享记录 |

## 2. 初始化接口

**路径**：POST /api/system/init

**功能**：初始化系统，创建管理员账号并设置系统配置。仅当系统未初始化时可调用。

**请求参数**：
```json
{
  "username": "admin",
  "password": "password123",
  "system_name": "BrookFile",
  "root_path": "D:\\data"
}
```

| 字段 | 类型 | 必填 | 说明 |
|-----|------|------|------|
| username | string | 是 | 管理员用户名 |
| password | string | 是 | 管理员密码 |
| system_name | string | 是 | 系统名称，显示在登录页和主页标题 |
| root_path | string | 是 | 文件存储根路径，不允许为空 |
| recycle_bin_path | string | 否 | 回收站路径，留空则不开启回收站，不能是 root_path 或其子路径 |

**返回值**：

**成功响应**：
```json
{
  "success": true
}
```

**失败响应**：
```json
{
  "success": false,
  "fail_code": "SYSTEM_ALREADY_INITIALIZED"
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `SYSTEM_ALREADY_INITIALIZED` | 系统已初始化，无法重复初始化 |
| `ROOT_PATH_EMPTY` | 文件存储路径不能为空 |
| `INVALID_PARAM` | 用户名或密码不能为空 |
| `PASSWORD_TOO_SHORT` | 密码长度不能少于8位 |
| `RECYCLE_BIN_PATH_INVALID` | 回收站路径不能是存储路径或其子路径 |

## 3. 文件夹浏览接口

**路径**：POST /api/system/browse

**功能**：浏览文件夹目录结构，仅当系统未初始化时可调用。用于初始化时选择文件存储路径。

**请求参数**：
```json
{
  "path": "C:\\Users"
}
```

| 字段 | 类型 | 必填 | 说明 |
|-----|------|------|------|
| path | string | 否 | 要浏览的路径，为空时返回根目录（Windows返回盘符列表，Linux/OSX返回根目录） |

**返回值**：

**成功响应**：
```json
{
  "folders": [
    {
      "name": "Users",
      "path": "C:\\Users"
    }
  ],
  "has_parent": true,
  "parent_path": "C:\\"
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| folders | array | 文件夹列表 |
| folders[].name | string | 文件夹名称 |
| folders[].path | string | 文件夹完整路径 |
| has_parent | boolean | 是否存在父级文件夹 |
| parent_path | string | 父级文件夹路径（仅当 has_parent 为 true 时返回） |

**失败响应**：
```json
{
  "success": false,
  "fail_code": "SYSTEM_ALREADY_INITIALIZED"
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `SYSTEM_ALREADY_INITIALIZED` | 系统已初始化，无法使用此接口 |
| `INVALID_PARAM` | path contains invalid characters or path traversal |

## 3.1 本机文件浏览接口（登录后）

**路径**：POST /api/system/browse_local

**功能**：登录后浏览本机文件系统，用于在应用设置里选择本机程序。只读，不读取文件内容；不限制路径，可浏览任意目录。

**请求参数**：
```json
{
  "path": "C:\\Program Files"
}
```

| 字段 | 类型 | 必填 | 说明 |
|-----|------|------|------|
| path | string | 否 | 绝对路径。为空时 Windows 返回盘符列表，Linux/macOS 从 `/` 开始 |

**返回值**：

**成功响应**（直接返回以下字段，不包 `success`/`data`）：
```json
{
  "path": "C:\\Program Files",
  "parent": "C:\\",
  "entries": [
    {
      "name": "aria2",
      "path": "C:\\Program Files\\aria2",
      "kind": "directory",
      "executable": false
    },
    {
      "name": "aria2c.exe",
      "path": "C:\\Program Files\\aria2\\aria2c.exe",
      "kind": "file",
      "executable": true
    }
  ]
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| path | string | 当前目录绝对路径；Windows 盘符列表时为空字符串 |
| parent | string \| null | 父目录；已经是根目录或盘符列表时为 `null` |
| entries | array | 目录项，目录在前、文件在后，按名称排序 |
| entries[].name | string | 文件或目录名 |
| entries[].path | string | 完整绝对路径 |
| entries[].kind | string | `directory` 或 `file` |
| entries[].executable | boolean | 是否为可执行文件（Windows 按 `.exe`/`.com`，Unix 按可执行位） |

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `NOT_LOGGED_IN` | 未登录 |
| `PATH_INVALID` | 不是绝对路径或包含 NUL |
| `PATH_NOT_FOUND` | 路径不存在或不是目录 |

## 4. 获取系统设置

**路径**：POST /api/system/get_settings

**功能**：获取系统设置，包括系统名称、会话有效期、最大登录设备数和系统全文搜索状态。仅管理员可调用。

**请求参数**：无

**返回值**：

**成功响应**：
```json
{
  "success": true,
  "system_name": "BrookFile",
  "session_timeout_days": 7,
  "max_login_devices": 3,
  "fulltext_search_enabled": true,
  "has_logo": false
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| system_name | string | 系统名称 |
| session_timeout_days | number | 会话有效期（天） |
| max_login_devices | number | 最大登录设备数 |
| fulltext_search_enabled | boolean | 是否启用系统全文搜索能力 |
| has_logo | boolean | 是否已上传系统 Logo |

## 5. 更新系统设置

**路径**：POST /api/system/update_settings

**功能**：更新系统设置。仅管理员可调用。

**请求参数**：
```json
{
  "system_name": "BrookFile",
  "session_timeout_days": 7,
  "max_login_devices": 3,
  "fulltext_search_enabled": true
}
```

| 字段 | 类型 | 必填 | 说明 |
|-----|------|------|------|
| system_name | string | 是 | 系统名称，不能为空 |
| session_timeout_days | number | 是 | 会话有效期（天），最小 1 |
| max_login_devices | number | 是 | 最大登录设备数，最小 1 |
| fulltext_search_enabled | boolean | 是 | 是否启用系统全文搜索能力 |

**返回值**：

**成功响应**：
```json
{
  "success": true
}
```

**失败响应**：
```json
{
  "success": false,
  "fail_code": "INVALID_PARAM"
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `INVALID_PARAM` | 系统名称为空、会话有效期为 0 或最大登录设备数为 0 |

## 6. 上传系统 Logo

**路径**：POST /api/system/upload_logo

**功能**：上传系统 Logo 图片，支持 jpg/jpeg/png/gif/webp/svg 格式，最大 2MB。仅管理员可调用。上传成功后会移除旧网站图标，前端应在 Logo 上传后生成并上传新的网站图标。

**请求参数**：multipart/form-data，字段名为 `logo`

**返回值**：

**成功响应**：
```json
{
  "success": true
}
```

**失败响应**：
```json
{
  "success": false,
  "fail_code": "INVALID_FILE_TYPE"
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `INVALID_FILE_TYPE` | 不支持的文件类型 |
| `FILE_TOO_LARGE` | 文件超过 2MB |
| `NO_FILE_UPLOADED` | 未上传文件 |

## 6.1 上传网站图标

**路径**：POST /api/system/upload_favicon

**功能**：上传自动生成的正方形 PNG 网站图标，最大 512KB。仅管理员可调用。

**请求参数**：multipart/form-data，字段名为 `favicon`，文件名扩展名必须为 `.png`

**返回值**：

**成功响应**：
```json
{
  "success": true
}
```

**失败响应**：
```json
{
  "success": false,
  "fail_code": "INVALID_FILE_TYPE"
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `INVALID_FILE_TYPE` | 非 PNG 文件或 PNG 文件头无效 |
| `FILE_TOO_LARGE` | 文件超过 512KB |
| `NO_FILE_UPLOADED` | 未上传文件 |

## 7. 获取系统 Logo

**路径**：GET /api/system/logo

**功能**：获取系统 Logo 图片，公开接口，无需登录。

**请求参数**：无

**返回值**：图片二进制数据，Content-Type 为对应 MIME 类型。未找到时返回 404。

## 7.1 获取网站图标

**路径**：GET /api/system/favicon

**功能**：获取网站图标，公开接口，无需登录。已上传时返回 `system_favicon.png`，未上传时返回内置默认图标。

**请求参数**：无

**返回值**：PNG 图片二进制数据，Content-Type 为 `image/png`；响应禁止缓存。

## 8. 删除系统 Logo

**路径**：POST /api/system/delete_logo

**功能**：删除已上传的系统 Logo 和网站图标。仅管理员可调用。

**请求参数**：无

**返回值**：

**成功响应**：
```json
{
  "success": true
}
```

**失败响应**：
```json
{
  "success": false,
  "fail_code": "LOGO_NOT_FOUND"
}
```

## 9. 健康检查接口

**路径**：POST /api/system/health

**功能**：返回当前运行的主程序版本和平台标识，无需登录。供更新辅助程序确认新版本已成功启动。

**请求参数**：无

**返回值**：
```json
{
  "success": true,
  "version": "0.2.5",
  "platform": "windows-x86-64"
}
```

## 10. 在线更新接口

更新检查通过 `update_manifest_url`（`config.json` 配置，环境变量 `BROOKFILE_UPDATE_MANIFEST_URL` 优先）读取版本清单，默认地址为 `https://brookfile.pppploi8.top/latest.json`。下载与检查共用独立 HTTP Client，不受其他业务代理影响；仅当启用更新代理时使用配置的 HTTP/HTTPS/SOCKS5/SOCKS5H 代理。以下更新管理接口仅管理员可调用。

**平台标识**：`linux-x86-64`、`linux-aarch64`、`linux-armv7-a5`、`windows-x86-64`、`macos-aarch64`、`macos-x86-64`。本地版本来自编译环境变量 `BROOKFILE_VERSION`，未设置时取 Cargo 包版本。

### 10.1 检查更新

**路径**：POST /api/system/update/check

**功能**：拉取最新版本清单并与当前版本比较，返回更新日志和当前平台更新包信息，不下载文件。`changelog` 只返回版本号大于当前版本且不大于最新版本的日志，按版本从新到旧排列。

**请求参数**：无

**返回值**：
```json
{
  "success": true,
  "current_version": "0.2.4",
  "platform": "windows-x86-64",
  "latest_version": "0.2.5",
  "has_update": true,
  "published_at": "2026-12-16T10:00:00Z",
  "release_url": "https://github.com/owner/repo/releases/tag/v0.2.5",
  "changelog": [
    { "version": "0.2.5", "date": "2026-12-16", "changes": ["新增在线更新"], "changes_en": ["Added online system updates"] }
  ],
  "asset_size": 12345678
}
```

### 10.2 开始更新

**路径**：POST /api/system/update/start

**功能**：重新检查清单，同步执行安装目录写权限预检查，然后启动后台更新任务。任务依次下载更新包、校验大小与 SHA-256、安全解压、同卷重命名替换主程序/`update`/`builtin-apps`/`builtin-apps.json`，启动独立更新辅助程序后主程序以退出码 75 退出。更新过程中状态通过 `update/status` 查询。下载写入 `.update/staging/<version>/archive.bin`，网络中断、超时或服务端 5xx 时后台静默重试并通过 HTTP `Range` 从已下载位置续传，重试间隔最长 3 秒且不设次数上限，直到成功或用户取消；不可重试的请求错误直接失败。下载、校验、解压阶段可取消，进入替换或重启阶段后不可取消。

**请求参数**：无

**返回值**：
```json
{
  "success": true
}
```

**失败响应 fail_code**：

| 错误编码 | 说明 |
|---------|------|
| `UPDATE_IN_PROGRESS` | 已有更新任务进行中 |
| `UPDATE_CHECK_FAILED` | 拉取版本清单失败 |
| `UPDATE_MANIFEST_INVALID` | 版本清单格式或字段无效 |
| `UPDATE_PLATFORM_UNSUPPORTED` | 清单中没有当前平台 |
| `UPDATE_NOT_AVAILABLE` | 当前版本已是最新 |
| `UPDATE_PERMISSION_DENIED` | 安装目录或主程序权限不足，页面提示手动下载更新 |
| `UPDATE_DOWNLOAD_FAILED` | 下载更新包失败 |
| `UPDATE_HASH_MISMATCH` | 更新包大小或 SHA-256 校验失败 |
| `UPDATE_INSTALL_FAILED` | 解压、替换或启动辅助程序失败 |
| `UPDATE_CANCELLED` | 更新任务已被用户取消 |

### 10.3 获取更新状态

**路径**：POST /api/system/update/status

**功能**：返回当前版本、平台、后台任务运行状态、阶段、下载进度、下载重试次数、取消中标记、失败编码、日志路径以及 `.update/result.json` 中记录的上次更新结果。服务重启期间请求会失败，前端需轮询重连。

**阶段 stage**：`idle`、`checking`、`downloading`、`verifying`、`extracting`、`replacing`、`restarting`、`failed`、`cancelled`。

**返回值**：
```json
{
  "success": true,
  "current_version": "0.2.5",
  "platform": "windows-x86-64",
  "running": false,
  "stage": "idle",
  "target_version": "0.2.5",
  "downloaded_bytes": 0,
  "total_bytes": 0,
  "download_attempt": 0,
  "cancelling": false,
  "fail_code": null,
  "log_file": "/path/to/.update/logs/update-20261216-100000.log",
  "last_result": {
    "version": "0.2.5",
    "status": "success",
    "fail_code": null,
    "message": null,
    "time": "2026-12-16T10:00:05Z",
    "log_file": "/path/to/.update/logs/update-20261216-100000.log"
  }
}
```

`last_result.status` 取值：`success`、`cancelled`、`permission_denied`、`failed`。新版本主程序启动最早期会读取 `.update/job.json`，强制结束仍存活的旧辅助程序，清理 `.old` 备份文件、`.update/staging` 和过期日志，写入 `result.json` 后删除 job 文件。更新辅助程序 `update`/`update.exe` 独立运行，不删除自身，等待旧进程退出后 5 秒内轮询健康接口确认目标版本已启动则静默退出，否则按 job 的 `working_dir` 启动新主程序。

### 10.4 取消更新

**路径**：POST /api/system/update/cancel

**功能**：请求取消当前更新任务。下载、校验、解压阶段会中止任务、删除 `.update/staging/<version>` 已下载缓存并放弃本次更新，进度与重试计数归零；状态中 `cancelling` 会在取消完成后随阶段变为 `cancelled` 清除，再次开始更新将从零下载。替换或重启阶段返回 `UPDATE_CANCEL_TOO_LATE`。

**请求参数**：无

**返回值**：
```json
{
  "success": true
}
```

**失败响应 fail_code**：

| 错误编码 | 说明 |
|---------|------|
| `UPDATE_NOT_RUNNING` | 当前没有进行中的更新任务 |
| `UPDATE_CANCEL_TOO_LATE` | 更新已进入替换或重启阶段，无法取消 |

### 10.5 获取更新代理设置

**路径**：POST /api/system/update/proxy/get

**功能**：读取系统配置键 `update_proxy_enabled`、`update_proxy_url`。返回的代理地址中密码会被掩码为 `***`。

**返回值**：
```json
{
  "success": true,
  "enabled": false,
  "proxy_url": ""
}
```

### 10.6 保存更新代理设置

**路径**：POST /api/system/update/proxy/save

**功能**：保存更新代理设置。代理地址支持 `http://`、`https://`、`socks5://`、`socks5h://`，可包含 `user:pass@`。提交地址中的密码为 `***` 时，若协议/主机/端口/用户名与已保存地址一致，则保留原密码。

**请求参数**：
```json
{
  "enabled": true,
  "proxy_url": "socks5://user:***@127.0.0.1:1080"
}
```

**返回值**：
```json
{
  "success": true,
  "enabled": true,
  "proxy_url": "socks5://user:***@127.0.0.1:1080"
}
```

**失败响应 fail_code**：`UPDATE_PROXY_INVALID`（启用时代理为空、地址格式无效或掩码密码缺少可匹配原配置）。

### 10.7 版本清单格式

`changelog` 由仓库根目录 `CHANGELOG.md` 人工维护：每版使用 `## 版本号 - 发布日期` 标题，并在下方依次提供 `### 中文` 和 `### English` 两组列表；中文条目输出到 `changes`，英文条目输出到 `changes_en`，每版两组都必须非空，缺失时 `update_manifest.py` 会校验失败。前端和官网根据当前语言优先显示对应语言，缺失时回退到中文；旧版客户端仍可读取 `changes`。发布 CI 读取完整列表生成并同步到 GitHub Pages，不依赖 GitHub Release 正文或历史清单。清单保留全部日志条目，客户端检查更新时只返回当前版本之后到最新版本的条目。

`latest.json` 示例：

```json
{
  "schema": 1,
  "version": "0.2.5",
  "published_at": "2026-12-16T10:00:00Z",
  "release_url": "https://github.com/owner/repo/releases/tag/v0.2.5",
  "changelog": [
    { "version": "0.2.5", "date": "2026-12-16", "changes": ["新增在线更新"], "changes_en": ["Added online system updates"] }
  ],
  "platforms": {
    "windows-x86-64": {
      "asset": "brookfile_windows_x86-64.zip",
      "url": "https://github.com/owner/repo/releases/download/v0.2.5/brookfile_windows_x86-64.zip",
      "binary": "brookfile_windows_x86-64.exe",
      "updater": "update.exe",
      "size": 12345678,
      "sha256": "64位小写十六进制sha256"
    }
  }
}
```

更新包需包含清单 `binary` 指定的主程序、`updater` 指定的辅助程序、`builtin-apps/` 目录与 `builtin-apps.json`；解压仅允许普通文件和目录，拒绝绝对路径、`..`、反斜杠与符号链接。
