# 应用运行时接口

应用是网盘托管的静态站点 + 可选 QuickJS 脚本。应用包、清单解析与上架管理见 `api/ai_open.md`。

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
| icon | string | 必填。包内图标相对路径，支持 SVG（如 `assets/icon.svg`，≤64 KB）或 PNG/JPEG/WebP/GIF 图片（如 `assets/icon.png`，≤512 KB），随应用列表展示，管理员也可在「应用管理」上传替换 |
| form | string | `static`（页面）或 `tunnel`（通道） |
| render | string | 可选：`embedded`（局部，默认）或 `full`（全屏）。除非用户明确要求全屏，必须使用 `embedded` |
| page | string | 静态页入口，`form=static` 必填且文件存在 |
| entry | object | `{ script, method }`，脚本内导出的入口函数 |
| dirs | array | `[{ key, name, required? }]`，最多 8 项；`key` 小写字母/数字/下划线，≤32；`required` 默认 `true`，为 `false` 时未绑定目录也可打开页面 |
| programs | array | 可选 `[{ key, name, command, required? }]`，声明应用要启动的本机程序，最多 8 项。`key` 小写字母/数字/下划线，≤32，且应用内唯一；`name` 必填，≤40 字；`command` 是不含路径分隔符的可执行文件名（如 `aria2c`）；`required` 默认 `true`。脚本只能按 key 启动，不能传自定义路径或程序名 |
| widgets | array | 可选 `[{ id, name, description, entry, settings?, width, height, min_width?, min_height?, max_width?, max_height?, actions? }]`，声明首页小部件，最多 16 项。`id` 合法 key 且唯一；`name` ≤32 字；`description` ≤120 字；`entry` 是包内 HTML 相对路径；`settings` 可选，是进入「设置」菜单时在弹窗中打开的包内 HTML 相对路径；默认宽高 1–8 格，最小/最大宽高缺省 1/8 且需包含默认尺寸；`max_width` 仅限制移动端（移动端同时最多 4 列），PC 端宽度不受 `max_width` 限制，缩放范围由桌面网格区域决定；`actions` 最多 16 个合法函数名；小部件不单独声明图标，统一复用应用图标 |
| tunnels | array | `[{ name, type }]`，`type` 为 `http`/`ws`/`tcp` |
| lifecycle | object | 可选 `{ start, stop }` 函数名 |
| background | object | 可选 `{ script, module }` 常驻脚本；`script` 是脚本路径，`module` 是启动时调用的初始化函数名（默认 `init`） |
| timers | array | `[{ name, schedule, script, method }]`，六段 cron |
| file_hooks | array | 可选 `[{ dir, script, method, events? }]`，监听绑定目录内的文件变化；`events` 留空表示 `create/update/delete/rename` 全部监听 |
| cli | array | `[{ name, description, input }]`，声明可供 Agent 通过 `app call` 调用的导出函数；最多 32 项，函数名需唯一。声明非空时，只允许调用声明中的函数，其他导出函数返回 `APP_METHOD_INVALID`。`description` 必填且 ≤120 字，`input` ≤400 字；两者合起来必须让看不到应用代码的 Agent 能独立调用：`description` 写清调用约束、模式条件和返回结构，`input` 用可直接作为 `--body` 的 JSON 示例覆盖所有可写字段（包括只在特定模式生效的字段）并体现默认值。`input` 只是示例，不能替代 `description` 中的条件说明；无参数写 `{}`，不要写伪代码或 `?` 占位符 |
| openapi | array | `[{ name, title?, description, input }]`，声明可供用户创建的开放接口密钥按方法授权的 HTTP API；最多 32 项，函数名需唯一合法，`title` 为授权树显示名（≤40 字，建议填写，缺省才回退函数名），`description` 必填且 ≤120 字，`input` ≤400 字。未声明的方法不能通过 `/api/open/v1/apps/{app_id}/{method}` 调用 |
| exports | array | `[{ name, description }]`，对外暴露给其他应用调用的函数；最多 32 项，函数名需唯一且合法，`description` 必填、≤120 字 |
| imports | array | 允许通过 `apps.call` 调用的其他应用 `app_id`；最多 16 项，需唯一 |
| requires | array | 依赖声明 |
| permissions | object | `{ "notify": true, "udp": true, "process": true }`，按需声明；`process` 允许应用按 `programs` 声明启动本机程序 |

> 局部页面（`embedded`）是默认形态。只有用户明确要求全屏时才允许声明 `render: "full"`；未声明 `render` 时按 `embedded` 处理。

> `icon` 必填：必须在 `app.json` 声明包内图标文件，且文件真实存在；不能依赖宿主首字母色块兜底。SVG 图标保持单色线性风格（主题继承色、缩小显示）；PNG/JPEG/WebP/GIF 图片图标不额外加背景，按 100% 宽高填充并强制圆角裁切。

校验失败时提交接口返回 `success=false` 且 `data.errors` 为全部错误。

## 应用数据目录

`app.json.dirs` 声明的是应用私有数据目录，不是普通网盘目录。用户的 AI 目录授权、Skill 的 `fs` 文件接口和普通文件管理接口都不能读取或修改这里的数据；应用上线后数据由应用自己管理。Agent 需要查询或写入时，先通过 `app status <app_id>` 查看 `cli` 声明，再调用 `app call`。未声明 `cli` 的应用没有 Agent 数据接口，只能由用户在页面操作。

## 小部件

应用可在 `app.json.widgets` 声明首页小部件，最多 16 项；只对已上架、用户已启用且 required 目录已绑定的应用展示。每个小部件是一份独立的 HTML 入口，宿主通过 iframe 渲染并注入 `BF_APP` 与 `bf.js`，同时附加 `?lang=zh|en&theme=light|dark|ink` 查询参数：

```json
{
  "widgets": [
    {
      "id": "today_events",
      "name": "今日事项",
      "description": "显示今天的全部日程",
      "entry": "widgets/today-events.html",
      "width": 3,
      "height": 3,
      "min_width": 2,
      "min_height": 2,
      "max_width": 4,
      "max_height": 8,
      "actions": ["eventList", "eventSetCompleted"]
    }
  ]
}
```

### 清单与尺寸

- `id` 为小写字母/数字/下划线组成的合法 key（≤32，唯一）；`name` 必填且 ≤32 字；`description` ≤120 字；`entry` 与可选的 `settings` 必须是包内相对 HTML 路径且文件真实存在；需要设置菜单时在 `settings` 声明设置页路径。
- 小部件不支持单独的 `icon` 字段，也不需要提供或上传图标文件；小部件目录中的 `iconUrl` 直接复用应用 `app.json.icon` 所声明的应用图标（包含管理员在「应用管理」更换后的图标）。
- `width` / `height` 是默认格数，范围 1–8；`min_width` / `min_height` / `max_width` / `max_height` 缺省为 1 / 1 / 8 / 8，且必须包含默认尺寸。
- `actions` 最多 16 个合法的导出函数名（不重复），列出小部件及设置页会通过 `bf.call` 调用的函数；对应函数必须在入口脚本中导出。
- 宽高统一用桌面单元格数量表示；PC 布局按绝对格坐标定位，宽度不受 `max_width` 限制并按桌面网格区域缩放；移动端布局按 4 列流式网格跨格排布并受 `max_width`（最多 4 列）限制。PC 与移动端布局分别保存在 `pc_layout` / `mobile_layout`。
- 小部件入口通过 `GET /api/apps/{app_id}/widget/{widget_id}` 访问，需要登录、应用处于 `active` 状态且声明了对应 `widget_id`；声明 `settings` 时，设置页通过 `GET /api/apps/{app_id}/widget/{widget_id}/settings` 访问。两个路由都以 `text/html; charset=utf-8`、`Cache-Control: no-store` 返回注入 SDK 后的 HTML，并设置 `window.BF_APP.mode = "widget"`。
- 小部件与设置页的 SDK 使用共享 WebSocket 模式：首页只维护一条 `GET /api/widgets/ws` 连接，页面内的 `bf.call`、`bf.onPush`、`bf.channel` 都由 `bf.js` 通过 `postMessage` 交给宿主，在共享连接上按请求 ID / 应用与频道多路复用；响应、推送和频道消息再转发回对应 iframe。页面代码无需感知传输方式，也不能自行 `fetch`、`XMLHttpRequest` 或 `new WebSocket` 请求应用接口/通知，否则会绕过首页共享连接。普通应用页面保持 `mode = "http"`，`bf.call` 直接走 HTTP，`bf.onPush` 走应用独立推送连接。
- `POST /api/ai/launcher/widgets/list` 返回当前用户可添加的小部件目录，每项含 `id`、`appId`、`widgetId`、`name`、`description`、`appName`、`iconUrl`（复用应用图标）、`entryUrl`、`settingsUrl`（未声明为 `null`）、`width`、`height`、`minWidth`、`minHeight`、`maxWidth`、`maxHeight`、`actions`。

### 页面与宿主交互规范

- 小部件 HTML 必须是自包含的单文件页面，CSS 与 JS 内联，不引用包内其他相对路径静态资源或外部 CDN；仅内置小部件允许通过同源绝对路径 `/api/apps/{app_id}/site/...` 加载随应用打包的本地脚本（如离线实时同步所需的浏览器版 Yjs），仍禁止加载任意外部网络脚本。页面在 iframe 内以 `100%` 宽高渲染，`html, body` 设置 `margin: 0; height: 100%; overflow: hidden`，内容超出时由内部列表滚动，不得固定假设默认格数宽度。
- 必须适配 `min_width/min_height` 到最大尺寸的所有可用空间：窄尺寸下标题、文件名等单行省略，宽尺寸下允许展示更多信息，不能出现横向滚动条或内容溢出。
- 主题通过 `?theme=light|dark|ink` 传入：将 `document.documentElement.dataset.theme` 设为该值，三套主题都要保证文字、背景、边框、进度条、错误/成功状态的对比度；不要依赖宿主的 Element Plus CSS 变量（iframe 内不加载）。字体使用系统无衬线字体栈。
- 语言通过 `?lang=zh|en` 传入：设置 `document.documentElement.lang`，所有标题、按钮、状态、错误和空态文案都要提供中英文；内置应用的目录名称和描述在宿主 `frontend/src/i18n/locales/{zh,en}.ts` 的 `launcher.widgets.{appId}_{widgetId}` 中同步提供。
- 宿主会在顶部固定覆盖约 26px 的拖拽条用于拖动小部件，内容需预留顶部空间（建议 `padding-top: 28px`）；右下角有宿主常驻的「⋯」菜单（PC 还有缩放手柄），不要把关键按钮放在右下角，必要时增加底部或右侧留白。小部件内部交互（点击、输入、标记完成等）必须通过 `bf.call(method, payload)` 调用本应用导出函数完成；通知必须通过 `bf.onPush(handler)` 订阅；实时协作/频道消息必须使用 `bf.channel(name)`，禁止直接请求 `/api/apps/...` 接口或自建 WebSocket，也不要依赖 `alert` / `confirm` / 原生右键菜单。
- 必须处理加载中、加载失败重试、空数据、正常内容和操作失败提示；异步操作要防重复点击，失败时回滚乐观更新并展示可读错误（`NOT_LOGGED_IN` / `APP_NOT_AVAILABLE` 等不可用状态不要显示原始错误码）。
- 宿主在窗口重新聚焦、页面恢复可见或关闭设置弹窗后会通过 `postMessage` 发送 `{ type: 'bf-widget-refresh' }`；小部件监听 `message` 时先校验 `event.origin === location.origin`，收到后按需重新拉取数据。也可以监听 `visibilitychange` 在页面可见时刷新；定时刷新只在页面可见时执行，并避免上一次请求未完成时重复发起。后台刷新成功后直接更新已有内容，不要整块闪回加载态。
- 内置小部件的数据更新统一采用「低频轮询兜底 + 应用 `push.send` 推送实时刷新 + 宿主 `bf-widget-refresh`」：写操作完成后由应用脚本发送明确的变更事件（如 `schedule.changed`、`downloads.changed`），小部件通过 `bf.onPush` 订阅后立即刷新；轮询间隔保持低频（任务进度类可用 3 秒，普通列表类不超过 60 秒）。刷新必须做防重入与合并队列：正在加载或本地操作未完成时只标记待刷新一次，完成后补拉最新数据，不并发重复请求、不丢弃推送、不清空正在提交的乐观状态。

### 设置菜单协议

- 只有声明 `settings` 的小部件才会在 PC 右键菜单及 PC/移动端右下角「⋯」菜单中显示「设置」项；小部件自身不内嵌设置入口，设置统一从宿主菜单进入。点击后宿主在屏幕中央打开弹窗 iframe 加载设置页（同 SDK 注入与 `?lang=&theme=` 参数），弹窗底部由宿主提供「取消」和「保存」按钮。
- 设置页加载并读取当前配置成功后，向宿主发送 `{ type: 'bf-widget-settings-ready' }`；未发送 ready 前宿主「保存」按钮保持禁用。
- 设置页内的选择（切换笔记、取消选择等）只修改页面本地草稿，不能立即调用导出函数写入配置；只有收到宿主发送的 `{ type: 'bf-widget-settings-save' }` 后才提交。提交成功回复 `{ type: 'bf-widget-settings-saved', ok: true }`，宿主关闭弹窗并重新加载该小部件；提交失败回复 `{ type: 'bf-widget-settings-saved', ok: false }`，宿主保持弹窗打开，设置页需展示错误并允许重试或修改选择。
- 用户点击「取消」或直接关闭弹窗时，设置页内的草稿必须丢弃，不写入任何配置；所有 `postMessage` 同样校验 `event.origin === location.origin`。
- 配置保存到应用自己的数据目录（随用户目录绑定隔离），不要写到普通网盘目录。设置页需覆盖加载中、加载失败重试、空列表、搜索无结果和当前配置失效（如笔记本加密/笔记被删除）等状态，并提供「取消选择」等恢复默认的入口；保存后小部件重新加载时应读取最新配置。

### 内置小部件说明

- 内置日程应用提供 `today_events`（今日事项）小部件，调用 `eventList` 与 `eventSetCompleted` 读写完成状态；日程新增、修改、删除与完成状态变更后脚本发送 `schedule.changed` 推送，小部件订阅 `bf.onPush` 立即刷新，并保留 60 秒轮询兜底。
- 内置云笔记应用提供 `quick_note`（快速记录）小部件，声明 `settings` 页 `widgets/quick-note-settings.html`；设置页用 `quickNoteOptions` / `quickNoteSelect` / `quickNoteClear` 选择或取消一篇非加密笔记，仅在点击弹窗底部「保存」后提交选择。小部件用 `quickNoteWidgetGet` 读取所选笔记元数据，通过 `bf.channel('notes')` 加入同一 Yjs 文档实时编辑并自动同步，没有保存按钮、保存操作或冲突弹窗；加密笔记本会被拒绝。通过 `noteSyncSet` 可以按笔记开启或关闭实时同步（默认开启），被快速记录小部件引用的笔记强制开启且拒绝关闭（`QUICK_NOTE_WIDGET_IN_USE`），选择该笔记作为快速记录目标时会自动清除其禁用状态。
- 内置离线下载应用提供 `progress`（下载进度）小部件，使用 `taskList` 每 3 秒轮询兜底刷新任务列表、进度、下载/上传速度与做种/错误状态，同时订阅 `downloads.changed` 推送在新增、启动、暂停、取消、删除、删除文件与重启守护进程后立即刷新。

### 开发验收清单

- 在移动端 4 列网格和 PC 桌面分别添加小部件，验证拖动、缩放、移除、右键/「⋯」菜单与刷新后布局保持；测试默认尺寸、最小尺寸和较宽/较高尺寸。
- 在 `light` / `dark` / `ink` 三套主题与 `zh` / `en` 两种语言下逐项检查标题、空态、加载态、错误态和交互控件，无文字截断、重叠或对比度问题。
- 验证点击小部件内交互按钮能保存并支持失败回滚；声明 `settings` 时验证「取消不生效、保存后生效并刷新」、搜索、清除选择和配置失效提示。
- 控制台无未处理异常；页面不产生外部网络请求；不修改宿主 DOM，不调用浏览器原生弹窗。

## 程序声明与查找

`app.json.programs` 声明应用要启动的本机程序。宿主按 `command` 在进程内做类似 `which` 的跨平台查找（Windows 使用 `PATH` + `PATHEXT`，Linux/macOS 使用 `PATH` + 可执行位），不调用系统 `which` 命令。

- 用户在应用「设置」里为每个 `programs.key` 选择完整程序路径；未选择时使用自动查找结果。选择路径会按用户保存，只影响该用户。
- 自动查找失败且用户没有选择路径时，打开应用会返回 `APP_NO_PROGRAM`，调用 `process.*` 返回 `E_PROGRAM`。
- 脚本只能通过 `process.run(key, args)` / `process.start(key, args)` 按声明的 key 启动，不能传自定义程序路径或命令名。
- `required: false` 的程序缺失不会阻止打开页面；应用需要在脚本里处理 `E_PROGRAM`。

## 应用调用

### `POST /api/apps/{app_id}/{method}`

需登录，应用必须已上架、目录绑定齐全。请求体作为 `payload` 传给入口函数，响应为函数返回值（JSON）。脚本抛错时返回 `{ success:false, fail_code, detail }`；自定义 `err.code` 会作为 `fail_code`。

脚本可返回特殊文件描述，由 Rust 在 QuickJS 之外处理，文件内容不进运行时：

- 下载：`fileRef(key, path, { name, mime })` → `{ "__bfFile": { key, path, name, mime } }`。接口直接返回文件流（`X-BF-File: 1`），支持大文件。
- 上传：`uploadRef(key, path, { name, create })` → `{ "__bfUpload": { key, path, name, create } }`。接口不写文件，只签发一次性上传票据，返回 `{ "__bfUpload": { token, name } }`。

页面应使用 `bf.file(method, payload, options)` 下载、`bf.save(method, fileOrBlob, payload)` 上传，不直接请求文件字节接口。`bf.file` 的 `options` 支持 `onProgress(loaded, total)`、`onRetry(attempt, error)`、`signal`、`retry`、`retryDelay`、`expectedSize`；需要进度、取消或重试时使用流式下载，失败后按 `retryDelay`（默认 1000ms）带 `Range` 从已接收字节继续。

需要按区间/流式读取文件片段时使用 `bf.openFile(method, payload, options)`（`options` 支持 `expectedSize`、`signal`、`retry`、`timeout`），返回句柄：`size` 为文件总字节数（首次响应后更新），`read(start, length, options)` 请求 `Range: bytes=start-(start+length-1)` 并返回 `{ data: ArrayBuffer, offset, total }`（完整 206 响应，length 超出文件尾时服务端按文件长度截短），`stream({ start, chunkSize })` 返回异步迭代器逐块读取；`method` 必须返回 `fileRef`。小部件桥接模式不支持文件区间读取。文件响应会带 `Content-Length` 和 `Accept-Ranges: bytes`；请求带 `Range` 时返回 `206 Partial Content`、`Content-Range` 与 `X-BF-File: 1`，不可满足的范围返回 `416`，范围非法返回 `APP_RANGE_INVALID`，服务端忽略范围返回 `APP_RANGE_UNSUPPORTED`。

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

自制应用完成后，Agent 必须向用户明确说明以下两件事，不能只丢一个方法名：

1. **访问地址**：`POST <BrookFile 地址>/api/open/v1/apps/<app_id>/<method>`。本地调试可用 `http://localhost:8080`（前端代理）或 `http://localhost:3000`，生产环境换成用户实际域名。外部设备或脚本回调时，用户需要的是完整可访问地址。
2. **密钥生成位置**：在「个人中心 → API 管理 → 新建密钥」中勾选「<应用名> → <title>」，创建后立即复制完整 token；完整 token 只展示一次，之后只能重新生成。

```bash
curl -X POST https://<BrookFile 地址>/api/open/v1/apps/<app_id>/<method> \
  -H "Authorization: Bearer bfk_..." \
  -H "Content-Type: application/json" \
  -d '{"...":"..."}'
```

请求头固定为 `Authorization: Bearer bfk_...`，`Content-Type: application/json`。Agent 不应把 token 写进应用前端代码或提交到仓库；需要 token 的外部设备/脚本由用户自行填写。

宿主 API 管理的通用说明只介绍内置能力（如消息推送）；自制应用的功能说明和接入方式由开发该应用的 Agent 在交付时提供给用户，不写入宿主的通用说明。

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

`GET /api/apps/{app_id}/media/{method}` 是 `POST /api/apps/{app_id}/{method}` 的 GET 形态：查询串按键值转成字符串 payload 后调用同一方法，脚本返回 `fileRef` 时直接输出文件流，支持 `Range`。用于 `<video src>`、`<img src>` 这类只能发 GET 的场景，认证走同源 Cookie。

`/_appkit` 资产不校验登录，版本必须等于宿主当前版本，不匹配返回 `404`；命中后带 `Cache-Control: public,max-age=31536000,immutable`。内置应用只从该路径引用 UI 资产，不自带 Element Plus、不写死颜色。

### 静态资源缓存

- 内置应用的入口 HTML 使用 `Cache-Control: no-store`，每次打开重新取；`assets/` 下带内容 hash 的文件（如 `index-DEEyGIdP.js`）使用 `public,max-age=31536000,immutable`，内容不变时长期命中缓存。
- 内置应用没有内容 hash 的文件使用 `no-cache`，避免文件被替换后继续命中旧缓存。
- 自制应用的入口 URL 是 `/api/apps/{app_id}/site/v{revision}/`，`revision` 存在 `meta.json`，由服务端在管理员接受更新时递增。版本路径下的非 HTML 资源使用 `public,max-age=31536000,immutable`；旧的 `/site/` 路径会重定向到当前版本路径。
- 自制应用的资源引用应使用相对路径或 `bf.site(path)`，不要写死 `/api/apps/{app_id}/site/assets/...`，否则更新后仍可能命中旧路径。

页面里的 `bf` 提供 `call(method, payload)`、`file(method, payload)`、`openFile(method, payload, options)`、`save(method, fileOrBlob, payload)`、`onPush(handler)`、`channel(name)`、`tunnel(name)`、`app`、`setTheme`、`onTheme`、`chrome`。`bf.file` 返回 `Blob`；`bf.openFile` 返回按区间读取文件的句柄（见「应用调用」）；`bf.save` 先调用脚本方法取得上传票据，再把文件以 `multipart/form-data` 直接流式写入 Rust，文件内容不经过 QuickJS。`bf.app` 为 `{ id, appId, name, version, revision, api, mode, tunnels }`，`mode` 为 `http`（普通应用页面）或 `widget`（首页小部件与设置页）；`bf.site(path)` 返回当前应用带 revision 的静态资源地址；`bf.tunnel(name)` 对 `http` 返回 `{ url(path), request(path, init) }`，对 `ws`/`tcp` 返回 `{ connect() }`。`bf.channel(name)` 支持 `send`、`onmessage`、`onopen`、`onclose`、`onpeers` 属性与指数退避重连。

`bf.theme()` 返回当前主题 `light` / `dark` / `ink`；`bf.onTheme(handler)` 注册后立即以当前主题回调一次，运行中主题切换时再次回调。宿主打开应用时在 iframe URL 带 `?theme=light|dark|ink`，运行中通过 `bf:theme` `postMessage` 同步；应用可直接用 `html.dark` / `html.ink` 选择器适配，也可订阅 `bf.onTheme` 手动切换样式。宿主还会把当前启用的自定义皮肤注入到应用与设置页 iframe（设置 `html[data-skin]`、追加皮肤样式和脚本），使用 Element Plus `--el-*` 变量或宿主变量的界面会自动跟随皮肤；写死颜色不会跟随，且不要移除或覆盖宿主注入的 `data-skin` 属性和皮肤样式节点。

`bf.chrome` 用于修改宿主应用工具栏：`available` 表示当前是否嵌在宿主中；`setTitle(title)` 修改标题；`hideTitle()` / `showTitle()` 隐藏或显示宿主标题栏（全屏模式为 `AiAppRunner` 顶部工具栏，局部模式为 `Home` 顶部标题栏），`isTitleVisible()` 返回最近一次设置的状态；`setTitleOverlay(enabled)` 让标题栏改为覆盖在应用内容之上、不占据布局高度，显隐不改变 iframe 尺寸，`isTitleOverlay()` 返回当前状态，`onInset(handler)` 立即回调并持续推送顶栏高度（用于应用自行预留顶部留白），返回取消监听函数；`setActions([{ id, label, icon }])` 设置最多 6 个扩展按钮，`addAction(action)` 追加一个，`removeAction(id)` 删除一个，`clearActions()` 清空；`icon` 可选 `back`、`refresh`、`folder`、`star`、`bookmark`、`toc`、`fullscreen`、`notes`、`settings`、`document`、`plus`、`edit`、`delete`、`lock`、`key`、`search`；`onAction(handler)` 监听按钮点击，返回取消监听函数。`onBeforeClose(handler)` 注册关闭前拦截，`handler` 返回 `true` 表示允许关闭、`false` 表示取消，异步返回也支持；未注册时宿主直接关闭。

`bf.openFile(method, payload, { expectedSize, signal, retry, timeout })` 返回 `{ size, read(start, length, { signal, retry, timeout }), stream({ start, chunkSize, signal }) }`。`read` 发起带 `Range` 头的请求并返回 `{ data, offset, total }`；`stream` 从 `start` 起以 `chunkSize`（默认 131072 字节）为块异步迭代 `{ offset, data, total }`。每次调用仍走 POST 方法，响应不进入 JSON，直接按二进制返回指定字节区间。

`bf.chrome.enterFullscreen()`、`exitFullscreen()`、`toggleFullscreen()`、`isFullscreen()` 与 `onFullscreenChange(handler)` 由宿主执行全屏：全屏对象是包含标题栏与关闭按钮的整个 runner 容器，`iframe` 不直接调用浏览器 Fullscreen API。宿主通过 `bf:chrome-title`、`bf:chrome-title-visible`、`bf:chrome-actions`、`bf:chrome-action`、`bf:chrome-close-request`、`bf:chrome-close-response`、`bf:chrome-fullscreen`、`bf:fullscreen-state` 消息通信，按钮显示在工具栏最右侧。标题栏默认显示；调用 `hideTitle()` 后隐藏并让出空间（开启 `setTitleOverlay(true)` 时改为覆盖层，隐藏只改变可见性、不改变内容区尺寸），`showTitle()` 恢复。移动端工具栏按钮只显示图标、不显示按钮文字，标题文本仍显示。

## 调试模式（dev）

`app submit --dev` / `app update --dev` 复用同一套上传与包存储：新应用写 `apps/<app_id>/`；尚未上架的 dev 应用再次更新也覆盖根包；只有已上架应用的更新写 `apps/<app_id>/pending/`。不创建独立调试仓库。dev 会话由 CLI 或管理员创建，默认 TTL 10 分钟；到期休眠会同时停止 dev 后台、后台任务和定时器，不删除包、日志或数据，`app dev resume` 或管理员启动调试用同一个包恢复。dev 会话完整启动 `background.js` 和定时器，后台与正式应用隔离。

| 接口 | 说明 |
| --- | --- |
| `GET /api/dev-apps/{app_id}/site`、`GET /api/dev-apps/{app_id}/site/{tail:.*}` | dev 静态页面；必须属于该 dev 会话创建者，休眠返回 `DEV_SLEEPING` |
| `POST /api/dev-apps/{app_id}/{method}` | dev 方法调用；支持浏览器会话或 CLI Bearer |
| `GET /api/dev-apps/{app_id}/media/{method}` | dev 方法调用的 GET 形态，查询串转 payload，脚本返回 `fileRef` 时输出文件流并支持 `Range` |
| `POST /api/dev-apps/{app_id}/upload?ticket={token}` | dev 文件上传，票据与正式上传相同 |
| `GET /api/dev-apps/{app_id}/ws`、`GET /api/dev-apps/{app_id}/ws/{channel}` | dev 推送流与频道 WS，房间为 `dev:<app_id>` 前缀 |
| `ANY /api/dev-apps/{app_id}/tunnel/{name}[/{tail:.*}]` | dev HTTP/WS 隧道，走 dev 会话与 dev 包，未连接返回 503 |
| `POST /api/skill/app/submit?dev=1` / `POST /api/skill/app/update?dev=1` | 上传后创建 dev 调试会话并自动生成全局调试目录，默认未启动 |
| `POST /api/skill/app/dev/settings` | `{ app_id, ttl_minutes }` 设置 1–1440 分钟 TTL |
| `POST /api/skill/app/dev/status` | 查看 dev 会话、包版本、自动生成的全局调试目录、`cli` 函数声明、后台状态和预览地址 |
| `POST /api/skill/app/dev/close` / `resume` / `destroy` / `clean` | 休眠 / 用同一全局调试目录启动 / 删除 dev 包、会话和 `dev-apps/<app_id>` 全局调试目录 / 只清理 `dev-apps/<app_id>` 调试数据并保留调试包与会话 |

dev 页面注入的 `BF_APP.api` 为 `/api/dev-apps`，因此 `bf.call`、`bf.file`、`bf.save` 自动走 dev 接口。调试目录使用服务器工作目录下的全局目录 `dev-apps/<app_id>/<dir_key>`，按 `app.json.dirs` 自动生成，不依赖用户根目录、AI 授权目录或正式 `app_bindings`，不需要也不支持设置目录。AI 和用户均可自由启动或关闭调试；dev 运行时对声明的调试目录拥有完整读写删除权限。缺少目录配置时启动会直接创建，不再返回 DEV_DIR_NOT_BOUND。预览按调试包的 `render` 声明选择全屏或局部，与转正后的正式应用一致。调试数据默认保留 30 天，AI 可通过 `app dev clean` 主动清理，30 天未启用过调试会自动强制清理；转正不清理，`app dev destroy` 或管理员删除应用时立即清理。

管理员可在「应用管理」看到 `dev` 状态，并执行启动调试、关闭、删除或转正；转正（上架或接受更新）复用现有流程，不重新打包上传，保留 `dev-apps/<app_id>` 全局调试数据。

## 内置应用

内置应用不再编译进二进制。发布时每个应用打成未压缩的 `builtin-apps/{app_id}.tar`，并在二进制同级生成 `builtin-apps.json` 清单；运行时只读取 tar 头建立“路径 → offset + size”索引，不解压、不写缓存，页面、图标、QuickJS 入口和模块都按需从 tar 读取。开发环境仍可直接使用 `backend/builtin-apps/{app_id}/` 目录。升级时建议整目录替换 `builtin-apps/`，清单外的旧 tar 不会加载；删除 `builtin-apps/` 后网盘本体仍可运行，只是没有内置应用。

电子书、云笔记、密码库、日程、离线下载是独立前端 SPA：源码在 `frontend/apps/{app_id}`，复用 `frontend/src` 里的老组件与 store，业务接口在各应用自己的 `src/api.ts` / `src/ebook.ts` 中直连 `bf.call` / `bf.file` / `bf.save`，不再请求旧 `/api/*` 业务路由。构建命令：`npm run build:apps`，产物直接输出到 `backend/builtin-apps/{app_id}/site`，`app.json` 的 `page` 指向 `site/index.html`。当前内置应用：

| app_id | 名称 | 绑定目录 key |
| --- | --- | --- |
| `notes` | 云笔记 | `notes` |
| `passwords` | 密码库 | `vault` |
| `ebooks` | 电子书 | `library`（元数据目录）、`books`（电子书文件夹） |
| `schedule` | 日程 | `data` |
| `downloads` | 离线下载 | `data`（元数据）、`download`（下载保存） |
| `videos` | 视频 | `videos`（视频目录）、`data`（配置目录：`videos.db` 观看进度、缩略图与失败记录，`thumbs/` 缩略图） |

内置应用没有 `enabled` 偏好时，`/api/ai/apps/list` 会写入并返回停用状态，用户完成设置后手动启用；启动时已有的上架逻辑会把它们置为 `active`。管理员可下架、重新上架内置应用，但删除返回 `BUILTIN_APP_PROTECTED`。

### 文件下载

脚本返回 `fileRef` 后，`POST /api/apps/{app_id}/{method}` 直接返回文件流，`Content-Type` 取自描述，附带 `X-BF-File: 1`、`Content-Length` 和 `Accept-Ranges: bytes`。Rust 校验目录绑定和越界后异步读取文件，文件内容不进入 QuickJS。请求带单区间 `Range: bytes=start-end`、`bytes=start-` 或 `bytes=-suffix` 时返回 `206 Partial Content` 和 `Content-Range: bytes start-end/total`，越界范围返回 `416`，多区间按第一段处理。页面可用 `bf.openFile` 按 128KB 等固定块大小按需读取。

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
| `GET /api/widgets/ws` | 首页小部件共享连接（仅宿主 `bf.js` 桥接使用）；客户端帧 `{ "t":"call", "id", "app", "method", "params" }` 返回 `{ "t":"result", "id", "success", ... }`，`{ "t":"subscribe"|"unsubscribe", "app" }` 管理通知订阅，服务端推送 `{ "t":"push", "app", "data": ... }` |

频道名只允许字母、数字、`_`、`-`。推送与频道仅对已启用应用的定时任务、后台脚本和页面开放。

### 隧道

| 接口 | 说明 |
| --- | --- |
| `ANY /api/apps/{app_id}/tunnel/{name}/{tail:.*}` | `http` 隧道：原样转发方法、请求体与头，剥掉前缀；30 秒超时 |
| `GET /api/apps/{app_id}/tunnel/{name}` | `ws`/`tcp` 隧道：升级为 WebSocket，双向转发；文本按 `{t:"msg",data}` 包装，二进制原样 |

隧道必须先由应用侧 CLI 连上 `/api/skill/tunnel` 并声明 `hello`，且应用声明了同名隧道。未连接返回 `503`。

## 脚本模块

```js
import { fs, sqlite, text, http, notify, push, log, channel, background, config, ws, udp, dirs, process, fileRef, uploadRef, expr } from 'bf';
```

- `fs(key)`：返回绑定目录句柄，方法 `list(path)`、`stat`、`read(path, encoding)`、`createReadStream(path, { encoding, highWaterMark, start, end })`、`write`、`mkdir`、`remove`、`delete`、`purge`、`rename`；也支持 `fs.list(key, path)`、`fs.createReadStream(key, path, options)` 静态写法。`createReadStream` 以有界块流式读取文件（`highWaterMark` 限制在 1KB–1MB，默认 256KB），返回 `{ read(), close(), bytesRead, lastBytes }` 并支持 `for await`/`Symbol.asyncIterator`；`read()` 按 Node.js 风格返回下一个字符串块或 `null`，`encoding` 支持 WHATWG 编码名（如 `utf8`、`gb18030`、`big5`、`utf-16le`、`shift_jis`，非 UTF-8 编码同样按原始字节边界截断块），`encoding: 'base64'` 返回 Base64 原始字节块，文件内容不会整本读入 QuickJS；`bytesRead`/`lastBytes` 记录累计及最近一次读取消费的原始字节数。底层宿主操作为 `fs.readRange`（参数 `{ key, path, offset, length, encoding }`，返回 `{ data, consumed, eof, total }`）。`remove`/`delete` 没有永久删除参数：用户开启回收站时移入回收站，关闭时彻底删除，应用不需要也不能选择删除方式。`purge` 是应用数据缓存的永删除入口，只对 `data` 目录内的单个文件生效（`E_DENY` 拒绝其他 key 和目录），删除后不进回收站、不可恢复，文件已不存在时返回 `missing: true`。大文件不要用 `read` 返回给页面。
- `dirs.path(key, relative?)`：把绑定目录 key 和相对路径解析成真实操作系统绝对路径，返回字符串。`relative` 不能是绝对路径、不能包含 `..` 或 NUL；不存在的输出文件按已存在的父目录解析。用于给命令行程序传路径参数。
- `process.run(key, args?, options?)`：按 `app.json.programs` 声明的 key 启动程序并等待退出，返回 `{ exitCode, stdout, stderr, timedOut, durationMs }`。需要 `permissions.process`。`options.timeoutMs` 默认 10000，最大 60000；`options.maxOutputBytes` 默认 256 KB，最大 1 MB；`options.cwd` 可以是绑定目录绝对路径或 `{ key, path }`，必须落在应用绑定目录内，不传时默认第一个已绑定目录。
- `process.start(key, args?, options?)`：按声明的 key 启动常驻进程，返回 `{ id, pid }`。`options.capture` 默认 `false`，为 `true` 时缓冲 stdout/stderr；`options.stdin` 默认 `false`，为 `true` 时才可写入；`options.maxBufferBytes` 默认 256 KB，最大 4 MB；`options.cwd` 规则同 `process.run`。
- `process.read({ id, stream?, offset?, maxBytes? })`：增量读取常驻进程输出，`stream` 为 `stdout`/`stderr`，返回 `{ data, nextOffset, eof, truncated, exitCode }`。
- `process.write(id, data)`：向常驻进程 stdin 写入文本；启动时 `stdin` 必须为 `true`。
- `process.stop(id)`：停止常驻进程。应用停用或用户关闭应用时，宿主会停止该用户在该应用下启动的进程。
- `fileRef(key, path, { name, mime })`：返回下载文件描述，由 Rust 直接流式输出。
- `uploadRef(key, path, { name, create })`：返回上传目标描述，由 Rust 签发票据并流式落盘。
- `sqlite.open(key, path)`：在绑定目录打开 SQLite，返回 `Database`（`exec`、`query`、`transaction`、`close`）。
- `text.encode/decode/detectEncoding/byteLengths/tokenize`：文本处理。`decode(value, encoding?)` 解码 Base64 字节（默认 `utf8`）；`detectEncoding(value)` 根据 Base64 字节内容自动检测编码并返回编码名（如 `utf-8`、`gb18030`、`big5`、`utf-16le`、`shift_jis`）；`byteLengths(values, encoding?)` 批量计算字符串在指定编码下的原始字节长度，返回长度数组；`tokenize` 分词。
- `http.request(options)`：受限 HTTP 请求。`url` 只支持 `http/https`；`method` 默认 `GET`；`headers` 为对象；`body` 为字符串或 JSON；`retries` 为网络错误重试次数（0–20，默认 0），`retryDelayMs` 为每次重试间隔（默认 150ms，最大 5000ms）；返回 `{ status, headers, body }`。
- `notify.send({ title, body, level })`：发通知给当前用户，需 `permissions.notify`；dev 预览状态下发出的通知标题会自动加上 `【预览】`。
- `udp.send({ host, port, data, encoding?, broadcast? })`：发送 UDP 数据包，需 `permissions.udp`。`encoding` 支持 `utf8` / `hex` / `base64`，默认 `utf8`；`broadcast: true` 开启广播，可发往 `255.255.255.255`；单次上限 4096 字节；返回 `{ bytes, host, port }`。WOL 魔术包为 6 字节 `ff` 加目标 MAC 重复 16 次，发往广播地址的 9 或 7 端口。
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

### 表达式计算 `expr`

```js
import { expr } from 'bf';
const passed = expr.eval("score >= 60 && level != '低'", { score: 85, level: '高' });
```

`expr.eval(expression, params?)` 仅在小程序服务端脚本（入口方法、后台任务、定时任务等）可用，无需声明额外权限；浏览器页面侧不提供该入口。

- `expression` 必须是非空字符串，去除首尾空白后不能为空，长度不超过 2000 个字符。
- `params` 可省略或传 `undefined`，视为空对象；传了则必须是普通对象。字段名作为表达式变量名，需以字母或下划线开头，只能包含字母、数字、下划线；多余且类型合法的字段不参与计算。
- 参数值只支持数字（有限数）、字符串、布尔值、`null`、有效日期对象（`Date`）；对象、数组、函数、`undefined`、NaN、Infinity、无效日期等都会直接报错。调用不修改传入的参数对象。
- 同步返回结果，类型为数字、字符串、布尔值、`null` 或日期对象。
- 支持的字面量：数字、单引号或双引号字符串（支持 `\\`、`\'`、`\"`、`\n`、`\r`、`\t`、`\b`、`\f`、`\v` 转义）、`true`、`false`、`null`。
- 支持的运算：`+ - * / %` 与一元负号；`== != < <= > >=`；`&& || !`；三元条件 `条件 ? 值1 : 值2`；圆括号；函数调用。不支持对象字段、数组取值、集合运算、循环、语句、脚本执行和自定义函数；未列出的 JavaScript 语法和运算符（如 `===`、`!==`、`**`、`??`、位运算、`this`）也不支持并报 `E_EXPR`。
- 所有内置函数都必须按签名传入准确数量的参数，参数个数不符报 `E_EXPR`。
- `+` 只在两个数字之间做加法、两个字符串之间做拼接，数字和字符串混用报类型错误。
- `&&`、`||`、`!` 只接受布尔值并支持短路；三元条件的条件部分必须是布尔值，只计算命中的分支。
- 比较规则：数字与数字按数值比较；字符串与字符串按字符编码顺序比较；日期与日期按绝对时间点比较。空值可与任意类型做 `==` / `!=` 比较，只有空值之间相等；其他不同非空类型做 `==` / `!=` 返回 `false` / `true`，做大小比较报类型错误。除以零、对零取余、非有限数结果（溢出、负数开方等）都报错。
- 数学内置函数（参数都必须为数字）：`abs(x)`、`min(a, b)`、`max(a, b)`、`floor(x)`、`ceil(x)`、`round(x)`、`pow(x, y)`、`sqrt(x)`。`round` 四舍五入，恰好 `.5` 时远离零取整（`round(1.5)` 为 2，`round(-1.5)` 为 -2）；`sqrt` 负数报错。
- 字符串内置函数（参数都必须为字符串）：`len(text)` 返回字符数（汉字、表情各算 1 个字符）；`contains(text, part)`、`startsWith(text, prefix)`、`endsWith(text, suffix)` 返回布尔值；`lower(text)`、`upper(text)`、`trim(text)` 返回字符串。
- 日期内置函数：`dateAdd(value, amount, unit)`。`value` 必须是有效日期对象，`amount` 必须是整数（正数往后加、负数往前减），`unit` 只支持 `"hour"` 或 `"day"`（一天按 24 小时计），返回新的日期对象；数量不是整数、单位非法、日期无效或结果超出有效日期范围时报错。
- 日期通过 JavaScript `Date` 对象传入和返回；只支持先后比较、相等比较和 `dateAdd` 按小时 / 天加减，不提供当前时间、格式化、拆分年月日、按月 / 年加减和时区换算；普通字符串不会被自动解析为日期；无效日期对象报错。
- 函数名区分大小写，除上述函数外不能调用任何函数，也不能访问文件、网络、宿主能力或其他应用。表达式是纯计算，不产生外部副作用。
- 所有失败都同步抛出 `Error`，错误对象的 `code` 为 `E_EXPR`，`message` 为明确的中文原因（可区分表达式为空 / 过长、参数对象不合法、参数值类型不支持、语法错误、变量未传、类型不匹配、除以零 / 取余为零、结果非有限数、日期无效或日期单位 / 数量非法、未知函数等）；可用 `try/catch` 捕获并读取 `code` 与 `message`。

## 生命周期与后台

- 启用应用时调用 `lifecycle.start`，停用时调用 `lifecycle.stop`。
- `background.script` 在启用后常驻；`background.module` 指定初始化函数，默认 `init`。常驻脚本只处理短调用与事件，不应承担全盘扫描、全量索引等长任务。
- `background.submit(name, payload)` 启动的任务使用独立会话，不受常驻脚本的 30 秒上限限制；任务自身的进度写入 `BackgroundJob`，并同步推送给当前用户页面。任务进程重启后不恢复，需要恢复的长任务由应用在 `init` 中重新提交。
- `timers` 在应用启用后按六段 cron 触发，单次执行超时 60 秒；同一任务不会并发重入。
- `file_hooks` 在绑定目录出现文件变化后触发，单次执行超时 60 秒；多个事件会合并为一次 `changes` 调用。
- 后台或定时脚本异常写入 `app_logs`，来源分别为 `background` / `timer`；文件钩子异常来源为 `file_hook`。

## 内存状态与常驻后台

运行时没有独立的 `memory` / 缓存 API。应用要把数据只放在内存、不落盘，应使用 `app.json.background` 声明的常驻脚本：把状态保存在该脚本模块级的变量或闭包里。

```json
{
  "background": { "script": "scripts/background.js", "module": "init" }
}
```

`module` 是常驻脚本启动后调用的初始化函数名，默认 `init`；它不是脚本路径，`script` 才是脚本文件。`init` 在每次常驻脚本启动时调用一次。

```js
// scripts/background.js
let state = new Map();

export function init() {
  state = new Map();
}

export function put({ key, value }) {
  state.set(key, value);
  return { ok: true };
}

export function get({ key }) {
  return state.get(key) ?? null;
}
```

```js
// scripts/main.js（entry.script）
import { background } from 'bf';

export function remember({ key, value }) {
  return background.call('put', { key, value });
}

export function recall({ key }) {
  return background.call('get', { key });
}
```

入口函数、定时器和文件钩子每次执行都会新建 QuickJS 会话，模块级变量不会保留；页面或 Agent 必须通过入口函数里的 `background.call` 读写常驻脚本的状态。这也是为什么必须用 `background` 常驻脚本：只有它在应用启用期间保持同一个 JS 上下文，`entry.script` 和页面都无法跨请求保留状态。Agent 通过 CLI 调用这些入口函数时，还需在 `app.json.cli` 中声明 `remember` / `recall`。`background.call` 的 `payload` 作为单个参数传给常驻脚本的导出函数。常驻脚本不能通过 `background.call` 调用自身，直接调用本文件的函数即可。

| 执行位置 | 会话 | 能否保留内存状态 |
| --- | --- | --- |
| 入口函数（HTTP / CLI / 开放接口） | 每次调用新建 | 否 |
| `background` 常驻脚本 | 每个应用 + 用户一份，启用期间常驻 | 是 |
| `background.submit` 任务 | 每个任务新建 | 仅任务执行期间；不能读写常驻脚本的内存状态 |
| `timers` / `file_hooks` / `lifecycle` | 每次触发新建 | 否 |
| 页面 iframe | 页面打开期间 | 仅浏览器端，后端脚本不可见 |

要点：

- 同一应用、同一用户共享一份常驻脚本；不同用户、dev 会话与正式应用相互隔离。
- 常驻状态只在后端进程内存中。服务重启、应用停用/下架/删除、接受新版本、后台脚本异常退出后都会丢失；需要跨重启的数据必须用 `fs` / `sqlite` 落盘。
- 每个 QuickJS 会话的堆上限为 64 MB。`background.call` 单次上限 30 秒，但入口函数本身还有 15 秒、定时器和文件钩子还有 60 秒的外层上限；耗时任务使用 `background.submit`。
- 页面自己打开的 iframe 里的变量只存在于浏览器页面生命周期内，刷新或关闭即丢失，后端无法读取。

## CLI 隧道协议

`GET /api/skill/tunnel`（WebSocket）使用 Bearer 认证。首帧：

```json
{ "t": "hello", "app_id": "my-app", "name": "web" }
```

服务端回 `{ "t":"ready", "app_id", "name", "stream_http":true }`。之后：

- `{ "t":"data", "conn":"...", "b":"base64", "x":"text|binary" }`：浏览器/HTTP 侧数据，`b` 为 base64 字节；`x` 标识原始帧是文本还是二进制。文本帧也可用 `s` 直接传递字符串。
- `{ "t":"close", "conn":"..." }`：连接关闭。
- HTTP 隧道采用分片流式传输：
  - 服务端发 `{ "t":"req", "conn":"...", "method":"POST", "path":"/upload", "headers":{}, "body":true, "stream":true }`，随后按顺序发送若干 `{ "t":"req_body", "conn":"...", "b":"base64" }`（每片不超过 64 KiB 原始字节），最后以 `{ "t":"req_end", "conn":"..." }` 结束请求体；异常中止时发 `{ "t":"cancel", "conn":"..." }`。`body` 为 `false` 时请求体为空。
  - CLI 回 `{ "t":"res", "conn":"...", "status":200, "headers":{}, "stream":true }` 作为响应头，然后发送若干 `{ "t":"res_body", "conn":"...", "b":"base64" }`，最后以 `{ "t":"res_end", "conn":"..." }` 结束；响应过程中出错则发送 `{ "t":"res_end", "conn":"...", "e":"错误信息" }`。
  - 兼容旧版：不带 `stream:true` 的 `{ "t":"res", ..., "b":"base64" }` 仍按单帧完整响应处理；服务端通过 `ready.stream_http` 告知 CLI 是否支持流式协议，旧版 CLI 可按原单帧方式响应。

隧道只对管理员连接开放（CLI 隧道接口会校验用户管理员身份）；应用必须已上架且声明了同名隧道。未连接返回 `503`。
