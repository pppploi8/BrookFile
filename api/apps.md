# 轻应用运行时接口

轻应用是网盘托管的静态站点 + 可选 QuickJS 脚本。应用包、清单解析与上架管理见 `api/ai_open.md`。

## 应用包

包为 zip，根目录或唯一一级目录下需有 `app.json`；可选 `meta.json`：

```json
{
  "app_id": "my-app",
  "version": "1.0.0",
  "revision": 1,
  "client_name": "提交客户端",
  "source": "app",
  "submitted_at": "2026-01-01 00:00:00",
  "builtin": false
}
```

`meta.json` 中 `revision` 是服务端维护的内部缓存版本，与展示用 `app.json.version` 无关；新建应用从 1 开始，每次管理员接受更新时自动递增。不要依赖或手写这个值。

`app.json` 字段：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| api | number | 固定 `1` |
| name | string | 应用名，≤32 字 |
| version | string | 语义化版本，如 `1.0.0` |
| description | string | 简介 |
| icon | string | 必填。包内 SVG 相对路径，如 `assets/icon.svg`；≤64 KB，随应用列表展示，管理员也可在「轻应用管理」上传替换 |
| form | string | `static`（页面）或 `tunnel`（通道） |
| render | string | 可选：`embedded`（局部，默认）或 `full`（全屏）。除非用户明确要求全屏，必须使用 `embedded` |
| page | string | 静态页入口，`form=static` 必填且文件存在 |
| entry | object | `{ script, method }`，脚本内导出的入口函数 |
| dirs | array | `[{ key, name, required? }]`，最多 8 项；`key` 小写字母/数字/下划线，≤32；`required` 默认 `true`，为 `false` 时未绑定目录也可打开页面 |
| tunnels | array | `[{ name, type }]`，`type` 为 `http`/`ws`/`tcp` |
| lifecycle | object | 可选 `{ start, stop }` 函数名 |
| background | object | 可选 `{ script, module }` 常驻脚本 |
| timers | array | `[{ name, schedule, script, method }]`，六段 cron |
| file_hooks | array | 可选 `[{ dir, script, method, events? }]`，监听绑定目录内的文件变化；`events` 留空表示 `create/update/delete/rename` 全部监听 |
| cli | array | `[{ name, description, input }]`，声明可供 Agent 通过 `app call` 调用的导出函数；最多 32 项，函数名需唯一。声明非空时，只允许调用声明中的函数，其他导出函数返回 `APP_METHOD_INVALID` |
| openapi | array | `[{ name, title?, description, input }]`，声明可供用户创建的开放接口密钥按方法授权的 HTTP API；最多 32 项，函数名需唯一合法，`title` 为授权树显示名（≤40 字，建议填写，缺省才回退函数名），`description` 必填且 ≤120 字，`input` ≤400 字。未声明的方法不能通过 `/api/open/v1/apps/{app_id}/{method}` 调用 |
| exports | array | `[{ name, description }]`，对外暴露给其他应用调用的函数；最多 32 项，函数名需唯一且合法，`description` 必填、≤120 字 |
| imports | array | 允许通过 `apps.call` 调用的其他应用 `app_id`；最多 16 项，需唯一 |
| requires | array | 依赖声明 |
| permissions | object | `{ "notify": true }` |

> 局部页面（`embedded`）是默认形态。只有用户明确要求全屏时才允许声明 `render: "full"`；未声明 `render` 时按 `embedded` 处理。

> `icon` 必填：必须在 `app.json` 声明包内单色线性 SVG 图标，且文件真实存在；不能依赖宿主首字母色块兜底。

校验失败时提交接口返回 `success=false` 且 `data.errors` 为全部错误。

## 应用调用

### `POST /api/apps/{app_id}/{method}`

需登录，应用必须已上架、目录绑定齐全。请求体作为 `payload` 传给入口函数，响应为函数返回值（JSON）。脚本抛错时返回 `{ success:false, fail_code, detail }`；自定义 `err.code` 会作为 `fail_code`。

脚本可返回特殊文件描述，由 Rust 在 QuickJS 之外处理，文件内容不进运行时：

- 下载：`fileRef(key, path, { name, mime })` → `{ "__bfFile": { key, path, name, mime } }`。接口直接返回文件流（`X-BF-File: 1`），支持大文件。
- 上传：`uploadRef(key, path, { name, create })` → `{ "__bfUpload": { key, path, name, create } }`。接口不写文件，只签发一次性上传票据，返回 `{ "__bfUpload": { token, name } }`。

页面应使用 `bf.file(method, payload, options)` 下载、`bf.save(method, fileOrBlob, payload)` 上传，不直接请求文件字节接口。`bf.file` 的 `options` 支持 `onProgress(loaded, total)`、`onRetry(attempt, error)`、`signal`、`retry`、`retryDelay`、`expectedSize`；需要进度、取消或重试时使用流式下载，失败后按 `retryDelay`（默认 1000ms）带 `Range` 从已接收字节继续。文件响应会带 `Content-Length` 和 `Accept-Ranges: bytes`；请求带 `Range` 时返回 `206 Partial Content` 和 `Content-Range`，不可满足的范围返回 `416`。

### `POST /api/skill/app/call`

Skill CLI 专用，使用 `Authorization: Bearer <skill token>`。请求体：

```json
{ "app_id": "nutrition", "method": "body_upload", "payload": { "event": "insert", "id": 123, "userId": 1, "date": "2026-12-05T01:15:00.000Z", "weight": 73.4 } }
```

应用必须已上架、当前用户已启用、所有 required 目录已绑定；函数必须是脚本导出函数，参数按原样传入，返回值直接返回。CLI 对应命令为 `app call <app_id> <method> --body '<json>'`。适合体脂秤、消费等由外部设备或 Agent 写入、页面只读的应用场景。未启用返回 `APP_NOT_ENABLED`，目录缺失返回 `APP_NO_DATA_DIR`。

### 应用间调用

应用通过 `apps.call(appId, method, payload)` 调用其他应用对外暴露的函数：

```js
import { apps } from 'bf';

const day = apps.call('schedule', 'workdayGet', { date: '2026-12-05' });
```

约束：

- 调用方必须在 `imports` 中声明目标 `app_id`，被调应用必须在 `exports` 中声明 `method`；未声明分别返回 `APP_IMPORT_NOT_DECLARED`、`APP_EXPORT_NOT_FOUND`；目标 `app_id` 非法或应用不存在返回 `APP_ID_INVALID` / `APP_TARGET_NOT_FOUND`。
- 被调应用必须已上架（`active`），required 目录必须由当前用户绑定；否则返回 `APP_TARGET_INACTIVE` / `APP_TARGET_NO_DATA_DIR`。
- 禁止调用自身（`APP_CALL_SELF`）；调用链最多 6 层（`APP_CALL_DEPTH_EXCEEDED`），单次调用超时 10 秒。
- 被调函数需位于被调应用 `entry.script` 中；被调应用以独立 QuickJS 会话执行，返回值必须是 JSON 值；异常作为宿主错误向上抛出，消息包含「应用 X 的 Y 调用失败」。
- 跨应用调用始终使用被调应用的正式包和当前用户的正式目录绑定，不使用其 dev 包；调用方可以处于 dev 会话。
- `/api/ai/apps/list` 会返回每个应用的 `exports` 与 `imports`，可用于展示依赖关系。

内置应用 `schedule` 对外暴露 `workdayGet({ date })` 与 `workdayRange({ start, end })`，前者返回指定日期是否工作日（考虑周末、法定节假日与调休），后者最多查询 366 天，返回逐日结果及 `workdays`、`restdays` 汇总。

### 开放接口

应用可在 `app.json.openapi` 中声明对外 HTTP 方法，用户在「个人中心 → API 管理」里自行创建密钥并勾选授权。一个密钥可同时包含多个应用的方法和系统能力（如消息推送），授权粒度为 `app_id + method`，不会因为授权了同一应用的一个方法而放行其他方法。

```json
{
  "openapi": [
    {
      "name": "body_upload",
      "title": "上报体脂秤数据",
      "description": "接收 openScale sync Webhook",
      "input": "{ event, id?, userId?, date?, weight, body_fat?, water?, muscle?, values? }"
    }
  ]
}
```

`title` 是用户在 API 管理授权树里看到的功能名称，应写“上报体脂秤数据”这类用户能理解的中文；`name` 只作为函数名和 URL 方法名，不直接展示给用户。对应调用地址为 `POST /api/open/v1/apps/{app_id}/{method}`，使用 `Authorization: Bearer bfk_...`。应用必须已上架、当前用户已启用、required 目录已绑定；未在 `openapi` 声明的方法返回 `APP_METHOD_INVALID`，无对应 scope 返回 `OPEN_API_SCOPE_DENIED`。方法名同时是脚本导出函数名，payload 原样传给该函数。密钥管理与公共接口说明见 `api/ai_open.md`。

**给 Agent 的交付要求**

自制轻应用完成后，Agent 必须向用户明确说明以下两件事，不能只丢一个方法名：

1. **访问地址**：`POST <BrookFile 地址>/api/open/v1/apps/<app_id>/<method>`。本地调试可用 `http://localhost:8080`（前端代理）或 `http://localhost:3000`，生产环境换成用户实际域名。外部设备或脚本回调时，用户需要的是完整可访问地址。
2. **密钥生成位置**：在「个人中心 → API 管理 → 新建密钥」中勾选「<应用名> → <title>」，创建后立即复制完整 token；完整 token 只展示一次，之后只能重新生成。

```bash
curl -X POST https://<BrookFile 地址>/api/open/v1/apps/<app_id>/<method> \
  -H "Authorization: Bearer bfk_..." \
  -H "Content-Type: application/json" \
  -d '{"...":"..."}'
```

请求头固定为 `Authorization: Bearer bfk_...`，`Content-Type: application/json`。Agent 不应把 token 写进应用前端代码或提交到仓库；需要 token 的外部设备/脚本由用户自行填写。

宿主 API 管理的通用说明只介绍内置能力（如消息推送）；自制轻应用的功能说明和接入方式由开发该应用的 Agent 在交付时提供给用户，不写入宿主的通用说明。

### 文件变化钩子

应用可在 `app.json` 声明 `file_hooks`，监听某个绑定目录内的文件变化：

```json
{
  "file_hooks": [
    {
      "dir": "notes",
      "script": "scripts/main.js",
      "method": "onFileChange",
      "events": ["create", "update", "delete", "rename"]
    }
  ]
}
```

`events` 可省略，省略时监听全部四类事件。宿主监听用户网盘根目录，因此页面文件管理、WebDAV、Skill CLI / AI 写入和应用自身的 `fs` 写入都会触发；`.brookfile` 与 `.git` 目录被忽略，避免应用写内部索引时递归触发。短时间内的多个变化会合并为一次调用，`method` 收到：

```json
{
  "changes": [
    { "dir": "notes", "path": "工作/周报.md", "op": "update", "is_dir": false },
    { "dir": "notes", "path": "工作/新名.md", "old_path": "工作/旧名.md", "op": "rename", "is_dir": false }
  ]
}
```

`path` / `old_path` 相对该 `dir` 的绑定根目录，统一使用 `/`；`op` 为 `create` / `update` / `delete` / `rename`。钩子以独立 QuickJS 会话执行，单次上限 60 秒；应用必须已上架、当前用户已启用且 required 目录已绑定。成功不写日志，异常写入 `file_hook` 来源日志。


### 静态页面

| 接口 | 说明 |
| --- | --- |
| `GET /api/apps/{app_id}/site` | 重定向到站点根；自制应用重定向到当前 `revision` 的版本路径 |
| `GET /api/apps/{app_id}/site/{tail:.*}` | 返回包内静态文件；入口 HTML 注入 `window.BF_APP` 与 `/_appkit/{version}/bf.js` |
| `GET /api/apps/{app_id}/site/v{revision}/{tail:.*}` | 自制应用的版本化静态路径；`revision` 不匹配返回 `404` |
| `GET /_appkit/{version}/bf.js` | 浏览器端 `window.bf` SDK |
| `GET /_appkit/{version}/ui.js` | Vue 3 + Element Plus 共享组件包，暴露 `window.BfUI` |
| `GET /_appkit/{version}/ui.css` | Element Plus 主样式与暗色变量 |
| `GET /_appkit/{version}/tokens.css` | `--bf-*` 设计令牌与通用页面壳样式 |

`/_appkit` 资产不校验登录，版本必须等于宿主当前版本，不匹配返回 `404`；命中后带 `Cache-Control: public,max-age=31536000,immutable`。内置应用只从该路径引用 UI 资产，不自带 Element Plus、不写死颜色。

### 静态资源缓存

- 内置应用的入口 HTML 使用 `Cache-Control: no-store`，每次打开重新取；`assets/` 下带内容 hash 的文件（如 `index-DEEyGIdP.js`）使用 `public,max-age=31536000,immutable`，内容不变时长期命中缓存。
- 内置应用没有内容 hash 的文件使用 `no-cache`，避免文件被替换后继续命中旧缓存。
- 自制应用的入口 URL 是 `/api/apps/{app_id}/site/v{revision}/`，`revision` 存在 `meta.json`，由服务端在管理员接受更新时递增。版本路径下的非 HTML 资源使用 `public,max-age=31536000,immutable`；旧的 `/site/` 路径会重定向到当前版本路径。
- 自制应用的资源引用应使用相对路径或 `bf.site(path)`，不要写死 `/api/apps/{app_id}/site/assets/...`，否则更新后仍可能命中旧路径。

页面里的 `bf` 提供 `call(method, payload)`、`file(method, payload)`、`save(method, fileOrBlob, payload)`、`push.on(handler)`、`channel(name)`、`tunnel(name)`、`app`、`setTheme`、`onTheme`、`chrome`。`bf.file` 返回 `Blob`；`bf.save` 先调用脚本方法取得上传票据，再把文件以 `multipart/form-data` 直接流式写入 Rust，文件内容不经过 QuickJS。`bf.app` 为 `{ id, appId, name, version, revision, api, tunnels }`；`bf.site(path)` 返回当前应用带 revision 的静态资源地址；`bf.tunnel(name)` 对 `http` 返回 `{ url(path), request(path, init) }`，对 `ws`/`tcp` 返回 `{ connect() }`。`bf.channel(name)` 支持 `send`、`onmessage`、`onopen`、`onclose`、`onpeers` 属性与指数退避重连。

`bf.theme()` 返回当前主题 `light` / `dark`；`bf.onTheme(handler)` 注册后立即以当前主题回调一次，运行中主题切换时再次回调。宿主打开应用时在 iframe URL 带 `?theme=light|dark`，运行中通过 `bf:theme` `postMessage` 同步；应用可直接用 `html.dark` 选择器适配，也可订阅 `bf.onTheme` 手动切换样式。

`bf.chrome` 用于修改宿主轻应用工具栏：`available` 表示当前是否嵌在宿主中；`setTitle(title)` 修改标题；`hideTitle()` / `showTitle()` 隐藏或显示宿主标题栏（全屏模式为 `AiAppRunner` 顶部工具栏，局部模式为 `Home` 顶部标题栏），`isTitleVisible()` 返回最近一次设置的状态；`setActions([{ id, label, icon }])` 设置最多 6 个扩展按钮，`addAction(action)` 追加一个，`removeAction(id)` 删除一个，`clearActions()` 清空；`icon` 可选 `back`、`refresh`、`folder`、`star`、`bookmark`、`toc`、`fullscreen`、`notes`、`settings`、`document`、`plus`、`edit`、`delete`、`lock`、`key`、`search`；`onAction(handler)` 监听按钮点击，返回取消监听函数。`onBeforeClose(handler)` 注册关闭前拦截，`handler` 返回 `true` 表示允许关闭、`false` 表示取消，异步返回也支持；未注册时宿主直接关闭。

`bf.chrome.enterFullscreen()`、`exitFullscreen()`、`toggleFullscreen()`、`isFullscreen()` 与 `onFullscreenChange(handler)` 由宿主执行全屏：全屏对象是包含标题栏与关闭按钮的整个 runner 容器，`iframe` 不直接调用浏览器 Fullscreen API。宿主通过 `bf:chrome-title`、`bf:chrome-title-visible`、`bf:chrome-actions`、`bf:chrome-action`、`bf:chrome-close-request`、`bf:chrome-close-response`、`bf:chrome-fullscreen`、`bf:fullscreen-state` 消息通信，按钮显示在工具栏最右侧。标题栏默认显示；调用 `hideTitle()` 后隐藏并让出空间，`showTitle()` 恢复。移动端工具栏按钮只显示图标、不显示按钮文字，标题文本仍显示。

## 调试模式（dev）

`app submit --dev` / `app update --dev` 复用同一套上传与包存储：新应用写 `apps/<app_id>/`；尚未上架的 dev 应用再次更新也覆盖根包；只有已上架应用的更新写 `apps/<app_id>/pending/`。不创建独立调试仓库。dev 会话由 CLI 创建，默认 TTL 10 分钟；到期休眠会同时停止 dev 后台、后台任务和定时器，不删除包、绑定、日志或数据，`app dev resume` 用同一个包恢复。dev 会话完整启动 `background.js` 和定时器，后台与正式应用隔离。

| 接口 | 说明 |
| --- | --- |
| `GET /api/dev-apps/{app_id}/site`、`GET /api/dev-apps/{app_id}/site/{tail:.*}` | dev 静态页面；必须属于该 dev 会话创建者，休眠返回 `DEV_SLEEPING` |
| `POST /api/dev-apps/{app_id}/{method}` | dev 方法调用；支持浏览器会话或 CLI Bearer |
| `POST /api/dev-apps/{app_id}/upload?ticket={token}` | dev 文件上传，票据与正式上传相同 |
| `GET /api/dev-apps/{app_id}/ws`、`GET /api/dev-apps/{app_id}/ws/{channel}` | dev 推送流与频道 WS，房间为 `dev:<app_id>` 前缀 |
| `ANY /api/dev-apps/{app_id}/tunnel/{name}[/{tail:.*}]` | dev HTTP/WS 隧道，走 dev 会话与 dev 包，未连接返回 503 |
| `POST /api/skill/app/dev/bind` | `{ app_id, key, path }` 由 Agent 指定 dev 目录；必须在启动前为每个目录 key 绑定 |
| `POST /api/skill/app/dev/settings` | `{ app_id, ttl_minutes }` 设置 1–1440 分钟 TTL |
| `POST /api/skill/app/dev/status` | 查看 dev 会话、包版本、已绑定目录、`missing_dirs`、`cli` 函数声明、后台状态和预览地址 |
| `POST /api/skill/app/dev/close` / `resume` / `destroy` | 休眠 / 启动 / 删除 dev 包、会话、绑定和 `dev-apps/<app_id>` 专用目录 |

dev 页面注入的 `BF_APP.api` 为 `/api/dev-apps`，因此 `bf.call`、`bf.file`、`bf.save` 自动走 dev 接口。后端没有默认调试目录，也不按 AI 授权目录顺序挑选；`submit --dev` / `update --dev` 只创建未启动的调试会话，Agent 必须对 `app.json.dirs` 的每个 key 执行 `app dev bind` 指定路径，再用 `app dev start` 启动。缺少目录绑定返回 `DEV_DIR_NOT_BOUND`；显式绑定不能使用 `.dev-apps` 或越界路径，且必须命中权限为 `all` 的 AI 授权目录。正式 `app_bindings` 不会自动用于调试。`app dev bind` 会停止当前 dev 运行时，路径变更后必须重新启动。预览按调试包的 `render` 声明选择全屏或局部，与转正后的正式应用一致。

管理员可在「轻应用管理」看到 `dev` 状态，并执行强制关闭、删除或转正；转正复用现有上架 / 接受更新流程，不重新打包上传。

## 内置应用

内置应用随网盘二进制发布，源码位于 `backend/builtin-apps/{app_id}`，由 `rust_embed` 打包；启动时同步到工作目录 `.builtin-apps/{app_id}`，覆盖包内容但保留 `meta.json`、`backup`、`pending`。

电子书、云笔记、密码库、日程是独立前端 SPA：源码在 `frontend/apps/{app_id}`，复用 `frontend/src` 里的老组件与 store，业务接口在各应用自己的 `src/api.ts` / `src/ebook.ts` 中直连 `bf.call` / `bf.file` / `bf.save`，不再请求旧 `/api/*` 业务路由。构建命令：`npm run build:apps`，产物直接输出到 `backend/builtin-apps/{app_id}/site`，`app.json` 的 `page` 指向 `site/index.html`。当前内置应用：

| app_id | 名称 | 绑定目录 key |
| --- | --- | --- |
| `notes` | 云笔记 | `notes` |
| `passwords` | 密码库 | `vault` |
| `ebooks` | 电子书 | `library`（元数据目录）、`books`（电子书文件夹） |
| `schedule` | 日程 | `data` |

内置应用没有 `enabled` 偏好时，`/api/ai/apps/list` 会自动写入并返回启用状态；启动时已有的上架逻辑会把它们置为 `active`。管理员可下架、重新上架内置应用，但删除返回 `BUILTIN_APP_PROTECTED`。

### 文件下载

脚本返回 `fileRef` 后，`POST /api/apps/{app_id}/{method}` 直接返回文件流，`Content-Type` 取自描述，附带 `X-BF-File: 1`、`Content-Length` 和 `Accept-Ranges: bytes`。Rust 校验目录绑定和越界后异步读取文件，文件内容不进入 QuickJS。请求带 `Range: bytes=start-` 时返回 `206 Partial Content` 和 `Content-Range: bytes start-end/total`，支持中断后从已下载位置继续。

### 文件上传

1. 页面调用 `bf.save(method, fileOrBlob, payload)`；
2. 脚本方法返回 `uploadRef`，Rust 签发 5 分钟有效的一次性票据；
3. SDK 携带票据 `POST /api/apps/{app_id}/upload?ticket={token}`，`multipart/form-data` 文件字段直接流式写入 Rust，先写临时文件再原子替换；`create=true` 时目标已存在返回 `FILE_EXISTS`。

票据绑定用户、应用、目标目录和相对路径，只能使用一次。

### WebSocket

| 接口 | 说明 |
| --- | --- |
| `GET /api/apps/{app_id}/ws` | 应用推送通道；服务端帧 `{ "t":"msg", "data": ... }` |
| `GET /api/apps/{app_id}/ws/{channel}` | 频道；首帧 `{ "t":"peers", "peers":[...] }`，客户端发 `{ "t":"msg", "data": ... }`，其他成员收到 `{ "t":"msg", "data": ... }` |

频道名只允许字母、数字、`_`、`-`。推送与频道仅对已启用应用的定时任务、后台脚本和页面开放。

### 隧道

| 接口 | 说明 |
| --- | --- |
| `ANY /api/apps/{app_id}/tunnel/{name}/{tail:.*}` | `http` 隧道：原样转发方法、请求体与头，剥掉前缀；30 秒超时 |
| `GET /api/apps/{app_id}/tunnel/{name}` | `ws`/`tcp` 隧道：升级为 WebSocket，双向转发；文本按 `{t:"msg",data}` 包装，二进制原样 |

隧道必须先由应用侧 CLI 连上 `/api/skill/tunnel` 并声明 `hello`，且应用声明了同名隧道。未连接返回 `503`。

## 脚本模块

```js
import { fs, sqlite, text, http, notify, push, log, channel, background, config, ws, fileRef, uploadRef } from 'bf';
```

- `fs(key)`：返回绑定目录句柄，方法 `list(path)`、`stat`、`read(path, encoding)`、`write`、`mkdir`、`remove`、`delete`、`rename`；也支持 `fs.list(key, path)` 静态写法。`remove`/`delete` 进回收站。大文件不要用 `read` 返回给页面。
- `fileRef(key, path, { name, mime })`：返回下载文件描述，由 Rust 直接流式输出。
- `uploadRef(key, path, { name, create })`：返回上传目标描述，由 Rust 签发票据并流式落盘。
- `sqlite.open(key, path)`：在绑定目录打开 SQLite，返回 `Database`（`exec`、`query`、`run`、`close`）。
- `text.encode/decode/tokenize`：文本编码与分词。
- `http.request(options)`：受限 HTTP 请求。
- `notify.send({ title, body, level })`：发通知给当前用户，需 `permissions.notify`。
- `push.send(data)`：向当前用户页面推送。
- `log.debug/warn/error`：写应用日志。日志只有 `debug` / `warn` / `error` 三个级别；`debug` 仅在调试环境（dev 会话或 dev 预览）落库，发布后的正式运行直接忽略；`warn`/`error` 始终记录。已上架应用在正式运行中产生 `warn`/`error` 时，会向对应用户发送一条站内通知；同一应用同一用户 1 小时内只通知一次，dev 调试日志不触发通知。成功操作不需要额外写日志。
- `channel.on(name, handler)`、`send(peer, data, name?)`、`broadcast(name, data, except)`、`peers(name)`：频道能力；在 `channel.on` 回调内 `send` 默认使用当前频道，也可显式传第三个参数。
- `background.call(name, payload)`：调用常驻后台脚本导出函数，单次上限 30 秒，不能用于全盘扫描或全量索引。
- `background.submit(name, payload)`：提交一次性后台任务，返回 `{ job_id }`；任务在独立 QuickJS 会话中执行，不设固定执行时长上限，进度通过 `push.send({ job_id, progress, message })` 上报。
- `background.status(jobId)`：返回 `{ job_id, name, state, progress, message, result, error }`，`state` 为 `queued` / `running` / `succeeded` / `failed` / `cancelled`。
- `background.cancel(jobId)`：请求取消任务，运行中的任务在下一次宿主调用边界终止。
- `ws.open(url, options)`：仅后台脚本可调用，建立外部 WebSocket 客户端，支持 `ws://` / `wss://`。`options.headers` 为请求头对象，`options.reconnect` 默认 `true`，`options.reconnectDelayMs` 默认 `3000`。连接建立超时 15 秒。返回连接 id；必须先注册事件再 `ws.start(id)`。
- `ws.on(id, event, handler)`：注册事件，`event` 为 `connecting` / `open` / `message` / `close` / `error`；`message` 回调参数为 `{ id, text, binary }`。
- `ws.start(id)`、`ws.send(id, text)`、`ws.close(id)`：启动连接、发送文本、主动关闭。断线后按 `reconnectDelayMs` 自动重连，后台停止时宿主自动关闭连接。
- `config.get(key)`：读取宿主系统配置，当前只允许 `fulltext_search_enabled`，返回 `{ key, value: boolean }`；未配置时按开启处理。
- `hash.file(key, path, 'sha256')`：Rust 流式计算绑定目录内文件的 SHA-256，返回 `{ hash, size, algorithm }`；大文件不进入 JS 堆。

## 生命周期与后台

- 启用应用时调用 `lifecycle.start`，停用时调用 `lifecycle.stop`。
- `background.script` 在启用后常驻；`background.module` 指定初始化函数，默认 `init`。常驻脚本只处理短调用与事件，不应承担全盘扫描、全量索引等长任务。
- `background.submit(name, payload)` 启动的任务使用独立会话，不受常驻脚本的 30 秒上限限制；任务自身的进度写入 `BackgroundJob`，并同步推送给当前用户页面。任务进程重启后不恢复，需要恢复的长任务由应用在 `init` 中重新提交。
- `timers` 在应用启用后按六段 cron 触发，单次执行超时 60 秒；同一任务不会并发重入。
- `file_hooks` 在绑定目录出现文件变化后触发，单次执行超时 60 秒；多个事件会合并为一次 `changes` 调用。
- 后台或定时脚本异常写入 `app_logs`，来源分别为 `background` / `timer`；文件钩子异常来源为 `file_hook`。

## CLI 隧道协议

`GET /api/skill/tunnel`（WebSocket）使用 Bearer 认证。首帧：

```json
{ "t": "hello", "app_id": "my-app", "name": "web" }
```

服务端回 `{ "t":"ready", "app_id", "name" }`。之后：

- `{ "t":"data", "conn":"...", "b":"base64", "x":"text|binary" }`：浏览器/HTTP 侧数据，`b` 为 base64 字节；`x` 标识原始帧是文本还是二进制。文本帧也可用 `s` 直接传递字符串。
- `{ "t":"close", "conn":"..." }`：连接关闭。
- `{ "t":"res", "conn":"...", "status":200, "headers":{}, "b":"base64" }`：HTTP 隧道响应。

隧道只对管理员连接开放（CLI 隧道接口会校验用户管理员身份）；应用必须已上架且声明了同名隧道。未连接返回 `503`。
