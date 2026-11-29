# 电子书模块接口

## 1. 获取电子书配置

**路径**：POST /api/ebook/config/get

**功能**：获取当前用户的电子书数据目录配置及数据库状态。需要登录后才能访问。

**请求参数**：无

**返回值**：

```json
{
  "success": true,
  "ebook_path": "ebook_data",
  "ebook_enabled": true,
  "ebook_db_status": "ok"
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| success | boolean | 是否成功 |
| ebook_path | string\|null | 电子书数据目录相对路径，未配置时为 null |
| ebook_enabled | boolean | 是否已启用电子书功能 |
| ebook_db_status | string | 数据库状态：ok/missing/corrupt |

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `NOT_LOGGED_IN` | 用户未登录 |
| `INTERNAL_ERROR` | 内部错误 |

## 2. 设置电子书配置

**路径**：POST /api/ebook/config/set

**功能**：设置或更换电子书数据目录。设置空串关闭电子书功能。新目录为空时自动初始化元数据库，已有数据时直接恢复。需要登录后才能访问。

**请求参数**：
```json
{
  "ebook_path": "ebook_data"
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| ebook_path | string | 电子书数据目录相对路径，空串表示关闭 |

**返回值**：

**成功响应**：
```json
{
  "success": true
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `NOT_LOGGED_IN` | 用户未登录 |
| `PATH_INVALID` | 路径不安全或不存在 |
| `EBOOK_DB_INIT_FAILED` | 元数据库初始化失败 |
| `EBOOK_DB_INVALID` | 元数据库损坏或版本不匹配 |
| `INTERNAL_ERROR` | 内部错误 |

## 3. 书架列表

**路径**：POST /api/ebook/shelf/list

**功能**：获取书架上的所有书籍和分类列表。需要登录且已配置电子书目录。

**请求参数**：无

**返回值**：
```json
{
  "success": true,
  "books": [
    {
      "id": "uuid",
      "title": "书名",
      "format": "txt",
      "file_size": 1024,
      "sha256": "abc123...",
      "category_id": null,
      "added_at": "2026-01-15T10:30:00",
      "scan_status": "ready",
      "has_preview": true
    }
  ],
  "categories": [
    {
      "id": "uuid",
      "name": "分类名",
      "sort_order": 1
    }
  ]
}
```

**错误编码说明**：
| 错误编码 | 说明 |
|---------|------|
| `NOT_LOGGED_IN` | 用户未登录 |
| `EBOOK_NOT_CONFIGURED` | 未配置电子书目录 |
| `INTERNAL_ERROR` | 内部错误 |

## 4. 添加书籍

**路径**：POST /api/ebook/shelf/add

**功能**：添加一本或多本书籍到书架。自动计算文件尺寸+SHA-256+路径三元组去重。添加后自动触发后台元数据扫描。需要登录且已配置电子书目录。

**请求参数**：
```json
{
  "items": [
    { "path": "books/example.txt" }
  ]
}
```

**返回值**：
```json
{
  "success": true,
  "added": [
    { "id": "uuid", "title": "example", "format": "txt" }
  ],
  "duplicates": [
    { "path": "books/example.txt", "title": "example" }
  ],
  "rejected": [
    { "path": "books/notes.docx", "reason": "FORMAT_UNSUPPORTED" }
  ],
  "batch_id": "uuid"
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| added | array | 新增的书籍列表 |
| duplicates | array | 重复被跳过的书籍列表 |
| rejected | array | 没能加入的书与原因；支持的格式由后端判定，前端不维护扩展名白名单 |
| batch_id | string\|null | 元数据扫描批次ID，用于查询进度 |

`rejected[].reason` 取值：`PATH_INVALID`、`NOT_FOUND`、`FORMAT_UNSUPPORTED`、`READ_FAILED`。

## 5. 移除书架

**路径**：POST /api/ebook/shelf/remove

**功能**：从书架移除书籍，同时清理预览图和缓存文件。不删除网盘源文件。

**请求参数**：
```json
{
  "book_id": "uuid"
}
```

## 6. 源文件异常修复

**路径**：POST /api/ebook/shelf/relink

**功能**：文件不存在时传 new_path 重新指定路径；内容变化时不传 new_path 对原路径重算。两者均触发元数据重建。

**请求参数**：
```json
{
  "book_id": "uuid",
  "new_path": "books/new_location.txt"
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| book_id | string | 书籍ID |
| new_path | string\|null | 新文件路径（文件不存在时必传，内容变化时不传） |

**返回值**包含 `batch_id` 字段，用于查询扫描进度。

## 7. 目录扫描发现

**路径**：POST /api/ebook/scan/discover

**功能**：递归扫描指定目录，返回发现的所有支持格式的书籍文件（txt/epub/pdf）。

**请求参数**：
```json
{
  "path": "books"
}
```

**返回值**：
```json
{
  "success": true,
  "files": [
    {
      "path": "books/example.txt",
      "format": "txt",
      "title": "example",
      "file_size": 1024
    }
  ]
}
```

## 8. 扫描进度查询

**路径**：POST /api/ebook/scan/progress

**功能**：查询元数据扫描任务的进度。

**请求参数**：
```json
{
  "batch_id": "uuid"
}
```

**返回值**：
```json
{
  "success": true,
  "is_running": false,
  "total": 3,
  "completed": 3,
  "failed": 0,
  "current_book": null
}
```

## 9. 分类管理

### 9.1 分类列表

**路径**：POST /api/ebook/category/list

**请求参数**：无

**返回值**：
```json
{
  "success": true,
  "categories": [
    { "id": "uuid", "name": "分类名", "sort_order": 1 }
  ]
}
```

### 9.2 添加分类

**路径**：POST /api/ebook/category/add

**请求参数**：`{ "name": "分类名" }`

**返回值**：`{ "success": true, "id": "uuid" }`

### 9.3 重命名分类

**路径**：POST /api/ebook/category/rename

**请求参数**：`{ "id": "uuid", "name": "新名称" }`

### 9.4 删除分类

**路径**：POST /api/ebook/category/remove

**请求参数**：`{ "id": "uuid" }`

删除分类后，该分类下的书籍自动移至根目录（category_id 设为 null）。

### 9.5 移动书籍到分类

**路径**：POST /api/ebook/category/move-book

**请求参数**：
```json
{
  "book_id": "uuid",
  "category_id": "uuid"
}
```

`category_id` 为 null 时移至根目录。

## 10. 书籍元数据

**路径**：POST /api/ebook/book/meta

**功能**：获取书籍元数据、章节索引，并校验源文件状态。

**请求参数**：`{ "book_id": "uuid" }`

**返回值**：
```json
{
  "success": true,
  "book": { ... },
  "chapters": [
    { "chapter_no": 1, "title": "第一章 牢狱之灾", "location": "0", "hard_split": false }
  ],
  "source_status": "ok"
}
```

`hard_split` 表示章节标题是否为「按字数硬切」的产物：TXT 没有识别到任何章节标记时，
后端每 6000 字切一段，标题写成 `段落 1-6000` / `全文`，并把这个标记置为 `true`。
这种标题只作界面标识。存量库没有这一列时按 `true` 处理（一律视为硬切）。

`chapters` 只对 TXT / EPUB 有意义（`location` 是 TXT 的字符偏移或 EPUB 的 spine id）。
**PDF 没有章节索引**：阅读器页码由 pdf.js 提供，这里返回空数组。

| source_status 值 | 说明 |
|-----------------|------|
| `ok` | 源文件正常 |
| `file_not_found` | 源文件不存在 |
| `content_changed` | 源文件内容已变化（尺寸或SHA-256不匹配） |

## 11. 书籍下载

**路径**：POST /api/ebook/book/download

**功能**：下载书籍本体。txt 返回 UTF-8 转码缓存，epub/pdf 返回原文件。

**请求参数**：`{ "book_id": "uuid" }`

**返回值**：二进制文件内容，Content-Type 根据格式设置。

## 12. 预览图获取

**路径**：POST /api/ebook/preview/get

**功能**：获取书籍封面预览图（PNG格式）。

**请求参数**：`{ "book_id": "uuid" }`

**返回值**：PNG 图片二进制数据。

## 13. 阅读进度

### 13.1 保存进度

**路径**：POST /api/ebook/progress/save

**功能**：保存阅读进度到指定槽位（1-3）。

**请求参数**：
```json
{
  "book_id": "uuid",
  "slot": 1,
  "content_coord": "0:100",
  "summary": "位置摘要"
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| slot | int | 进度槽位（1-3） |
| content_coord | string | 内容坐标（txt: 章节号:字符偏移；epub: CFI；pdf: 页码:滚动比例） |
| summary | string\|null | 位置摘要文本 |

### 13.2 获取进度

**路径**：POST /api/ebook/progress/get

**请求参数**：`{ "book_id": "uuid" }`

**返回值**：
```json
{
  "success": true,
  "slots": [
    {
      "slot": 1,
      "content_coord": "0:100",
      "summary": "位置摘要",
      "updated_at": "2026-01-15T10:30:00"
    }
  ],
  "slots_total": 3
}
```

`slots` 已按 `updated_at` 倒序（第一条即最新位置）；`slots_total` 是进度槽总数，
轮转上限由后端定义，前端按这个值轮转。

## 14. 书签管理

### 14.1 添加书签

**路径**：POST /api/ebook/bookmark/add

**请求参数**：
```json
{
  "book_id": "uuid",
  "content_coord": "0:50",
  "summary": "书签摘要"
}
```

**返回值**：`{ "success": true, "id": "uuid" }`

### 14.2 书签列表

**路径**：POST /api/ebook/bookmark/list

**请求参数**：`{ "book_id": "uuid" }`

**返回值**：
```json
{
  "success": true,
  "bookmarks": [
    {
      "id": "uuid",
      "content_coord": "0:50",
      "summary": "书签摘要",
      "created_at": "2026-01-15T10:30:00"
    }
  ]
}
```

### 14.3 删除书签

**路径**：POST /api/ebook/bookmark/remove

**请求参数**：`{ "id": "uuid" }`

## 15. 阅读笔记

笔记存放在电子书数据目录内：`notes/{book_id}/{笔记名}.md`，同名 `.yjs` 是实时同步的快照伴随文件，
截图落在 `notes/{book_id}/assets/{sha256前16位}.{png|jpg|jpeg|webp}`。**正文的写入不走 HTTP**，
由 `/ws/note`（`book_id` + `name`）实时同步，因此没有 save 接口。

笔记名由用户输入：非空、不超过 80 字符、不得含 `/ \ : * ? " < > |`、首尾不得是空格或点；
**重名不自动加后缀**，直接返回 `NOTE_ALREADY_EXISTS` 由用户改名。

### 15.1 笔记列表

**路径**：POST /api/ebook/note/list

**功能**：列出该书的全部笔记，按文件修改时间倒序。目录不存在时返回空列表。需要登录后访问。

**请求参数**：`{ "book_id": "uuid" }`

**返回值**：
```json
{
  "success": true,
  "notes": [
    { "name": "人物关系.md", "title": "人物关系", "updated_at": 1770000000000, "size": 1024 }
  ]
}
```

| 字段 | 类型 | 说明 |
|-----|------|------|
| name | string | 文件名（含 .md），后续接口都用它定位 |
| title | string | 展示用标题（文件名去掉 .md） |
| updated_at | number | 文件修改时间，毫秒时间戳 |
| size | number | 文件字节数 |

### 15.2 读取笔记

**路径**：POST /api/ebook/note/read

**功能**：读取笔记正文，作为实时同步的初始内容。需要登录后访问。

**请求参数**：`{ "book_id": "uuid", "name": "人物关系.md" }`

**返回值**：`{ "success": true, "content": "# 人物关系\n…" }`

### 15.3 新建笔记

**路径**：POST /api/ebook/note/create

**功能**：建一个空笔记文件（实时同步要求文件已存在）。需要登录后访问。

**请求参数**：`{ "book_id": "uuid", "name": "人物关系" }`

**返回值**：`{ "success": true, "name": "人物关系.md", "title": "人物关系" }`

### 15.4 重命名笔记

**路径**：POST /api/ebook/note/rename

**功能**：同时改 `.md` 与同名 `.yjs`（漏掉快照会让下次打开读到旧内容）。截图文件名与内容无关，无需改动。需要登录后访问。

**请求参数**：`{ "book_id": "uuid", "name": "人物关系.md", "new_name": "人物" }`

**返回值**：`{ "success": true, "name": "人物.md", "title": "人物" }`

### 15.5 删除笔记

**路径**：POST /api/ebook/note/delete

**功能**：删除 `.md`、同名 `.yjs`，以及**该笔记独占引用**的截图（未被本书其它笔记引用的那些）。
按用户的回收站开关分流：启用回收站则移入回收站（相对路径为 `{ebook_path}/notes/{book_id}/…`，
恢复后回到原位），未启用则物理删除。需要登录后访问。

**请求参数**：`{ "book_id": "uuid", "name": "人物关系.md" }`

**返回值**：`{ "success": true }`

### 15.6 上传截图

**路径**：POST /api/ebook/note/asset/upload

**功能**：multipart 上传（`book_id` + `file`），按内容 sha256 前 16 位命名。目标文件已存在时直接复用、
不重写，因此重复上传同一张图只落一份。前端负责压缩（最长边约 1200px、单张 ≤ 200KB）。需要登录后访问。

**返回值**：`{ "success": true, "name": "3f9a1c7d5e2b8046.png" }`

### 15.7 读取截图

**路径**：GET /api/ebook/note/asset

**功能**：本模块唯一的 GET——`<img src>` 发不出 POST。鉴权沿用会话 Cookie（同源请求自带），
不另造签名 token。资产名必须是 `[0-9a-f]{16}.(png|jpg|jpeg|webp)`。

**查询参数**：`book_id=uuid&name=3f9a1c7d5e2b8046.png`

**返回值**：图片二进制数据（`image/png`、`image/jpeg` 或 `image/webp`）。

### 15.8 错误编码说明

| 错误编码 | 说明 |
|---------|------|
| `NOT_LOGGED_IN` | 用户未登录 |
| `EBOOK_NOT_CONFIGURED` | 未配置电子书数据目录 |
| `BOOK_NOT_FOUND` | 书籍不存在 |
| `NOTE_NOT_FOUND` | 笔记不存在 |
| `NOTE_ALREADY_EXISTS` | 同名笔记已存在 |
| `INVALID_NOTE_NAME` | 笔记名称不合法 |
| `INVALID_ASSET_NAME` | 截图名称不合法 |
| `NOTE_ASSET_NOT_FOUND` | 截图不存在 |
| `FILE_TOO_LARGE` | 上传体积超过上限 |
| `MULTIPART_PARSE_ERROR` | multipart 解析失败 |
| `DELETE_FAILED` | 删除失败 |
| `RECYCLE_MOVE_FAILED` | 移入回收站失败 |
| `INTERNAL_ERROR` | 内部错误 |

无引用的截图由后台线程回收：挂在既有的 300s 定时器上，扫各书 `notes/{book_id}/` 下所有 `.md`
收集 `assets/{名}` 引用，删除「未被引用且修改时间早于 24 小时」的文件（物理删除、不进回收站，
宽限期覆盖"上传成功 → 正文落盘"窗口与"误删后立刻从回收站恢复"）。
