# BrookFile - AI 编码代理指南

## 项目概述

个人云存储与 AI 应用平台，后端 Rust/Actix-web/SQLite/QuickJS，前端 Vue 3/Element Plus/TypeScript，测试 Python。应用是静态站点 + QuickJS 脚本，可由外部 AI 客户端通过 Skill CLI 提交、调试和更新。

## 构建 / 检查 / 测试命令

### 后端（backend/ 目录下）

```bash
cargo check          # 类型检查，不生成产物（推荐用于验证）
cargo build          # 编译（debug）
cargo run            # 编译并运行，监听 0.0.0.0:3000
```

### 前端（frontend/ 目录下）

```bash
npm install          # 安装依赖
npm run check        # vue-tsc 类型检查（必须通过）
npm run build        # 类型检查 + vite 构建
npm run build:apps   # 构建 notes/passwords/ebooks/schedule/downloads 内置应用到 backend/builtin-apps/*/site
npm run dev          # 开发服务器，0.0.0.0:8080，代理 /api → localhost:3000
```

### 发布构建（项目根目录）

```bash
python build.py      # 前端 + 内置应用 + 后端打包，产物在 output/（二进制和 tar.gz/zip 发布包）
```

内置应用构建后必须存在 `backend/builtin-apps/{app_id}/{site/index.html,scripts/main.js}`，否则 `build.py` 会失败。`site/` 是生成物、已被忽略；新克隆的仓库在 `cargo check` 或 `cargo run` 前先执行一次 `npm run build:apps`。发布时每个应用打成未压缩的 `builtin-apps/{app_id}.tar`，`builtin-apps.json` 列出本次发布包含的包；运行时直接按 tar 索引读取，不解压到磁盘。

`CHANGELOG.md` 每个版本必须同时包含 `### 中文` 和 `### English` 两组更新说明；用户确认中文说明后，必须同步编写对应的英文说明，再生成更新清单。

### 调试启动脚本（dev.py）

项目根目录 `dev.py` 用于非阻塞地管理前后端调试进程（后台 `cargo run` + `npm run dev`），跨平台（Windows/Linux），可重复执行：

```bash
python dev.py start     # 后台启动前后端，已在运行的组件自动跳过，命令立即返回
python dev.py status    # 查看运行状态（PID、启动时间、端口监听）
python dev.py restart   # 先停止再启动
python dev.py stop      # 停止所有由脚本启动的进程
```

- 状态与 PID 记录在 `.dev/state.json`，日志在 `.dev/backend.log`、`.dev/frontend.log`（每次 start 覆盖）

- `start` 只负责拉起进程，是否就绪通过 `status` 查看（含端口监听检测），后端首次启动需等待 cargo 编译

- **AI 代理必须遵守**：启动/停止前后端一律通过 `python dev.py ...`，禁止用 shell 后台（`&`、`run_in_background`）启动，禁止用 `kill`/`pkill`/`taskkill` 按进程名或按 PID 盲杀——多项目同机开发时按名字杀进程会误杀其他项目。脚本只操作 `.dev/state.json` 中记录且校验过进程身份（PID 复用防护）的进程

### API 集成测试（tests/ 目录下）

每个测试脚本是独立运行的 Python 文件，会自动编译后端、启动服务器、执行测试、关闭服务器。**不支持并行测试**，必须逐个串行执行，否则会因端口冲突或数据库状态冲突导致测试失败：

```bash
cd tests
pip install -r requirements.txt

# 后端接口测试
python backend/test_auth_api.py           # 认证测试
python backend/test_system_api.py         # 系统初始化测试
python backend/test_file_api.py           # 文件浏览/下载/删除测试
python backend/test_compress_api.py       # 压缩下载测试
python backend/test_backup_api.py         # 备份功能测试
python backend/test_backup_restore_api.py # 备份恢复测试
python backend/test_backup_restore_error.py # 备份恢复错误处理测试
python backend/test_recycle_api.py        # 回收站测试
python backend/test_share_api.py          # 分享测试
python backend/test_user_api.py           # 用户管理测试
python backend/test_webdav_api.py         # WebDAV 测试
python backend/test_webdav_protocol.py    # WebDAV 协议测试
python backend/test_session_api.py        # Session 管理测试
python backend/test_ai_open_api.py        # AI 授权/Skill/应用完整链路
python backend/test_skill_cli.py          # Skill CLI 文件/记忆/应用/隧道
python backend/test_builtin_apps.py       # notes/passwords/ebooks/schedule/downloads 内置应用

# 前端页面测试
python frontend/test_system_init.py       # 系统初始化页面测试
python frontend/test_login.py             # 登录页面测试
python frontend/test_session_persistence.py # Session 持久化测试（重启后端后刷新页面）
python frontend/test_file_manager.py      # 文件管理器页面测试
python frontend/test_recycle_bin.py       # 回收站页面测试
python frontend/test_share_page.py        # 分享页面测试
python frontend/test_webdav.py            # WebDAV 页面测试
python frontend/test_backup_restore.py    # 备份恢复页面测试
python frontend/test_account_management.py # 账号管理页面测试
python frontend/test_profile_center.py    # 个人中心页面测试
python frontend/test_builtin_apps_ui.py   # 内置应用页面与宿主工具栏测试
python frontend/test_i18n.py              # 国际化键值检查
```

运行单个测试：直接执行对应的 `python tests/backend/xxx.py` 或 `python tests/frontend/xxx.py` 即可。批量执行用 `python tests/run_all.py backend|frontend|all`。

测试公共脚本在 `tests/common.py`，提供编译后端、启动后端/前端、初始化系统、登录、错误日志打印等公共函数，被 `tests/backend/test_utils.py` 和 `tests/frontend/test_utils.py` 复用。

## 后端代码规范

### 技术栈

Rust + Actix-web + r2d2 + rusqlite + serde

### 目录结构

```
backend/src/
├── main.rs              # 入口，服务器启动、 AppState 初始化
├── routes.rs            # 所有路由注册
├── app_state.rs         # 共享状态（models + managers）
├── config.rs            # 配置加载（config.json）
├── database.rs          # SQLite 连接池、建表
├── session_manager.rs   # 内存会话管理
├── error_logger.rs      # 错误日志写入 error.log
├── compress_manager.rs  # 压缩任务管理
├── handlers/            # 请求处理器（每个模块一个文件）
├── models/              # 数据模型（每个表一个文件）
├── middleware/           # 中间件（auth、session）
├── ai/                  # AI 授权、连接、记忆、通知、邮件、定时任务
├── apps/                # 应用注册表、清单校验、QuickJS 运行时、推送/隧道
├── backup/              # 备份功能模块
├── restore/             # 恢复功能模块
├── storage/             # 存储功能模块
├── static_files.rs      # 宿主与内置应用静态资源
├── builtin-apps/        # 内置应用构建产物（app.json、scripts、site）；发布时打为 tar
├── assets/appkit/       # /_appkit 共享 UI 脚本与样式
└── skill/               # SKILL.md、INSTALL.md、cli.py
```

### 接口规范

- 除 SSE 外，统一使用 POST，不使用 RESTful 风格

- 错误响应使用 `fail_code` 字符串（全大写 + 下划线），不返回错误文本

- 成功响应：`{ "success": true }`

- 失败响应：`{ "success": false, "fail_code": "ERROR_CODE" }`

- 内部错误统一返回 `fail_code: "INTERNAL_ERROR"`，同时调用 `error_logger::log_error()` 记录

### 分层架构

- **models 层**：纯数据结构，不含 Serialize/Deserialize，命名为 `UserInfo`、`BackupRuleDetail` 等。通过 `impl From<ModelType> for ResponseType` 实现到响应类型的转换

- **handlers 层**：定义请求结构体（`#[derive(Deserialize)]`，命名 `XxxRequest`）和响应结构体（`#[derive(Serialize)]`，命名 `XxxResponse`）

- 通用工具函数在 `handlers/response.rs`：`get_current_user_id()`、`get_user_root_path()`、`check_admin()`、`internal_error_response()`

- 安全检查函数在 `handlers/security.rs`：`is_path_under_root()`、`is_safe_path()`、`is_safe_name()`

### 模块组织

- `mod.rs` 中声明子模块并使用 `pub use xxx::*` 重新导出

- 路由全部集中在 `routes.rs` 中注册

### 应用与 AI 开放

- 应用是「静态站点 + 可选 QuickJS 脚本」，清单规范见 `api/apps.md`，提交/上架/权限见 `api/ai_open.md`，Skill CLI 见 `api/skill.md`

- Skill CLI 的 `CLI_VERSION` 与服务端 `handlers/skill.rs` 的 `SKILL_CLI_VERSION` 独立于服务端版本维护，遵循通用版本号规则：已提交后 `backend/skill/cli.py` 功能有变化时在下次提交同步递增一次，未提交的开发阶段不反复升级版本，CLI 本身无变化不修改；CLI 请求带 `X-BF-CLI-Version`，版本不一致或未携带版本时服务端在 JSON 响应顶层追加 `tips` 字段并附带 `X-BF-CLI-Update` / `X-BF-CLI-Notice` 响应头，CLI 将 `tips` 输出到 stdout 提示重新下载 `/ai/skill/cli.py`

- 调试数据保存在工作目录全局 `dev-apps/<app_id>/<dir_key>`，保留 30 天；转正不清理，AI 可用 `app dev clean` 主动清理，30 天未启用调试由维护任务强制清理，`app dev destroy` 或管理员删除应用时立即清理

- `app.json` 的 `icon` 必填，支持包内单色线性 SVG（≤64 KB）或 PNG/JPEG/WebP/GIF 图片（≤512 KB）；`render` 默认 `embedded`，仅用户明确要求全屏才用 `full`；首页小部件不单独声明图标，统一复用应用图标，AI 不需要为小部件上传图标

- 更新包先进入 `pending/`，必须由管理员在应用管理中确认；不要在代码里自动接受更新

- 内置应用源码在 `frontend/apps/{app_id}`，构建产物写入 `backend/builtin-apps/{app_id}/site`；发布时由 `build.py` / `release_package.py` 打成二进制同级的 `builtin-apps/{app_id}.tar`，启动时由 `apps::registry::init_builtins()` 建立索引并直接读取 tar

- 页面统一引用 `/_appkit/{version}/` 的 `bf.js`、`ui.js`、`ui.css`、`tokens.css`，不要各自打包 Element Plus；`backend/assets/appkit/v1` 是随仓库提交的运行时资产，不要忽略

- 应用脚本通过 `import { fs, sqlite, text, http, notify, push, log, channel, background, config, ws, fileRef, uploadRef } from 'bf'` 访问能力；文件上传/下载走 `fileRef`/`uploadRef`，文件字节不进入 QuickJS

- 成功操作不写日志；`log.debug` 只在 dev 会话或 dev 预览落库，正式运行忽略，测试断言日志请用 `log.warn/error`

### 数据库

- SQLite，连接池 r2d2，SQL 使用 `params![]` 宏

- 表结构定义在 `database.rs` 的 `init_tables()` 中

- 数据库 schema 版本号遵循通用规则：未提交的开发阶段可反复调整表结构，不得反复升级版本号；代码已提交（已有用户数据）后再修改表结构才升级版本并处理旧库兼容迁移

- 修改表结构时必须同步更新 `database/{模块}.md` 文档

### 错误处理

- models 层返回 `Result<T, String>`，使用 `.map_err(|e| e.to_string())` 转换

- handlers 层返回 `HttpResponse::Ok().json(ApiResponse { ... })`，始终 HTTP 200

## 前端代码规范

### 技术栈

Vue 3 + Element Plus + Tailwind CSS 4 + Pinia + Vue Router + Vue I18n + Axios + TypeScript

### 目录结构

```
frontend/src/
├── main.ts              # 入口，注册插件
├── App.vue              # 根组件
├── style.css            # 全局样式
├── api/system.ts        # 文件/系统 API 调用及类型定义
├── api/ai.ts            # AI 授权、连接、通知等接口
├── api/apps.ts          # 应用运行时与管理接口
├── views/               # 页面视图
├── views/ai/            # 应用列表、管理、运行器、调试预览、授权页
├── components/          # 可复用组件
├── stores/              # Pinia 状态管理
├── router/              # 路由配置
├── i18n/locales/        # 中英文翻译文件
└── apps/                # 内置应用 SPA 源码（notes/passwords/ebooks/schedule/downloads）
```

### TypeScript

- 严格模式：`strict: true`、`noUnusedLocals`、`noUnusedParameters`

- 路径别名：`@/` → `src/`

- API 类型定义统一在 `api/system.ts` 中

### 样式规范

- 所有页面 `<style>` 必须加 `scoped`

- 禁止使用 `:deep` 覆盖子组件样式，样式只允许全局统一调整

- 连续使用 `el-button`/`el-link` 时，全局样式已有间距，不额外添加

- 充满高度时使用 flex 布局，禁止用绝对尺寸计算

- 应用默认使用局部页面（`render: embedded`），只有用户明确要求全屏时才使用 `full`，不得自行开发全屏应用

- 应用 `app.json` 必须声明 `icon`，支持包内单色线性 SVG（与“文件”“应用”导航图标保持一致，不新增彩色底、渐变底 SVG）或图片图标（PNG/JPEG/WebP/GIF，直接 100% 填充并圆角裁切，不额外加背景）

### 组件规范

- 操作列统一使用 `el-link`

- 除非用户明确要求，界面实现时禁止主动添加功能说明或备注文案（如开关/设置项旁的解释、form-tip、帮助提示等），只实现功能本身

- 国际化：所有 UI 文本必须同时提供中文和英文翻译（`i18n/locales/` 下）

### API 调用

- 通过 `request()` 和 `requestWithSuccess()` 封装，自动处理 `fail_code` 和错误提示

- `NOT_LOGGED_IN` 自动跳转登录页

## 测试规范

- 每个测试脚本独立完整：编译 → 创建临时 workdir → 启动后端（workdir 作为工作目录）→ 执行测试 → 关闭后端

- 每个脚本会创建全新的数据库，不依赖外部状态

- 使用 `requests.Session()` 保持会话

- 公共函数在 `tests/common.py`：`build_backend`、`start_backend`、`start_frontend`、`init_system`、`login`、`print_error_log`、`stop_backend`

- 后端测试通过 `tests/backend/test_utils.py` 的 `run_tests()` 运行，前端测试通过 `tests/frontend/test_utils.py` 的 `run_frontend_test()` 运行

## 编码行为准则

### 先思考再编码

- 不要假设，不要隐藏困惑，主动呈现权衡

- 实现前明确陈述假设，不确定就问

- 存在多种理解时，列出选项而非静默选择

- 存在更简单的方案时主动说明，必要时提出异议

- 遇到不明确的地方先停下来，指出困惑点再提问

### 简洁优先

- 只实现被要求的功能，不添加额外特性

- 单次使用的代码不做抽象

- 不主动添加未被要求的"灵活性"或"可配置性"

- 不为不可能发生的场景编写错误处理

- 如果 50 行能解决，不要写 200 行

### 精准改动

- 只修改必须改的部分，不顺手"改进"相邻代码、注释或格式

- 不重构正常工作的代码

- 匹配现有风格，即使自己会写得更不一样

- 发现无关的废弃代码时提到即可，不主动删除

- 自己的改动导致的废弃导入/变量/函数必须清理

- 每一行改动都应能追溯到用户的需求

### 目标驱动

- 将任务转化为可验证的目标：先写失败测试，再让测试通过

- 多步骤任务先简述计划，每步说明验证方式

- 强目标定义允许独立循环推进，弱目标需要反复确认

## 通用规则

- 除非用户明确要求，禁止自动执行 `git commit`（以及 `git push`）：修改完成后只汇报改动内容，是否提交由用户决定

- 所有版本号（数据库 schema 版本、CLI_VERSION / SKILL_CLI_VERSION 等）只在代码提交时递增：未提交说明仍在开发阶段，可以反复修改功能，不得反复更新版本号；已提交说明已有用户使用，之后修改对应功能或数据结构才需要升级版本并处理升级兼容

- 计划修改后端/前端原有功能（非新增功能）之前，必须先向用户说明改动内容和影响，经用户确认后再执行

- 不要提前实现未来可能用到的方法

- 修改接口时同步更新 `api/{模块}.md` 文档

- 修改数据库表时同步更新 `database/{模块}.md` 文档

- 不写注释（除非明确要求）

