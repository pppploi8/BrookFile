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

**功能**：登录后浏览本机文件系统，用于在轻应用设置里选择本机程序。只读，不读取文件内容；不限制路径，可浏览任意目录。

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
