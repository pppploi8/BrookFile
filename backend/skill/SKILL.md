# 网盘 Skill

把用户的网盘接到 AI 客户端：在用户授权的目录内读写文件、管理记忆、发送消息、提交与更新应用、建立内网穿透通道。

## 开源仓库

项目已开源：https://github.com/pppploi8/BrookFile

内置小程序（离线下载、日程、云笔记、密码库、电子书、视频）的源码可以直接参考：前端页面与 `app.json` 位于仓库 `frontend/apps/<app_id>/`，后端脚本、小部件与静态资源位于 `backend/builtin-apps/<app_id>/`。开发新应用、适配皮肤或排查内置应用行为时，直接查看对应源码的实现、组件用法和样式变量，不要只凭文档猜测。

## 依赖

- Python 3.8+
- `websockets`（`tunnel` 子命令）

## 入口

所有能力都通过同一个脚本调用：

```
python3 cli.py <命令> [参数]
```

如果命令输出提示 `CLI 脚本有更新`，请从网盘地址重新下载 `/ai/skill/cli.py` 覆盖当前脚本后再继续；该提示只在 CLI 脚本功能变化后出现。

## 首次授权

```
python3 cli.py auth --server <网盘地址> --client-name <客户端名称>
```

脚本会输出一个授权地址，把它交给用户。用户在浏览器里填写客户端名称、逐目录勾选权限后点「同意授权」。
之后 `python3 cli.py status` 可以确认连接状态；`python3 cli.py revoke` 撤销授权。

## 本地配置

凭证保存在**当前工作目录**下的 `./.brookfile/skill.json`，授权成功后自动创建；不是 `~/.brookfile/credential.json`。后续命令必须在同一工作目录执行，换目录会读不到凭证。

权限以用户在网盘页面上设置的「AI 目录权限」为准，客户端不能自行扩大权限。

## 目录约定

- 所有路径都是相对用户网盘根目录的路径，例如 `/笔记/a.md`。
- 只能用 `fs/roots` 返回的授权目录内的路径；越界或权限不足会返回 `NOT_AUTHORIZED` / `INSUFFICIENT_PERMISSION`。
- 权限等级：`readonly`（查看）、`readwrite`（查看和编辑）、`all`（含删除）。

## 文件

```
python3 cli.py roots
python3 cli.py list /笔记
python3 cli.py read /笔记/a.md --output a.md
python3 cli.py write /笔记/a.md --file a.md
python3 cli.py mkdir /笔记/新目录
python3 cli.py rename /笔记/a.md b.md
python3 cli.py move /笔记/a.md /归档
python3 cli.py delete /笔记/a.md
python3 cli.py search 关键词 --path /笔记
```

## 记忆

记忆是按标题定位的一组 JSON 文件，主索引只存标题，最多 50 条，单条正文最多 10000 字符。

写记忆时，先把正文写入本地 UTF-8 文件，再用 `--file` 上传；不要直接在命令行里拼接、转义或传递长正文。CLI 会读取文件内容并上传，超过上限会直接报错且不写入。

```
python3 cli.py memory list
python3 cli.py memory read --title 写作偏好
python3 cli.py memory write --title 写作偏好 --tags 写作,偏好 --file memory-content.txt
python3 cli.py memory edit --title 写作偏好 --file memory-content.txt
python3 cli.py memory search --keyword 写作
python3 cli.py memory delete --title 写作偏好
```

`--content` 已停用；旧命令会明确报错并提示改用 `--file`。写入成功后输出实际字符数，可用 `memory read` 核对完整内容。超过 10000 字符会返回 `MEMORY_CONTENT_TOO_LARGE`，请精简或拆分为多条记忆。

## 消息

```
python3 cli.py notify --title 任务完成 --body 结果已写入 /笔记 --level info
```

消息进入网盘「通知中心」，同时按用户的推送设置补发邮件。

## 应用

应用在 `app.json.dirs` 中声明的数据目录是**应用私有数据**，不属于普通网盘文件目录。即使用户的 AI 目录权限覆盖了该路径，也不能用 `fs/list`、`fs/read`、`fs/write` 等文件接口读取或修改应用数据；`app source` 只下载代码，不包含线上数据。应用上线后的数据由应用自己管理，Agent 只能先运行 `app status <app_id>` 查看 `cli` 函数，再通过 `app call <app_id> <函数名> --body '<json>'` 查询或写入。没有声明 `cli` 的应用没有 Agent 数据接口，只能请用户在页面操作，不要尝试用文件接口猜测或访问其 `data` 目录。

当前内置应用中，日程声明了 CLI（见下文「日程」）；云笔记、密码库、电子书没有 CLI 数据接口，只能由用户在页面操作。

```
python3 cli.py app list
python3 cli.py app list --json
python3 cli.py app submit ./我的应用
python3 cli.py app status <app_id>
python3 cli.py app update <app_id> ./我的应用
python3 cli.py app call <app_id> <函数名> --body '{"...": "..."}'
python3 cli.py app source <app_id> --output ./源码目录
python3 cli.py app logs <app_id>
python3 cli.py app logs <app_id> --level error --source timer
python3 cli.py app logs <app_id> --user <用户ID>   # 管理员
```

`app status` 里的 `cli[].input` 是参数示例；`cli[].description` 写明字段、模式和返回结构；两者一起读。调用时只传实际字段，不要照抄示例中的占位值或 `?` 标记。无参数函数传 `{}`。字段名大小写敏感，`--body` 必须是 JSON 对象。

开发界面前先确定 `render`：默认使用 `embedded`（局部页面）；只有用户明确要求全屏时才使用 `full`（全屏），不得自行把常规应用做成全屏。`render` 省略时按 `embedded` 处理。

`app.json.icon` 必填：必须是包内相对路径且图标文件真实存在，支持单色线性 SVG（≤64 KB）或 PNG/JPEG/WebP/GIF 图片（≤512 KB）；提交和更新前 CLI 会先校验，缺失或格式不符会直接拒绝上传。

调试应用时提交后不会自动启动，但不需要设置目录：后端在全局 `dev-apps/<app_id>/<dir_key>` 下按 `app.json.dirs` 自动创建空调试目录，不依赖 AI 授权目录。Agent 和用户都可以随时启动或关闭调试。

```text
python3 cli.py app dev start --app-id <app_id>
python3 cli.py app dev status --app-id <app_id>
python3 cli.py app dev close --app-id <app_id>
python3 cli.py app dev clean --app-id <app_id>
python3 cli.py app dev destroy --app-id <app_id>
```

调试目录与 AI 授权目录无关，dev 运行时对声明的目录有完整读写删除权限。调试数据保留 30 天，转正不清理；可用 `app dev clean` 主动清理调试数据，30 天未启用调试会自动强制清理，`app dev destroy` 会同时删除调试包、会话和调试数据。

如果应用只需要内存状态、不写硬盘，用 `app.json.background` 声明的常驻脚本保存模块级变量。入口函数、定时器和文件钩子每次执行都是新会话，页面或 Agent 需在入口函数里通过 `background.call` 读写常驻脚本；没有独立的 `memory` API。完整字段和示例见 `python3 cli.py docs app` 的「内存状态与常驻后台」。

`app list` 返回当前已上架的应用，包含 `app_id`、名称、版本、启用状态、目录需求与已绑定目录；看不到待上架或已下架的应用。`app call` 用当前连接的用户身份调用已启用应用的导出函数；应用在 `app.json.cli` 声明函数后，只允许调用声明中的函数，未声明的导出函数返回 `APP_METHOD_INVALID`。函数参数通过 `--body` 传 JSON，结果直接以 JSON 输出。需要把本地文件交给应用时，用 `--file 字段=路径`（可重复，单文件上限 32 MB），CLI 会读取文件并 base64 编码后放入对应字段，不要手工拼接 base64。它适合饮食、消费等由 Agent 写入、页面只读的场景；调用前先用 `app status <app_id>` 查看 `cli` 函数列表与 `bound_dirs`。
应用目录至少包含 `app.json`；提交、更新、源码下载与隧道接入只对管理员连接开放，普通连接会得到 `APP_FORBIDDEN`。提交后等待管理员在网盘「应用管理」确认上架，并为用户设置数据目录。
同一 `app_id` 已上架时再次提交会形成「更新待确认」，管理员确认后才替换正在服务的版本。

## 自定义皮肤

皮肤是全局 UI 外观包，用于覆盖主框架和 PC/移动端首页。先读完整规范：`python3 cli.py docs skin`。皮肤包至少包含 `skin.json` 和样式文件（默认 `style.css`），可附带图片、字体和脚本（`scripts`）。

```text
python3 cli.py skin submit ./我的皮肤
python3 cli.py skin list
python3 cli.py skin status --skin-id <skin_id>
python3 cli.py docs skin
```

`skin submit` 上传后进入待确认状态，不会立即影响线上界面；按输出里的 `preview_url`（格式 `/skins/preview/<skin_id>?target=pending`）让用户在浏览器打开预览页查看效果并确认。预览页桌面端固定提供“系统组件”和“系统设置”两个静态标签页（支持切换、不支持关闭），用于检查打开的标签栏、Element Plus 标准组件和设置页样式；PC 预览工具栏还支持切换 Windows / Mac Dock 模式，用于分别检查两种任务栏/Dock 样式；Element Plus 变量必须按 `python3 cli.py docs skin` 中的变量定制规范成组覆盖。宿主会把皮肤样式和脚本注入到内置/外置应用、应用开发预览、首页小部件与设置页的同源 iframe 中，脚本需兼容 `ctx.surface === 'frame'` 的 iframe 上下文，仅用于宿主页面的装饰层应在该上下文跳过。不要自己启动本地 HTTP 服务，也不要用文件接口或数据库直接写 `skins/` 目录。用户确认前可反复修改版本号后重新 `skin submit` 覆盖待确认包；用户确认后旧版本自动备份并生效，管理员可在网盘「皮肤管理」中统一导入、导出、备份和恢复全部皮肤（覆盖恢复前也会自动备份当前线上版本）。皮肤提交只对管理员连接开放，普通连接会得到 `SKIN_FORBIDDEN`。

## 日程

日程应用已声明 CLI 管理函数，先确认状态和目录绑定，再进行对话式管理：

```text
python3 cli.py app status schedule
python3 cli.py app call schedule eventList --body '{"start":"2026-12-07","end":"2026-12-13"}'
python3 cli.py app call schedule eventGet --body '{"id":"evt_xxx"}'
python3 cli.py app call schedule eventSave --body '{"title":"产品评审","start":"2026-12-08 14:00","duration":60,"all_day":false,"repeat":"none","reminder":15,"location":"会议室","description":"带上原型"}'
python3 cli.py app call schedule eventSave --body '{"title":"全天提醒","start":"2026-12-08","all_day":true,"duration":1440,"repeat":"none","reminder":0,"reminder_day":-1,"reminder_time":"09:00"}'
python3 cli.py app call schedule eventSave --body '{"id":"evt_xxx","title":"产品评审（改期）"}'
python3 cli.py app call schedule eventDelete --body '{"id":"evt_xxx"}'
python3 cli.py app call schedule eventSetCompleted --body '{"id":"evt_xxx","occurrence_id":"2026-12-08|14:00","completed":true}'
```

`eventSave` 的入参规则：

- 新建：**不要传 `id`**（也不要传 `"可选"` 之类的占位值），`title` 和 `start` 必填。
- 修改：必须传已有 `id`，可以只传要改的字段，未传字段保持原值；`id` 不存在返回 `NOT_FOUND`。
- `title`：主题，最长 200 字。
- `start`：必填。支持 `YYYY-MM-DD`、`YYYY-MM-DD HH:mm`、`YYYY-MM-DDTHH:mm`，也接受带秒的 ISO 8601（如 `2026-12-08T14:00:00+08:00`）。推荐 `YYYY-MM-DD HH:mm`，按网盘所在时区解释。
- `duration`：时长分钟，默认 60，范围 1–1440；`all_day: true` 时固定按 1440 处理。
- `all_day`：是否全天，默认 `false`；全天日程的 `start` 用 `YYYY-MM-DD`。
- `repeat`：`none` / `daily` / `weekly` / `monthly` / `yearly`，默认 `none`。
- `reminder`：普通日程为提前分钟数，支持 `-1`（关闭）、`0`、`5`、`10`、`15`、`30`、`60`、`120`、`1440`，默认 15。
- 全天日程：`reminder < 0` 关闭提醒（也是新建全天日程不传 `reminder` 时的默认值）；`reminder >= 0` 开启提醒，此时用 `reminder_day` 指定 `0`（当天）或 `-1`（前一天），用 `reminder_time` 指定 `HH:mm`（默认 `09:00`）。
- `reminder_day`、`reminder_time` 只对全天日程生效；普通定时日程会忽略它们，但 `eventGet` 仍会返回默认值。
- `location`、`description`：可选，分别最长 200 / 1000 字。
- 返回：只返回 `id`；需要完整字段时再调用 `eventGet`。

`eventList`：`start` / `end` 为 `YYYY-MM-DD`；`end` 省略时等于 `start`，两者都省略查今天。返回 `items[]`，重复日程会展开成多个实例，每项含 `id`、`occurrence_id`、`title`、`start`、`end`、`date`、`time`、`all_day`、`duration`、`repeat`、`reminder`、`location`、`description`、`completed`。其中 `id` 是基础日程 id，可直接用于 `eventGet` / `eventDelete`；`occurrence_id` 只用于标识某一次实例；`completed` 表示该次实例是否已完成。
`eventSetCompleted`：必须传基础日程 `id`、`eventList` 返回的同一实例的 `occurrence_id`，以及布尔值 `completed`（`true` 标记完成，`false` 取消完成）；完成状态按实例保存，修改日程时间或删除日程时会清理对应完成记录。

`eventGet`：必须传真实 `id`（基础日程 id，不是 `occurrence_id`），返回 `event`，含 `id`、`title`、`start`、`duration`、`all_day`、`repeat`、`reminder`、`reminder_day`、`reminder_time`、`location`、`description`。`eventList` 不返回 `reminder_day` / `reminder_time`，需要查看或修改全天提醒配置时用 `eventGet`。

`eventDelete`：必须传真实 `id`（eventList 返回的基础 id，不是 `occurrence_id`），不能传标题或占位值；删除的是整条日程，重复日程会删除整个系列。

## 离线下载

离线下载应用 `downloads` 基于 aria2，CLI 面向 AI 管理下载任务和下载设置（公共 Tracker、全局上传上限、分享率），其余 aria2 自身配置不开放。先确认应用已启用、`data` 和 `download` 两个目录已绑定；程序 `aria2` 未自动找到时，需要用户在应用「设置」里选择 aria2c 的完整路径。

**统一两阶段：先 `taskAdd` 添加，再 `taskStart` 启动。`taskAdd` 永远不启动任何下载，即使只有一个文件。**

```text
python3 cli.py app status downloads
python3 cli.py app call downloads taskList --body '{}'
python3 cli.py app call downloads taskList --body '{"status":"active"}'
python3 cli.py app call downloads taskList --body '{"status":"active","query":"ubuntu","offset":0,"limit":50}'
python3 cli.py app call downloads settingsGet --body '{}'
python3 cli.py app call downloads settingsSet --body '{"trackers":["udp://tracker.opentrackr.org:1337/announce"],"uploadLimitKb":512}'
python3 cli.py app call downloads trackerGet --body '{}'
python3 cli.py app call downloads trackerSet --body '{"trackers":["udp://tracker.opentrackr.org:1337/announce"]}'
python3 cli.py app call downloads taskAdd --body '{"url":"https://example.com/a.zip"}'
python3 cli.py app call downloads taskAddTorrent --file torrent=./example.torrent
python3 cli.py app call downloads taskFiles --body '{"gid":"gid_xxx"}'
python3 cli.py app call downloads taskStart --body '{"gid":"gid_xxx"}'
python3 cli.py app call downloads taskStart --body '{"gid":"gid_xxx","indexes":[1,3]}'
python3 cli.py app call downloads taskPause --body '{"gid":"gid_xxx"}'
python3 cli.py app call downloads taskResume --body '{"gid":"gid_xxx"}'
python3 cli.py app call downloads taskCancel --body '{"gid":"gid_xxx"}'
python3 cli.py app call downloads taskDelete --body '{"gid":"gid_xxx","cleanup":true}'
python3 cli.py app call downloads taskFileDelete --body '{"gid":"gid_xxx"}'
python3 cli.py app call downloads daemonStatus --body '{}'
python3 cli.py app call downloads daemonRestart --body '{}'
```

`taskList`：`status` 可选，值为 `active` / `waiting` / `paused` / `complete` / `error` / `removed` / `unknown`；`removed` 表示已取消，`unknown` 表示下载服务重启后原任务已不存在。`query` 搜索文件名或下载链接；`offset` / `limit` 分页，`limit` 最大 200。任务列表直接读取 aria2 当前任务，不保存历史记录，服务重启后只保留 aria2 会话恢复的任务。返回 `daemon`（`running`、`version`、`downloadSpeed`、`numActive`、`numWaiting`、`numStopped`）、`items[]`、`total` 和 `hasMore`。每项含 `gid`、`status`、`phase`、`filename`、`dir`、`filePath`、`totalLength`、`fileLength`、`completedLength`、`progress`（0–100）、`fileCount`、`selectedCount`、`selectedLength`、`selectionRequired`、`downloadSpeed`、`uploadSpeed`、`uploadLength`、`seeding`、`shareRatio`、`seedRatio`、`connections`、`numSeeders`、`announceCount`、`trackerCount`、`metadata`、`metadataReady`、`warning`、`errorCode`、`errorMessage`、`urls`。`phase=metadata` 表示种子解析中，`phase=selection` 表示多文件任务还没有选择文件。`seeding=true` 表示选中文件已经下载完、正在做种（此时 `status` 仍是 `active`），`shareRatio` 是当前分享率，`seedRatio` 是设置的目标分享率；aria2 只在做种结束后才删除未选中的文件，所以做种期间目录里可能残留只有少量数据的未选中文件。

下载设置统一走 `settingsGet` / `settingsSet`，应用页面的「设置」弹窗也使用这两个接口。`settingsSet` 可同时保存公共 Tracker 和 P2P 全局上传上限：`trackers` 最多 50 个，只接受 `udp://`、`http://`、`https://`，重复项会去重，空数组表示清空；`uploadLimit` 为字节/秒，`uploadLimitKb` 为 KB/秒，二者传一个即可，0 表示不限制，对应 aria2 的 `max-overall-upload-limit`。配置保存后会立即推送到正在运行的 aria2，并在下次启动时作为启动参数生效；只传其中一项时保留另一项。`seedRatio` 为 BT 做种分享率，默认 1，即上传量达到下载量的 1 倍后停止做种；传 0 表示下载完成后不再做种，对应 aria2 的 `seed-ratio`（0 时改用 `seed-time=0` 关闭做种）。`trackerGet` / `trackerSet` 保留兼容，新调用优先用 `settingsGet` / `settingsSet`。

磁力链的 Tracker 由用户或 AI 显式配置，程序不会自动追加。若磁力链既没有 `tr=`、也没有显式 `options['bt-tracker']`、也没有配置公共 Tracker，`taskAdd` 仍会添加任务，但返回 `warning`，此时任务通常会卡在获取种子信息（metadata）阶段。P2P 上传上限只影响 aria2 的上传速度，不改变下载任务的文件选择；分享率只决定下载完成后是否继续做种以及做种到什么时候。

`taskAdd`：只创建任务，不启动。`url` 和 `urls` 二选一，`urls` 最多 32 个镜像；全部下载到应用绑定的下载目录，不支持在任务里指定子目录。可传：

- `filename`：只写文件名，不能含 `/`、`\` 或 `..`。
- `headers`：对象，任意请求头；Cookie、Referer、User-Agent 都放这里。
- `proxy`：HTTP/SOCKS 代理地址。
- `max_download_limit`：单任务限速，如 `5M`。
- `split`：单任务连接数，如 `8`。
- `max_connection_per_server`：单服务器连接数。
- `http_user` / `http_password`：HTTP 认证。
- `ftp_user` / `ftp_password`：FTP 认证。
- `checksum`：校验值，格式 `sha-256=...`、`sha-1=...` 或 `md5=...`。
- `options`：其余 aria2 单任务选项对象，键名用 aria2 选项名（如 `referer`、`user-agent`、`header`、`max-tries`）；不允许 `dir`、`pause`、`pause-metadata`、`select-file`、`bt-remove-unselected-file`，`out` 会被当作文件名校验。

返回 `{ gid, kind, warning?, requiresStart, mayRequireSelection }`。`kind` 为 `magnet` / `torrent` / `direct`；`requiresStart` 永远为 `true`。

`taskAddTorrent`：用本地 `.torrent` 种子文件添加任务，同样只添加、不启动，之后必须 `taskStart`。传 `torrent`（种子内容的 base64，最大 2 MB）和可选的 `name`（仅用于展示）。CLI 可直接用 `--file torrent=./xxx.torrent` 上传本地种子，CLI 会自动读取并编码，不要手工拼 base64。种子内的文件列表立即可读，多文件任务先 `taskFiles` 取 `files`，再把选中的 `indexes` 传给 `taskStart`；决定不下载时用 `taskDelete` 加 `cleanup:true` 清理。返回 `{ gid, kind:"torrent", requiresStart, mayRequireSelection, size }`。

下载地址格式错误时返回 `URL_INVALID`，种子内容无效或损坏返回 `TORRENT_INVALID`，超过 2 MB 返回 `TORRENT_TOO_LARGE`，aria2 拒绝请求时返回 `ARIA2_ERROR` 并带可直接展示的中文说明。AI 应把 `message` 原样告知用户，不要展示错误码。

`taskFiles`：只读查看种子解析状态和文件列表，不启动任务。返回 `ready`、`phase`、`status`、`fileCount`、`selectedCount`、`selectionRequired`、`selectionLocked`、`hasSelection`、`canStart`、`files[]`。`files[]` 每项含 `index`（从 1 开始）、`name`、`path`、`length`、`selected`。`phase=metadata` 时继续轮询；`phase=removed` 表示任务已被取消或删除，应停止轮询；多文件任务在 paused 且没有 `select-file` 时返回 `selectionRequired=true`。`offset` / `limit` 可翻页，`limit` 最大 2000。

`taskStart`：唯一启动入口。多文件任务必须传 `indexes`（文件序号数组，从 1 开始）或 `all:true`；没有选择时返回 `NEED_SELECTION`。单文件任务、普通链接可以不传 `indexes` 直接启动。任务已经开始后不能再改文件选择，会返回 `TASK_ALREADY_STARTED`。选择文件后会设置 `bt-remove-unselected-file=true`，未选中的文件不会保留（piece 边界可能临时写入，完成后由 aria2 清理）。

AI 操作时永远按两阶段执行：`taskAdd` 后先 `taskFiles` 确认。多文件任务不要默认全选，按用户需求选择相关文件；无法判断时询问用户，不要直接传 `all:true`。决定不下载时调用 `taskDelete` 并传 `cleanup:true` 清理临时文件。单文件任务或普通链接是否自动启动由 AI 自己决定，但必须显式调用 `taskStart`。

`taskPause` 暂停 active/waiting 任务；`taskResume` 是 `taskStart` 的兼容别名，新调用统一使用 `taskStart`；`taskCancel` 停止下载并保留已下载的部分文件，任务会以 `removed` 状态留在列表；`taskDelete` 删除任务记录，不删除已下载文件，传 `cleanup:true` 可清理未开始任务残留的 `.torrent`、`.aria2` 临时文件；`taskFileDelete` 删除任务已下载的本地文件（多文件任务只删已选择的文件，未选择的文件从未落盘），任务处于 active/waiting 时需先 `taskCancel`。文件删除走网盘统一文件接口：开启回收站时进回收站，关闭时彻底删除，CLI 不提供永久删除参数。

`daemonStatus` 返回下载服务状态；`daemonRestart` 重启 aria2 并从会话文件恢复已有任务，用于服务异常时恢复。任务列表会自动启动 aria2，不需要用户手动启动；服务启动时会通过应用生命周期自动拉起 aria2，程序更新重启后无需先打开下载页。

需要开发或修改应用时，先运行 `python3 cli.py docs app` 获取当前网盘版本的开发文档；文档由网盘实时提供，不在本文件中内嵌，也不需要随网盘版本更新 CLI。

应用声明 `openapi` 时，开发完成后必须把完整访问地址和「个人中心 → API 管理 → 新建密钥」的授权入口一起告诉用户；具体格式见 `docs app` 的「开放接口」。

## 通道（内网穿透）

```
python3 cli.py tunnel --app <app_id> --name http_node --type http --upstream http://127.0.0.1:9000
python3 cli.py tunnel --app <app_id> --name doc_ws --type ws --upstream ws://127.0.0.1:9100/ws
python3 cli.py tunnel --app <app_id> --name tcp_node --type tcp --upstream 127.0.0.1:9200
```

通道把用户浏览器里打开的应用页面，连到本机上的服务。保持进程运行即可维持通道。

## 错误约定

接口统一返回 `{ "success": true, "data": ... }` 或 `{ "success": false, "fail_code": "..." }`。
常见错误码：`UNAUTHORIZED`、`DEVICE_CODE_EXPIRED`、`PATH_NOT_FOUND`、`NOT_AUTHORIZED`、`INSUFFICIENT_PERMISSION`、`APP_ID_TAKEN`、`APP_JSON_INVALID`。
