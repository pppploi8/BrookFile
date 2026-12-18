# 自定义皮肤开发规范

皮肤是全局的 UI 外观包，用于覆盖 BrookFile 主框架和首页（PC 与移动端），并可对 Element Plus 等基于 CSS 变量的标准组件做统一调整。皮肤不放在用户网盘目录里，而是和其他全局资源一样存放在服务端 `skins/` 目录；AI 通过 Skill CLI 上传，用户预览后确认才会生效。

## 目录与包结构

一个皮肤是一个 zip 包，解压后根目录（或唯一一级子目录）必须包含 `skin.json`：

```
my-skin/
├── skin.json
├── style.css
├── skin.js              # 可选
└── assets/
    ├── background.webp
    ├── logo.png
    └── vendor.min.js    # 可选，第三方 JS 库可随包上传
```

- 整个包解压后上限 64 MB，不要放视频等大文件。
- 所有文件都允许上传（图片、字体、CSS、JS、JSON 等）；CSS 中可以直接使用相对路径引用素材，例如 `background-image: url("./assets/background.webp");`。
- 皮肤的线上目录是全局的 `skins/<skin_id>/`：已确认版本在 `skins/<skin_id>/skin.json` 及同级素材中，待确认更新在 `skins/<skin_id>/pending/`，旧版本备份在 `skins/<skin_id>/backup/`。不要尝试用普通文件接口写入这些目录。
- 只有管理员连接可以提交皮肤；提交后进入待确认状态，用户确认前不会影响线上界面。

## skin.json

```json
{
  "id": "aurora-dream",
  "name": "极光梦境",
  "version": "1.0.0",
  "description": "深色玻璃拟态 + 极光渐变首页",
  "author": "AI",
  "style": "style.css",
  "scripts": ["skin.js"]
}
```

字段说明：

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `id` | 是 | 皮肤唯一标识，1–64 位小写字母、数字或连字符，不能以连字符开头或结尾；重复提交相同 `id` 会形成更新 |
| `name` | 是 | 展示名称，≤ 64 字符 |
| `version` | 是 | 版本号，≤ 32 字符；建议每次修改递增，方便用户区分待确认版本 |
| `description` | 否 | 说明，≤ 500 字符 |
| `author` | 否 | 作者，≤ 64 字符 |
| `style` | 否 | 主样式文件，默认 `style.css`，必须是包内真实存在的相对路径；兼容别名 `css` |
| `scripts` | 否 | 脚本文件数组，最多 16 个，按顺序在样式后加载；每项必须是包内真实存在的相对路径 |

## 开发与提交流程

不需要在本地启动 HTTP 服务，也不需要配置跨域。标准流程：

1. 在本地目录准备皮肤文件和 `skin.json`，先用 `cli.py docs skin` 阅读本规范。
2. 运行 `cli.py skin submit <皮肤目录>` 上传（或更新）皮肤。
3. CLI 返回 `skin_id` 和预览地址，例如：
   `/skins/preview/aurora-dream?target=pending`
4. 让用户在浏览器打开该地址（或从网盘「皮肤管理」进入）预览。预览页直接加载宿主真实的 PC/移动端首页（同一套组件、DOM 结构、CSS 和运行数据，仅按当前浏览器视口等比缩放），可切换 PC 或移动端、深色/浅色/墨水屏主题；不需要你自己部署预览服务。
5. 用户在预览页确认更新或应用到首页。确认前，待确认包只存在于 `pending/`，不影响线上首页；用户也可以放弃更新或直接反馈问题，让你修改后再次提交。
6. 每次重新提交都会覆盖 `pending/`，`version` 递增便于用户分辨；确认更新时旧版本自动备份到 `skins/<skin_id>/backup/`，然后切换为线上版本。
7. 管理员可以在网盘「皮肤管理」对全部皮肤进行导入、导出、备份和恢复：导出会打包全部线上皮肤为 `skins.zip`；导入会从上传的 zip 中恢复一个或多个皮肤（已存在的皮肤会返回 `SKIN_ID_TAKEN`，覆盖已有皮肤请使用备份恢复）。

### 备份与恢复

- 备份与恢复针对全部皮肤的当前线上版本，不针对单个皮肤；待确认的 `pending/`、历史更新备份 `backup/` 和皮肤启用状态不进入归档。
- 「备份」把所有线上皮肤打包为 `skins-backup-<时间戳>.zip` 写入用户在备份弹窗中选择的网盘目录；「恢复」从网盘中选择备份 zip，列出其中可恢复的全部皮肤并允许勾选，确认后覆盖恢复；覆盖已有皮肤前会先把当前线上版本自动备份到 `skins/<skin_id>/backup/`，并递增 `revision`。
- 「导入」「导出」与备份使用同一种 zip 结构（每项为 `<skin_id>/skin.json` 及同级素材）；导入的皮肤必须先通过包校验，且整个压缩包内所有皮肤 ID 都不能与现有皮肤重复。
- 备份目录不通过静态文件接口暴露；导入、导出、备份与恢复接口仅管理员可用，AI 仍通过 `skin submit` 提交皮肤。

常用命令：

```text
python3 cli.py skin submit ./my-skin
python3 cli.py skin list
python3 cli.py skin status --skin-id my-skin
python3 cli.py docs skin
```

- `skin submit` 成功输出 `skin_id`、`status`（`pending` 表示首次提交待上架，`update_pending` 表示已有线上版本的更新）和 `preview_url`。
- `skin list` 列出所有皮肤及其线上/待确认版本。
- `skin status --skin-id <id>` 查看某个皮肤当前已确认版本、待确认版本和预览地址。

## 浏览器宿主与调试

- 已启用的皮肤会在登录后加载到宿主页面：`<html data-skin="<skin_id>">`，`<link>` 加载 `style`，`<script>` 按顺序加载 `scripts`。
- 宿主还会把当前皮肤（`data-skin` 属性、样式和脚本）注入到同源 iframe：内置/外置应用页面、应用开发预览、首页小部件、小部件设置页，以及皮肤预览中的首页与小部件。应用内使用 Element Plus `--el-*` 变量或宿主变量的组件会自动跟随；应用内写死的颜色不会被变量覆盖。
- 预览页是独立页面路由 `/skins/preview/:id?target=pending|active`，支持 `device=desktop|mobile`、`theme=dark|light|ink` 与 `dock=windows|mac` 参数。PC 预览工具栏支持切换 Windows / Mac 两种 Dock 模式，切换只影响预览 iframe，不会修改真实的桌面设置。预览页在独立 iframe 中渲染真实的首页路由（`/skin-render/desktop` 或 `/skin-render/mobile/home`），宿主类名、组件结构、首页数据、小部件与任务栏运行标签都和实际首页一致；iframe 会注入相同的 `data-skin` 属性和 `data-bf-skin-preview="true"` 标记，并加载待预览的样式和脚本。预览区域为只读画面，点击不会影响真实桌面布局；桌面端预览底部的标签栏支持切换，但标签不可关闭。
- 桌面预览在首页之外固定提供两个内置标签页，用于检查皮肤对 Element Plus 标准组件和系统页面的覆盖效果：
  - **系统组件**：固定静态展示系统宿主与内置应用实际使用的 Element Plus 组件，包含表单控件、按钮、表格、标签、进度条、分页、树、步骤条、提示、结果页、下拉菜单、气泡、弹窗、抽屉、MessageBox、Message 等示例；服务式组件和弹窗类示例可在本地安全打开，不会改动真实数据或配置。
  - **系统设置**：直接复用真实的系统设置页组件，字段、Logo、布局和样式与线上设置页保持一致；内部设置/邮件服务器/系统更新页签可以切换，保存、上传、删除、测试、更新等操作按钮在预览中被拦截，不会修改真实配置。
  - 这两个标签页的内容固定，不支持关闭或新增；AI 可以通过预览页工具栏切换深色/浅色/墨水屏以及 Windows / Mac Dock 模式，再点这两个标签检查皮肤变量与两种任务栏/Dock 样式是否完整。固定标签也会展示“打开标签页”时任务栏/Dock 的样式。
- 预览页地址已经包含登录态；AI 只需把地址发给用户，让用户在浏览器中查看即可。
- 宿主会在加载脚本后调用全局钩子（如果存在）：
  ```js
  window.BrookFileSkin = {
    mount(root, ctx) {
      // root：宿主页面和预览页为 document.body；应用/小部件 iframe 内为 iframe 的 document.body
      // ctx：{ mode: 'app' | 'preview', surface?: 'frame', skinId, target, baseUrl, manifest }
      // surface === 'frame' 表示当前挂载在应用、小部件或设置页 iframe 内；宿主页面没有该字段
      // 可在此监听事件、添加装饰节点、加载额外资源
      return () => { /* 可选清理函数 */ }
    },
    unmount(root) {}
  }
  ```
  `mount` 可以返回清理函数，宿主在卸载皮肤、切换皮肤或离开预览页时调用；同时会调用 `unmount(root)`。脚本可能被重复加载（版本/目标变化），不要依赖只执行一次的全局状态。
- 皮肤脚本同样会注入应用/小部件 iframe。仅在宿主页面或皮肤预览页使用的装饰层（例如首页背景光晕）应在 `ctx.surface === 'frame'` 时跳过，其他逻辑按 `root` 实际所在的文档处理，不要假设 `document` 一定是宿主页面。
- 脚本通过相对路径引用包内其他 JS 时，使用 `ctx.baseUrl` 拼接，例如 `ctx.baseUrl + '/assets/lib.js'`；不要写死绝对站点地址。

## CSS 框架与稳定挂载点

皮肤通过 `html[data-skin="<skin_id>"]` 作用域隔离。推荐所有规则都以该前缀开头，避免影响登录页和预览工具栏。

### 主题变量

主框架根容器 `.home-container` 暴露以下变量，皮肤可以直接重定义：

- 背景与文字：`--bg-primary`、`--bg-secondary`、`--bg-tertiary`、`--text-primary`、`--text-secondary`、`--text-muted`
- 边框与卡片：`--border-color`、`--border-light`、`--card-bg`、`--card-border`
- 顶栏与按钮：`--header-bg`、`--mobile-header-bg`、`--action-btn-bg`、`--action-btn-hover`、`--icon-color`
- 首页桌面：`--desktop-bg`、`--taskbar-bg`、`--taskbar-border`、`--taskbar-hover`、`--taskbar-active`、`--cell-hover-bg`、`--cell-hover-ring`
- Element Plus：`--el-color-primary`、`--el-bg-color`、`--el-text-color-primary`、`--el-border-color` 等 CSS 变量同样可以在 `html[data-skin="..."]` 下覆盖，标准按钮、下拉、输入框等会自动跟随。完整变量和定制规范见下一节。

### Element Plus 变量定制规范

宿主与内置应用统一使用 Element Plus 的 CSS 变量体系；皮肤优先覆盖变量，不要直接改写 Element Plus 内部元素类名或结构。所有覆盖都放在 `html[data-skin="<skin_id>"]` 作用域下，避免影响登录页、预览页工具栏和其他页面。

```css
html[data-skin="my-skin"] {
  --el-color-primary: #e95420;
  --el-color-primary-light-3: #f07a4d;
  --el-color-primary-light-5: #f59c7a;
  --el-color-primary-light-7: #f9bfa8;
  --el-color-primary-light-8: #fbd2c2;
  --el-color-primary-light-9: #fce6dc;
  --el-color-primary-dark-2: #ba431a;

  --el-bg-color: #17191f;
  --el-bg-color-page: #101217;
  --el-bg-color-overlay: #20232b;
  --el-text-color-primary: #f2f4f8;
  --el-text-color-regular: #d5dae3;
  --el-text-color-secondary: #9aa3b2;
  --el-border-color: #3a3e4a;
  --el-border-color-light: #333744;
  --el-border-color-lighter: #2c303b;
  --el-fill-color-light: #242833;
  --el-fill-color-blank: #17191f;
}
```

- **必须成组覆盖**：Element Plus 不会根据 `--el-color-primary` 自动推导浅色/深色变体。修改主色时必须同时提供 `--el-color-primary-light-3`、`-light-5`、`-light-7`、`-light-8`、`-light-9` 和 `--el-color-primary-dark-2`；`success`、`warning`、`danger`、`error`、`info` 如果也要改色，同样成组提供各自 `-light-*` / `-dark-2`。
- **中性色变量**：
  - 背景：`--el-bg-color`、`--el-bg-color-page`、`--el-bg-color-overlay`（气泡、下拉、Popper 等浮层背景）
  - 文字：`--el-text-color-primary`、`--el-text-color-regular`、`--el-text-color-secondary`、`--el-text-color-placeholder`、`--el-text-color-disabled`
  - 边框：`--el-border-color`、`--el-border-color-light`、`--el-border-color-lighter`、`--el-border-color-extra-light`、`--el-border-color-dark`、`--el-border-color-darker`
  - 填充：`--el-fill-color`、`--el-fill-color-light`、`--el-fill-color-lighter`、`--el-fill-color-extra-light`、`--el-fill-color-dark`、`--el-fill-color-darker`、`--el-fill-color-blank`
  - 其他：`--el-mask-color`、`--el-mask-color-extra-light`、`--el-disabled-bg-color`、`--el-disabled-text-color`、`--el-disabled-border-color`、`--el-border-radius-base`、`--el-border-radius-small`、`--el-border-radius-round`、`--el-border-radius-circle`、`--el-box-shadow`、`--el-box-shadow-light`、`--el-box-shadow-lighter`、`--el-box-shadow-dark`、`--el-transition-duration`、`--el-transition-duration-fast`
- **主题选择器**：宿主在 `<html>` 上切换主题，浅色无额外类名，深色为 `html.dark`，墨水屏为 `html.ink`。皮肤需要区分主题时使用 `html[data-skin="<id>"].dark { ... }`、`html[data-skin="<id>"].ink { ... }`；墨水屏主题对黑白对比、直角、无阴影有强制要求，不要求所有皮肤完整重做墨水屏，但不要用高优先级选择器破坏墨水屏的基础黑白可读性。
- **浮层组件**：`el-dialog`、`el-drawer`、`el-message-box`、`el-popover`、`el-tooltip`、下拉和选择器 Popper、日期/时间面板、`ElMessage` 都会挂载到 `body`，不在 `.home-container` 内。优先通过 `--el-bg-color-overlay`、`--el-text-color-*`、`--el-border-color-*`、`--el-box-shadow*` 控制；如果必须精修，使用 `html[data-skin="<id>"] .el-dialog` 这类全局作用域选择器，不要写 `.home-container .el-dialog`（匹配不到）。
- **避免破坏性覆盖**：不要用 `* { ... }`、不要隐藏 Element Plus 的遮罩/加载层、不要给 `.el-overlay` 设置会阻断滚动的样式；少用 `!important`，仅在和宿主主题规则冲突时按需使用。可用“系统组件”标签页里的弹窗、抽屉、MessageBox、Message、下拉、气泡等本地示例验证效果。
- **组件清单**：
  - 系统宿主：`el-alert`、`el-avatar`、`el-breadcrumb`、`el-breadcrumb-item`、`el-button`、`el-button-group`、`el-checkbox`、`el-checkbox-group`、`el-date-picker`、`el-dialog`、`el-divider`、`el-drawer`、`el-dropdown`、`el-dropdown-item`、`el-dropdown-menu`、`el-empty`、`el-form`、`el-form-item`、`el-icon`、`el-image-viewer`、`el-input`、`el-input-number`、`el-link`、`el-option`、`el-pagination`、`el-popover`、`el-progress`、`el-radio`、`el-radio-button`、`el-radio-group`、`el-result`、`el-select`、`el-slider`、`el-step`、`el-steps`、`el-switch`、`el-table`、`el-table-column`、`el-tab-pane`、`el-tabs`、`el-tag`、`el-time-picker`、`el-tooltip`、`el-tree`、`el-tree-select`，以及服务式组件 `ElMessage`、`ElMessageBox`。
  - 内置应用：离线下载使用 `el-alert`、`el-button`、`el-checkbox`、`el-dialog`、`el-empty`、`el-icon`、`el-input`、`el-progress`、`el-radio-button`、`el-radio-group`、`el-tag`；日程使用 `el-button`、`el-checkbox`、`el-date-picker`、`el-icon`、`el-input`、`el-option`、`el-select`、`el-time-picker`、`el-time-select`；视频使用 `el-alert`、`el-button`、`el-button-group`、`el-dialog`、`el-empty`、`el-icon`、`el-input`、`el-option`、`el-progress`、`el-select`、`el-slider`、`el-switch`；电子书、云笔记、密码库未直接使用 Element Plus 标签，主要使用自定义样式和宿主变量。内置应用与外置应用均在独立 iframe 中运行，宿主会把当前皮肤的 `data-skin` 属性、样式和脚本注入到这些同源 iframe 以及首页小部件、小部件设置页和应用开发预览中，因此其中的 Element Plus 变量、应用使用的宿主变量会自动跟随，不需要皮肤额外写穿透样式；应用自身写死的颜色不受变量控制。
- **自测顺序**：在预览页依次切换 PC 桌面/系统组件/系统设置三个固定标签（移动端看移动首页），分别检查深色、浅色、墨水屏；系统设置页内部还可以切换设置、邮件服务器、系统更新页签。重点核对按钮、输入框、下拉弹层、表格、标签、进度条、提示、设置页表单、弹窗和抽屉的背景、文字、边框、主色和圆角。预览页支持切换标签但不能关闭标签，标签页内容固定，不要依赖关闭标签后的布局变化。

### 首页稳定类名

PC 与移动端首页共用以下结构；预览页渲染的就是同一套真实首页组件，所以没有额外的预览专用骨架类名，开发时直接按这些宿主类名编写即可。

- 外壳：`.home-container`（PC 有 `is-home`、`dark`、`ink`、`style-mac`；移动端有 `mobile-layout`）、`.main-content`、`.content-area`
- 顶栏：`.header`（PC）、`.mobile-header`（移动端）、`.brand-name`、`.action-btn`、`.mobile-action-btn`、`.taskbar-tray`
- 桌面启动器：`.launcher`（`launcher--pc` / `launcher--mac`）、`.launcher-stage`、`.grid`、`.cell`、`.cell-label`、`.tile`、`.folder-preview`、`.empty`
- 小部件：`.widget-shell`、`.widget-shell--pc`、`.widget-shell--mobile`、`.widget-layer`
- 底部任务栏/Dock：`.tabbar`、`.mac-tabbar`、`.mac-dock`、`.mac-dock-item`、`.mac-dock-tray`、`.tab-home`、`.tab`
- 预览页外壳（工具栏、缩放容器、切换操作等）不属于皮肤作用范围；只有 iframe 内部的真实首页 DOM 会加载皮肤，首页里的小部件 iframe 也会同步注入，因此皮肤样式和脚本看到的节点与线上首页一致。

### 覆盖范围

- **必须完整覆盖**：PC 端首页、移动端首页的整体背景、顶栏、图标网格、图标文字、小部件容器、底部任务栏/Dock。
- **尽量覆盖**：使用 Element Plus CSS 变量的标准按钮、输入框、下拉菜单、弹窗、标签等，以及内置/外置应用、小部件中使用了 Element Plus 变量或宿主变量的组件。
- **不要求覆盖**：轻应用/小程序内部页面中写死的结构和颜色；宿主已注入皮肤样式与脚本，但应用若未使用 CSS 变量则不会自动跟随，不要求皮肤为单个轻应用重写其内部页面。
- 注意宿主某些样式带 scoped 优先级；使用 `html[data-skin="<id>"] .home-container ...` 这类带属性前缀的选择器可以稳定覆盖。`!important` 尽量少用，仅在和 Element Plus 内部样式冲突时按需使用。

## 视觉与体验建议

- 同时适配深色/浅色/墨水屏预览：预览页工具栏可以切换主题，皮肤应该至少在默认深色下完整可读；如果样式依赖主题，用 `html[data-skin="..."] .home-container.dark` / `.home-container.ink` 区分。不强制所有皮肤适配墨水屏，但用户可以在预览中查看皮肤在墨水屏主题下的表现。
- 保证图标文字在复杂背景上的对比度，必要时给 `.cell-label` 加文字阴影或半透明底。
- 移动端预览宽度约 390px，注意 `.grid` 列宽、顶栏按钮和底部安全区不要溢出。
- 图片素材使用 `webp` / `png` / `avif` 控制体积；优先把背景放在 `.home-container` 或 `.launcher` 上，不要在 CSS 中引用外网地址（离线/内网环境可能无法访问，且用户确认前不会预加载外部依赖）。
- 打包前检查 `skin.json` 的 `id`、`version` 与所有路径引用真实存在；提交失败会返回 `SKIN_JSON_MISSING`、`SKIN_JSON_INVALID`（附带 `errors`）或 `SKIN_PACKAGE_TOO_LARGE`。

## 常见错误码

| fail_code | 说明 |
| --- | --- |
| `SKIN_JSON_MISSING` | zip 根目录或一级子目录没有 `skin.json` |
| `SKIN_JSON_INVALID` | `skin.json` JSON 或字段校验失败，`errors` 中列出具体原因 |
| `SKIN_FORBIDDEN` | 当前 AI 连接没有管理员权限 |
| `SKIN_NOT_FOUND` | `skin_id` 不存在（或尚未上架/没有对应目标包） |
| `SKIN_TARGET_NOT_FOUND` | 请求的 `pending` / `active` 目标不存在 |
| `SKIN_ID_TAKEN` | 导入或恢复的皮肤 ID 已存在且不允许覆盖 |
| `DUPLICATE_SKIN_ID` | 导入的压缩包内包含重复的皮肤 ID |
| `NO_SKINS` | 没有可备份或可恢复的皮肤 |
| `SKIN_PACKAGE_TOO_LARGE` | 皮肤包或皮肤归档超过解压大小限制 |
| `SKIN_IMPORT_FAILED` | 皮肤归档无法读取或解析 |
| `INVALID_FILE_DATA` | 上传的不是合法 zip |