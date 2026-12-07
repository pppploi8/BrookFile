# 网盘 Skill

把用户的网盘接到 AI 客户端：在用户授权的目录内读写文件、管理记忆、发送消息、提交与更新轻应用、建立内网穿透通道。

## 依赖

- Python 3.8+
- `websockets`（`tunnel` 子命令）

## 入口

所有能力都通过同一个脚本调用：

```
python3 cli.py <命令> [参数]
```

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

记忆是按标题定位的一组 JSON 文件，主索引只存标题，最多 50 条：

```
python3 cli.py memory list
python3 cli.py memory read --title 写作偏好
python3 cli.py memory write --title 写作偏好 --tags 写作,偏好 --content "..."
python3 cli.py memory edit --title 写作偏好 --content "..."
python3 cli.py memory search --keyword 写作
python3 cli.py memory delete --title 写作偏好
```

## 消息

```
python3 cli.py notify --title 任务完成 --body 结果已写入 /笔记 --level info
```

消息进入网盘「通知中心」，同时按用户的推送设置补发邮件。

## 轻应用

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

开发界面前先确定 `render`：默认使用 `embedded`（局部页面）；只有用户明确要求全屏时才使用 `full`（全屏），不得自行把常规应用做成全屏。`render` 省略时按 `embedded` 处理。

`app.json.icon` 必填：必须是包内单色线性 SVG 的相对路径，且图标文件真实存在；提交和更新前 CLI 会先校验，缺失或格式不符会直接拒绝上传。

调试应用时，提交后不会自动启动；必须由 Agent 用 `app dev bind` 为 `app.json.dirs` 中每个 key 指定 AI 授权目录内的路径，再执行 `app dev start`。后端没有默认调试目录。

```text
python3 cli.py app dev bind --app-id <app_id> --key <key> --path <路径>
python3 cli.py app dev start --app-id <app_id>
python3 cli.py app dev status --app-id <app_id>
python3 cli.py app dev close --app-id <app_id>
python3 cli.py app dev destroy --app-id <app_id>
```

`app list` 返回当前已上架的轻应用，包含 `app_id`、名称、版本、启用状态、目录需求与已绑定目录；看不到待上架或已下架的应用。`app call` 用当前连接的用户身份调用已启用应用的导出函数；应用在 `app.json.cli` 声明函数后，只允许调用声明中的函数，未声明的导出函数返回 `APP_METHOD_INVALID`。函数参数通过 `--body` 传 JSON，结果直接以 JSON 输出。它适合饮食、消费等由 Agent 写入、页面只读的场景；调用前先用 `app status <app_id>` 查看 `cli` 函数列表与 `bound_dirs`。
应用目录至少包含 `app.json`；提交、更新、源码下载与隧道接入只对管理员连接开放，普通连接会得到 `APP_FORBIDDEN`。提交后等待管理员在网盘「轻应用管理」确认上架，并为用户设置数据目录。
同一 `app_id` 已上架时再次提交会形成「更新待确认」，管理员确认后才替换正在服务的版本。

## 日程

日程应用已声明 CLI 管理函数，先确认状态和目录绑定，再进行对话式管理：

```text
python3 cli.py app status schedule
python3 cli.py app call schedule eventList --body '{"start":"2026-12-07","end":"2026-12-13"}'
python3 cli.py app call schedule eventGet --body '{"id":"evt_xxx"}'
python3 cli.py app call schedule eventSave --body '{"title":"产品评审","start":"2026-12-08 14:00","duration":60,"all_day":false,"repeat":"none","reminder":15,"location":"会议室","description":"带上原型"}'
python3 cli.py app call schedule eventSave --body '{"id":"evt_xxx","title":"产品评审（改期）","start":"2026-12-09 10:00","duration":60,"all_day":false,"repeat":"none","reminder":15,"location":"","description":""}'
python3 cli.py app call schedule eventDelete --body '{"id":"evt_xxx"}'
```

`start` 使用 `YYYY-MM-DD HH:mm`；全天日程使用 `YYYY-MM-DD` 并传 `all_day: true`。新建不传 `id`，修改时传 `id`。重复规则 `repeat` 支持 `none` / `daily` / `weekly` / `monthly` / `yearly`；`reminder` 为提前分钟数，全天日程可另传 `reminder_day` / `reminder_time`。

需要开发或修改轻应用时，先运行 `python3 cli.py docs app` 获取当前网盘版本的开发文档；文档由网盘实时提供，不在本文件中内嵌，也不需要随网盘版本更新 CLI。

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
