# AI模块接口

网盘**不自研模型调用**：AI 能力由宿主机上已安装的 **pi** CLI 提供。后端只做三件事——把业务工具物化到隔离工作目录、启动一次进程、把其输出归一化成统一事件流。模型调用、上下文管理、思维链均由 pi 自己负责。

接入实现在 `backend/src/agent/pi.rs`：安装探测、模型枚举、会话读取与一次调用的启动都收在那里，接口层只依赖归一化后的类型与事件流。

**部署前提**：宿主机需自行安装 pi（可执行文件名 `pi`，在 PATH 中可找到）。网盘不代为分发或安装。

**协议**：除 SSE 与工具桥外统一 `POST`，请求与响应均为 JSON。所有接口仅需登录（`NOT_LOGGED_IN` 判定），与账户角色无关；启用状态为**系统级全局配置**，任意登录用户均可管理。

**隔离边界**：一个「业务空间」（`space_id`）对应一个工作目录，工作目录即 pi 的文件与工具权限边界。目录名带用户 id，不同用户、同一用户的不同业务对象永不共用目录。

**每轮一进程**：一次 `chat/send` 启动一个 pi 进程，本轮结束即退出（用户中断则杀进程树），不常驻、不做跨请求复用。

## 1. 读取状态

**路径**：POST /api/ai/agent/status

**功能**：返回 pi 的安装探测结果、启用状态与模型清单缓存元信息。设置页据此渲染卡片，对话界面据此判断 AI 助手是否可用。

**只读快照，不起任何子进程**：探测结果（装没装、什么版本）持久化在 `ai-agents/detect.json`，本接口只读它。从未探测过时 `detected=false`，由设置页调用接口 3 补齐。

**请求参数**：无

**成功响应**：
```json
{
  "success": true,
  "agent": {
    "name": "Pi Coding Agent",
    "program": "pi",
    "detected": true,
    "installed": true,
    "version": "0.85.1",
    "enabled": true,
    "fixed_thinking_levels": ["off", "minimal", "low", "medium", "high", "xhigh", "max"],
    "models_cached_at": 1757950000000,
    "models_count": 128
  }
}
```

**字段说明**：

| 字段 | 说明 |
|------|------|
| `name` | 展示名（`Pi Coding Agent`），仅用于界面呈现 |
| `program` | 用于在环境变量 PATH 中查找的可执行文件名 |
| `detected` | 是否已经探测过安装状态。为 `false` 时 `installed` 只代表「还不知道」，**不代表没装** |
| `installed` / `version` | 本机探测结果；已探测且找不到可执行文件时 `installed=false`、`version` 缺省 |
| `enabled` | 是否已启用（存于 `system_config` 的 `ai_enabled`，该行存在即启用） |
| `fixed_thinking_levels` | **固定**思考等级词汇表 |
| `models_cached_at` / `models_count` | 模型清单快照的元信息，缺省表示尚无快照（前端展示「尚未获取」） |

探测要起一次子进程（`pi --version`），因此结果**落盘长期有效、不设过期时间**：一旦探测过就一直复用，只有调用接口 3 才重新探测。服务启动时会在后台补齐尚未探测过的状态，已有结果不重探。

**错误编码**：`NOT_LOGGED_IN`

## 2. 启用 / 停用

**路径**：POST /api/ai/agent/enable

**功能**：启用或停用 AI 助手。停用后 `chat/send` 一律拒绝。

**请求参数**：
```json
{ "enabled": true }
```

**备注**：启用前会取一次安装状态（命中缓存则不起进程），**未安装不允许启用**。停用不做任何检查。

**成功响应**：`{ "success": true }`

**错误编码**：`NOT_LOGGED_IN`、`PI_NOT_INSTALLED`

## 3. 重新读取安装状态

**路径**：POST /api/ai/agent/detect

**功能**：**忽略缓存**重新探测 pi 的安装状态并覆盖快照，返回最新状态。用于「先部署网盘、后安装 pi」之后手动刷新，或卸载 pi 后刷新为未安装。

**请求参数**：无

**成功响应**：`{ "success": true, "agent": { … } }`，`agent` 的形状与接口 1 完全一致。

**备注**：本接口起一次子进程（`pi --version`，数十毫秒）。设置页的「重新读取状态」调用它。**本接口只更新安装状态，不动模型清单**——后者由接口 4 负责。

**错误编码**：`NOT_LOGGED_IN`

## 4. 读取模型清单

**路径**：POST /api/ai/agent/models

**功能**：读取 pi 的模型清单。**只读、不落库**：命中缓存即返回，缺失时同步枚举一次并落盘快照。

**请求参数**：无

**成功响应**：
```json
{
  "success": true,
  "models": [
    { "id": "anthropic/claude-sonnet-4", "label": "anthropic/claude-sonnet-4", "group": "anthropic", "images": true },
    { "id": "deepseek/deepseek-v4.1-flash", "label": "deepseek/deepseek-v4.1-flash", "group": "deepseek", "images": false }
  ],
  "cached_at": 1757950000000,
  "agent_version": "0.85.1"
}
```

**字段说明**：

| 字段 | 说明 |
|------|------|
| `models[].id` | 传给 pi 的模型标识，形如 `provider/model`（`pi --list-models` 表格前两列） |
| `models[].label` | 展示名，缺省表示用 `id` 展示 |
| `models[].group` | 该模型所属分组（供应商 / 分区名），缺省表示不分组。界面据此分栏展示 |
| `models[].note` | 补充说明，用于辨认 id 相近的候选；pi 不提供 |
| `models[].thinking_levels` | 该模型的思考等级候选；**缺省**表示用接口 1 的固定词汇表，**空数组**表示该模型无变体（前端隐藏等级选择器） |
| `models[].images` | 该模型能否看图；`false` 表示明确不支持（界面禁用截图入口）。**缺省**表示不提供这项信息 |
| `cached_at` | 快照产出时间（Unix 毫秒） |
| `agent_version` | 产出该快照时的 pi 版本，用于判断快照是否失效 |

**缓存策略**：进程内缓存 → 磁盘快照 `{data_root}/ai-agents/models.cache.json` → 现场枚举。**快照结构版本或 pi 版本变化视为快照失效**，会重新枚举；快照损坏时按「无快照」处理并删除，避免每次读都报错。命中缓存时不起任何进程，重启后端后仍从磁盘快照命中。

**模型清单不进数据库**：候选由 pi 自己的枚举命令产出，网盘只做缓存、不做合法性硬校验；传入的模型 id 若不合法，由 pi 报错后经 `error.detail` 原样透传（见接口 9）。

**错误编码**：`NOT_LOGGED_IN`、`PI_MODEL_LIST_FAILED`（枚举失败）

## 5. 重新枚举模型清单

**路径**：POST /api/ai/agent/models/refresh

**功能**：**忽略缓存**重新枚举并覆写快照，供设置页的「重新更新模型列表」使用。

**请求参数**：无

**成功响应**：同接口 4。

**备注**：枚举失败时**保留旧快照**（只报错、不清空）；落盘失败不算本次失败——清单已拿到，下次再写。

**错误编码**：`NOT_LOGGED_IN`、`PI_NOT_INSTALLED`、`PI_MODEL_LIST_FAILED`

## 6. 会话列表

**路径**：POST /api/ai/session/list

**功能**：列出当前业务空间下的会话。**直读 pi 的本地存储**，不调用任何枚举/导出命令。

**请求参数**：
```json
{ "space_id": "ebook:8f3c…" }
```

**`space_id` 约定**：形如 `{biz_type}:{biz_id}`，首段是业务类型，用于取该业务已注册的工具与工具集模式；**没有对应业务时视为纯对话空间**（无自定义工具），此时 `space_id` 可以是任意字符串。

**成功响应**：
```json
{
  "success": true,
  "sessions": [
    { "id": "3f2a…", "title": "这本书第三章讲了什么", "created_at": 1757949000000, "updated_at": 1757950000000 }
  ]
}
```

按 `updated_at` 倒序返回。`created_at` / `updated_at` 为 Unix 毫秒。

**标题来源**：pi 自己命名的标题**原样使用**（`session_info.name`）。没有 pi 标题时由网盘派生：取首条用户消息里**用户自己写的第一段**，即先剥掉消息开头的引用块（见接口 9「消息组织」的块标记），再折叠换行与连续空白、截断 40 字符；用户只发了引用没写正文时用引用内容兜底，仍无可用文字则回退 `新会话 · MM-DD HH:mm`（取创建时间）。标题只读、不可重命名。

**错误编码**：`NOT_LOGGED_IN`、`PARAM_INVALID`、`INTERNAL_ERROR`（读取存储失败，原文进 `error.log`）

## 7. 会话历史

**路径**：POST /api/ai/session/history

**功能**：读取某个会话的归一化消息，并回带该会话实际使用的模型与思考等级，供界面回填两个选择器。同样直读本地存储。

**请求参数**：
```json
{ "space_id": "ebook:8f3c…", "session_id": "3f2a…" }
```

**成功响应**：
```json
{
  "success": true,
  "messages": [
    { "id": "m1", "role": "user", "content": "第三章讲了什么", "images": ["data:image/png;base64,iVBORw0KGgo…"], "created_at": 1757949000000 },
    { "id": "m2", "role": "assistant", "content": "…", "reasoning": "…", "created_at": 1757949005000 },
    { "id": "m3", "role": "tool", "content": "已渲染第 12 / 240 页截图", "tool_name": "view_pdf_page", "created_at": 1757949003000 }
  ],
  "model": "deepseek/deepseek-v4-flash",
  "thinking_level": "high"
}
```

**字段说明**：角色取值 `user` / `assistant` / `tool`；`reasoning`（思维链）、`tool_name`（本条消息调用的工具名）与 `images`（该条消息里的图片，data URL 数组，例如用户随消息发的截图）缺省表示无。`model` / `thinking_level` 缺省表示该会话未显式指定（即使用 pi 的默认值），前端此时把这两个选择器回填为「默认」。

**错误编码**：`NOT_LOGGED_IN`、`PARAM_INVALID`、`PI_SESSION_NOT_FOUND`、`INTERNAL_ERROR`

**错误码的边界**：面向接口的失败一律落在有限几个错误码上，前端按 `errors.<code>` 取文案。内部原因（SQLite / IO 报错原文）不作为 `fail_code` 外泄，统一记为 `INTERNAL_ERROR` 并写入 `error.log`。

## 8. 删除会话

**路径**：POST /api/ai/session/delete

**功能**：删除一个历史会话。会话在 pi 侧只有转写文件这一种存储形态，因此删除即**彻底移除、不进回收站**。

**请求参数**：
```json
{ "space_id": "ebook:8f3c…", "session_id": "3f2a…" }
```

**成功响应**：
```json
{ "success": true }
```

**备注**：`session_id` 既接受 header 里的会话 id，也接受整段文件名（形如 `<时间戳>_<id>`），两者都定位到同一个会话。会话不存在（包括刚被删掉）时回 `PI_SESSION_NOT_FOUND`，界面据此刷新列表即可。删掉的正是当前打开的会话时，前端回到空对话，避免拿着已不存在的 id 继续续聊。正在生成中的会话不提供删除入口。

**错误编码**：`NOT_LOGGED_IN`、`PARAM_INVALID`、`PI_SESSION_NOT_FOUND`、`INTERNAL_ERROR`（删除失败，原文进 `error.log`）

## 9. 发送消息（SSE 流式）

**路径**：POST /api/ai/chat/send

**功能**：启动一次 pi 调用，以 `text/event-stream` 流式返回归一化事件。用户消息经 **stdin** 传给子进程（正文含换行时不能作为命令行参数传递），进程退出即本轮结束。

**请求参数**：
```json
{
  "space_id": "ebook:8f3c…",
  "content": "第三章讲了什么",
  "images": ["data:image/jpeg;base64,…（可选，用户随消息附带的截图）"],
  "notes": ["人物关系.md（可选，用户本轮引用的阅读笔记）"],
  "session_id": "3f2a…（可选，省略表示新建会话）",
  "model": "deepseek/deepseek-v4-pro（可选，省略表示用 pi 的默认模型）",
  "thinking_level": "high（可选，省略表示不传该参数、交由 pi 决定）"
}
```

**备注**：`content` 不能为空（截图不写进正文，因此截图不能单独发送）。`model` / `thinking_level` 为空串或缺省等价。后端**不校验**模型 id 与等级是否被该模型支持——由 pi 在参数校验阶段报错并原样透传（见下「上游原始报错」）。

**消息组织**：顺序与界面一致——界面上附带的材料在前、用户自己写的话在后；消息原样下发给 pi，后端**不做任何改写**。引用必须靠文本传递，因此只有引用占一个块标记：

```
[已引用笔记: 人物关系.md, 三体-黑暗森林.md]

[引用: <被引用的原文>]

用户的问题
```

`<…>` 是载荷边界，**标题派生据此剥掉引用块**（找结束符 `>]` 而非 `]`，避免被引原文里出现 `]` 时误判）；用户只发了引用时用引用内容兜底。历史消息按同样形式落盘，重新打开时看到的顺序与发送时一致。

**用户引用的阅读笔记**：`notes` 只传文件名，**正文不随消息下发**——后端把它放进本轮 `AiToolContext`，模型用 `list_notes` / `get_note` / `view_note_image` 工具按需读取（截图内容也走工具，以原生图片附件回给模型）。名称会做一次规范化（去重、去掉非法名、最多 20 条），未在引用集合内的名字一律拒绝，且拒绝措辞与「一篇都没引用」相同，不透露该笔记是否存在。

**用户引用的截图**：截图**不进消息正文**——data URL 只走 `images` 字段。后端把它们落盘到业务空间的 `images/`（文件名带会话前缀），再以**原生图片附件**随这条消息交给 pi（以 `@<绝对路径>` 参数引用这些文件），因此模型直接就能看到图，不需要额外工具去取。落不下（不支持的格式、超过 1 MB）的图片直接丢弃，不影响本轮对话。该能力需要模型本身支持图片（见接口 4 的 `models[].images`）。

**业务上下文**：后端**不往消息里注入**任何上下文（否则这段文字会挤占会话标题的取材位置）。模型需要知道「自己在什么场景里」时，由业务注册的**工具在自己的调用结果中告知**——例如电子书的 `get_reading_context` 会返回当前书名、格式与阅读位置。因此业务上下文的唯一来源是工具输出，消息内容与前端输入逐字一致。

**响应**：`Content-Type: text/event-stream`，事件序列：

| 事件 | data | 说明 |
|------|------|------|
| session | `{ "session_id": "…" }` | 本轮会话 id（新建会话时即本次生成的 id），首帧 |
| thinking | `{ "delta": "增量思维链文本" }` | 深度思考增量 |
| text | `{ "delta": "增量文本" }` | 助手回复增量（markdown 片段） |
| tool_start | `{ "call_id": "…", "name": "工具名", "args_digest": "参数摘要（可选）" }` | 自定义工具开始执行 |
| tool_end | `{ "call_id": "…", "name": "工具名", "ok": true }` | 自定义工具执行结束 |
| page_query | `{ "request_id": "uuid", "kind": "查询类型", "params": { … } }` | 工具向页面查询数据，页面按 `kind` 应答后调用接口 10 回传，20s 超时 |
| usage | `{ "input": 0, "output": 0, "total": 0 }` | 本轮 token 统计（pi 未产出时不下发） |
| done | `{ "stop_reason": "…" }` | 本轮结束（`stop_reason` 为 pi 原值，如 `end_turn`；用户中断为 `cancelled`） |
| error | `{ "fail_code": "…", "detail": "pi 原始报错（可选）" }` | 出错终止 |

**事件顺序约定**：`session` 先于一切增量事件；`error` 与 `done` 互斥且至多出现一次，`error` 出现后流立即结束——**不会**在报错后再补一个 `done`。前端在流正常结束但既未收到 `error` 也未收到 `done` 时，应补报失败。

**深度思考**：`thinking` 事件由 pi 逐 token 流式下发。思考内容与正文一样落盘，重开历史会话时仍然存在，界面上折叠显示、默认收起。

**取消**：前端断开连接即视为取消——后端杀掉整个进程树并停止消费，避免留下孤儿进程；本轮已撤销的工具桥 token 一并回收。**不做单轮硬超时**，也没有空闲超时：pi 的冷启动约 3.3 s，耗时差异极大，由用户主动中断。

**不做并发控制**：没有全局信号量、没有排队提示，多个请求各自起进程。

**错误编码**（事件 `error` 或直接 JSON 响应）：`NOT_LOGGED_IN`、`PARAM_INVALID`、`NO_ROOT_PATH`、`PI_NOT_ENABLED`、`PI_NOT_INSTALLED`、`PI_SPAWN_FAILED`、`PI_RUN_FAILED`、`INTERNAL_ERROR`

**上游原始报错**：pi 进程异常结束（模型不存在、认证失效、额度耗尽等）时，`error` 事件在 `fail_code` 之外附带 `detail`，内容为 stderr／退出码摘要（折叠为单行、最长 300 字符），供界面直接展示。`PI_RUN_FAILED` 表示进程退出码非预期，`PI_SPAWN_FAILED` 表示进程未能正常启动。请求内容不会出现在 `detail` 中。

## 10. 回传页面查询应答

**路径**：POST /api/ai/page_query_result

**功能**：页面数据查询的**通用回传接口**。工具执行过程中可主动向页面索取数据（SSE `page_query` 事件，携带 `kind` 与 `params`），页面按 `kind` 自行决定如何应答，并以任意字符串 `data` 回传（格式由各 `kind` 自定义）。仅在流式请求进行中有效，等待方不存在时返回 `PAGE_QUERY_NOT_FOUND`。

**请求参数**：
```json
{ "request_id": "uuid", "data": "应答内容（格式由 kind 定义，空串表示应答失败）" }
```

**成功响应**：`{ "success": true }`

**错误编码**：`NOT_LOGGED_IN`、`PARAM_INVALID`、`PAGE_QUERY_NOT_FOUND`

**已定义 kind**：

| kind | params | data 应答格式 | 业务 |
|------|--------|--------------|------|
| pdf_page | `{ "biz_id": "书籍id", "page": 页码（缺省=当前阅读页） }` | `{"page": 实际渲染页码, "total": 总页数, "image": "data:image/jpeg;base64,…"}` | 电子书 |
| reading_position | `{ "biz_id": "书籍id" }` | `{"label": "界面上显示的位置标签（如 121 / 297、34%、第 3 章）", "progress": 0–1 阅读比例}` | 电子书 |

## 11. 工具列表（工具桥）

**路径**：POST /api/ai/tool/list

**功能**：返回该业务空间可用的自定义工具定义。**仅限 pi 子进程环回调用**，鉴权用一次性 token 而非登录会话。

**请求头**：`X-BF-Agent-Token: {token}`（token 由后端在启动进程时以环境变量注入，随本轮结束撤销）

**成功响应**：
```json
{
  "success": true,
  "tools": [
    { "name": "list_chapters", "description": "列出当前书籍的章节目录（章节序号从 1 开始）", "parameters": { "type": "object", "properties": {}, "required": [] } }
  ]
}
```

**错误编码**：`PARAM_INVALID`（缺 token 或 token 已撤销）

## 12. 调用工具（工具桥）

**路径**：POST /api/ai/tool/call

**功能**：执行一个自定义工具并返回结果。同样仅限 pi 子进程环回调用。

**请求头**：`X-BF-Agent-Token: {token}`

**请求参数**：
```json
{ "name": "get_chapter_content", "arguments": { "chapter_no": 3 } }
```

**成功响应**：
```json
{ "success": true, "result": "章节正文文本…", "images": ["data:image/jpeg;base64,…"] }
```

**字段说明**：`result` 为工具返回的文本（工具侧报错时以 `success=false` + `fail_code` 返回，**不抛 HTTP 错误**）；`images` 为工具产出的图片，以 data URL 形式内联返回，由 pi 自行决定如何注入模型上下文。

**错误编码**：`PARAM_INVALID`、`INTERNAL_ERROR`、`EBOOK_NOT_CONFIGURED`、`BOOK_NOT_FOUND`

---

## 空间与工作目录

```
{data_root}/ai-agents/
├── detect.json                                 # 安装状态探测快照
├── models.cache.json                           # 模型清单快照
└── {safe(用户id:空间id)}/                      # 业务空间工作目录
    ├── shim/index.ts                           # 工具桥扩展
    ├── pi-sessions/                            # 会话（见下）
    └── images/                                 # 工具产出的图片
```

`{data_root}` 指后端进程当前工作目录（与 `database.db` 同级）。目录名由 `用户id:空间id` 清洗而来——仅保留 ASCII 字母数字与 `-_.`，其余替换为 `_`，截断至 60 字符并追加内容哈希前缀防碰撞。

## 会话存储

会话由 pi 自持，网盘**直读其会话目录**，不调用任何枚举 / 导出命令：

| 项目 | 说明 |
|------|------|
| 存储 | `{workdir}/pi-sessions/*.jsonl`（扁平 JSONL，首行 header 的 `id` 即会话 id，并带 cwd）；文件名形如 `<时间戳>_<uuid>` |
| 新会话 | `--session-dir {workdir}/pi-sessions` |
| 续聊 | `--session <id>` |
| 删除 | 直接删除该 jsonl 文件（pi 没有删除命令，转写文件是唯一的存储形态） |

## 配置物化与启动参数

| 项目 | 传参 |
|------|------|
| 配置物化 | `shim/index.ts`（TypeScript 扩展，见下节） |
| 模型 | `--model <id>`；缺省表示不传、沿用会话已有的模型或 pi 默认 |
| 思考等级 | `--thinking <level>`；固定 7 级 `off` / `minimal` / `low` / `medium` / `high` / `xhigh` / `max`，缺省表示不传 |
| 工具白名单 | `--tools <逗号分隔>` |
| 工具扩展 | `-e <绝对路径>` |
| 消息 | stdin（正文含换行时不能作为命令行参数传递） |
| 截图附件 | 每张一个 `@<绝对路径>` 参数 |
| 事件源 | `pi --mode json -p` 的 stdout（JSONL，逐行一个事件） |

## 自定义工具物化

业务工具清单在每次启动进程前物化到该空间的工作目录，运行期只回调工具桥（见接口 12）：

| 物化产物 | 加载方式 |
|---------|---------|
| `shim/index.ts` | 启动参数 `-e <绝对路径>`，工具名并入 `--tools` 白名单 |

该空间没有自定义工具时，物化会删除扩展文件、也不再传 `-e`；`--tools` 此时给一个占位名（pi 忽略未知名字），保证参数形态不变。

## 工具集模式

工具集模式由**业务代码声明**（`AiToolProvider.tool_mode`），不暴露到设置页；切换业务模块即切换模式。

| 模式 | 开放的工具 | 适用 |
|------|-----------|------|
| `ReadOnly` | 仅网盘自定义工具，内置文件 / 检索 / 命令工具全部关闭 | 电子书阅读问答 |
| `FileEdit` | 自定义工具 + 基础文件工具（`read` / `write` / `ls` / `grep`） | 需要读写文件的业务 |

**局部改工具一律不开放**（只给整文件写），命令执行、网络与子代理工具在两种模式下都关闭。

**注意：工具集收窄不是沙箱**——pi 仍以进程权限运行，边界只能靠工具集 + 工作目录 + 不注入敏感环境变量共同约束。

## 电子书业务工具

`space_id` 首段为 `ebook` 时开放以下工具（`ReadOnly` 模式）：

| 工具 | 说明 |
|------|------|
| `list_chapters` | 列出章节目录（序号从 1 开始） |
| `get_chapter_content` | 读取指定序号章节正文（超 8000 字符截断） |
| `search_content` | 全文检索关键词，返回命中章节与上下文片段（最多 20 条） |
| `get_reading_context` | 读取用户当前正在阅读的书籍与阅读位置：`book`（书名、格式）与 `position`（`label` 为界面上显示的位置标签、`progress` 为 0–1 比例，经接口 10 的 `reading_position` 实时取自阅读页；用户不在阅读界面时为 `null`）。阅读进度槽与用户书签都属于界面侧的兜底/标记机制，**不对模型暴露** |
| `view_pdf_page` | 通过接口 10 的 `pdf_page` 查询渲染截图，仅 PDF 可用；`page` 缺省为当前阅读页，结果文案带总页数（`第 N / M 页`） |
| `list_notes` | 列出**用户本轮引用**的阅读笔记（名称 + 修改时间）；一篇都没引用时返回提示语 |
| `get_note` | 读取本轮引用集合内某篇笔记的正文（超 8000 字符截断）。名称不在引用集合内时与「未引用」同一措辞拒绝 |
| `view_note_image` | 查看本轮引用集合内某篇笔记里的截图内容，以原生图片附件回给模型；`index` 按截图在正文中出现的先后顺序编号（从 1 开始，缺省第 1 张）。同受引用集合约束 |

笔记正文不随消息下发（消息里只有一行引用声明），模型必须用 `get_note` 按需读取；引用集合由
`chat/send` 的 `notes` 参数给出，工具**静态存在**、不动态增删。正文里的截图只留短路径引用
（`![截图](assets/{名})`），`get_note` 不做图片剥离，而是在正文末尾附一行截图张数提示；
**图片内容本身要用 `view_note_image` 取**——它把 `assets/` 下的实体文件作为原生图片附件回给模型，
与 `view_pdf_page` 走同一条通道。
