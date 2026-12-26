#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""BrookFile Skill CLI

用法：
  python3 cli.py auth --server <网盘地址> --client-name <客户端名称>
  python3 cli.py status | revoke
  python3 cli.py roots | list <路径> | read <路径> | write <路径> ...
  python3 cli.py memory list|read|write|edit|delete|search
  python3 cli.py notify --title <标题> [--body ...]
  python3 cli.py app list|submit <目录>|status <app_id>|update <目录>|source <app_id>|logs <app_id> [--level ...] [--source ...]|call <app_id> <method> [--body <JSON>]
  python3 cli.py skin list|submit <目录>|status <skin_id>
  python3 cli.py tunnel --app <app_id> --name <通道名> --type http|ws|tcp --upstream <地址>
  python3 cli.py docs install|skill|app|skin
"""

import argparse
import base64
import io
import json
import os
import sys
import time
import urllib.request
import urllib.error
import zipfile
from pathlib import Path

CONFIG_DIR = Path.cwd() / ".brookfile"
CONFIG_FILE = CONFIG_DIR / "skill.json"
CHUNK = 512 * 1024
CLI_VERSION = "2"
_cli_update_notified = False


class ApiError(Exception):
    def __init__(self, code, detail=""):
        super().__init__(code)
        self.code = code
        self.detail = detail


def load_config():
    if not CONFIG_FILE.exists():
        return {}
    try:
        return json.loads(CONFIG_FILE.read_text(encoding="utf-8"))
    except Exception:
        return {}


def save_config(config):
    CONFIG_DIR.mkdir(parents=True, exist_ok=True)
    CONFIG_FILE.write_text(json.dumps(config, ensure_ascii=False, indent=2), encoding="utf-8")
    try:
        os.chmod(CONFIG_FILE, 0o600)
    except Exception:
        pass


def base_url(explicit=None):
    if explicit:
        return explicit.rstrip("/")
    config = load_config()
    server = config.get("server")
    if not server:
        print("请先运行：python3 cli.py auth --server <网盘地址> --client-name <客户端名称>", file=sys.stderr)
        sys.exit(2)
    return server.rstrip("/")


def token():
    config = load_config()
    value = config.get("token")
    if not value:
        print("尚未授权，请先运行 cli.py auth", file=sys.stderr)
        sys.exit(2)
    return value


def _print_cli_tip(tip):
    global _cli_update_notified
    if _cli_update_notified or not tip:
        return
    _cli_update_notified = True
    print(str(tip), flush=True)


def _print_cli_update(server, headers):
    latest = ""
    for key, value in (headers or {}).items():
        if key.lower() == "x-bf-cli-update":
            latest = str(value).strip()
            break
    if not latest or latest == CLI_VERSION:
        return
    _print_cli_tip(
        "CLI 脚本有更新（本地版本 %s，服务端版本 %s），请重新下载 %s/ai/skill/cli.py 覆盖当前脚本。"
        % (CLI_VERSION, latest, server.rstrip("/"))
    )


def request(server, path, payload=None, raw=False, timeout=60, method="POST"):
    body = None
    headers = {
        "Content-Type": "application/json",
        "Accept": "application/json",
        "X-BF-CLI-Version": CLI_VERSION,
    }
    if payload is not None:
        body = json.dumps(payload).encode("utf-8")
    if path.startswith(("/api/skill/", "/api/dev-apps/")) and path not in ("/api/skill/auth/start", "/api/skill/auth/poll"):
        headers["Authorization"] = "Bearer " + token()
    req = urllib.request.Request(server + path, data=body, headers=headers, method=method)
    resp_headers = {}
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            data = resp.read()
            resp_headers = dict(resp.headers)
            if raw:
                _print_cli_update(server, resp_headers)
                return data, resp_headers
            parsed = json.loads(data.decode("utf-8"))
    except urllib.error.HTTPError as exc:
        resp_headers = dict(exc.headers or {})
        data = exc.read()
        try:
            parsed = json.loads(data.decode("utf-8"))
        except Exception:
            _print_cli_update(server, resp_headers)
            raise ApiError("HTTP_%d" % exc.code)
    except urllib.error.URLError as exc:
        raise ApiError("NETWORK_ERROR", str(exc))

    if isinstance(parsed, dict) and parsed.get("tips"):
        _print_cli_tip(parsed.get("tips"))
    else:
        _print_cli_update(server, resp_headers)
    if not parsed.get("success"):
        raise ApiError(parsed.get("fail_code", "UNKNOWN"), parsed.get("detail", ""))
    return parsed.get("data")


def human_size(size):
    value = float(size)
    for unit in ("B", "KB", "MB", "GB"):
        if value < 1024 or unit == "GB":
            return ("%.1f %s" % (value, unit)) if unit != "B" else ("%d B" % int(value))
        value /= 1024.0
    return "%d B" % int(size)


# ---------- auth ----------

def cmd_auth(args):
    server = args.server.rstrip("/")
    name = args.client_name
    data = request(server, "/api/skill/auth/start", {"client_name": name})
    code = data["code"]
    url = data["verify_url"]
    print("授权地址：%s" % url)
    print("请让用户在浏览器中打开上面的地址，确认客户端名称、目录权限后点击「同意授权」。")
    if args.no_wait:
        return 0

    deadline = time.time() + (data.get("expires_in") or 600)
    last = None
    while time.time() < deadline:
        time.sleep(3)
        try:
            status = request(server, "/api/skill/auth/poll", {"code": code})
        except ApiError as exc:
            if exc.code in ("DEVICE_CODE_EXPIRED", "DEVICE_CODE_NOT_FOUND"):
                print("授权码已失效，请重新运行 auth。", file=sys.stderr)
                return 1
            if exc.code == "DEVICE_CODE_REJECTED":
                print("用户拒绝了授权。", file=sys.stderr)
                return 1
            raise
        state = status.get("status")
        if state == "approved":
            config = load_config()
            config.update({
                "server": server,
                "token": status["token"],
                "client_name": status.get("client_name") or name,
                "expires_at": status.get("expires_at"),
            })
            save_config(config)
            print("授权完成，凭证已保存到 %s" % CONFIG_FILE)
            return 0
        if last != state:
            print("等待用户在浏览器中确认……")
            last = state
    print("等待超时，请重新运行 auth。", file=sys.stderr)
    return 1


def cmd_status(_args):
    server = base_url()
    data = request(server, "/api/skill/fs/roots")
    config = load_config()
    print("网盘：%s" % server)
    print("客户端：%s" % data.get("client", config.get("client_name", "")))
    print("有效期至：%s" % (config.get("expires_at") or "永久"))
    roots = data.get("roots") or []
    if not roots:
        print("授权目录：无")
    else:
        print("授权目录：")
        for root in roots:
            print("  %-32s %s" % (root["path"], root["permission"]))
    return 0


def cmd_revoke(_args):
    server = base_url()
    request(server, "/api/skill/auth/logout")
    config = load_config()
    config.pop("token", None)
    save_config(config)
    print("授权已撤销")
    return 0


# ---------- fs ----------

def cmd_roots(_args):
    data = request(base_url(), "/api/skill/fs/roots")
    for root in data.get("roots") or []:
        print("%-40s %s" % (root["path"], root["permission"]))
    return 0


def cmd_list(args):
    data = request(base_url(), "/api/skill/fs/list", {"path": args.path})
    items = data.get("items") or []
    if args.json:
        print(json.dumps(items, ensure_ascii=False, indent=2))
        return 0
    print("%s（%d 项）" % (data.get("path"), len(items)))
    for item in items:
        kind = "d" if item["type"] == "dir" else "-"
        print("%s %10s  %-20s %s" % (kind, "" if item["type"] == "dir" else human_size(item["size"]), item["mtime"], item["name"]))
    return 0


def cmd_read(args):
    data, _headers = request(base_url(), "/api/skill/fs/read", {"path": args.path}, raw=True, timeout=300)
    if args.output:
        Path(args.output).write_bytes(data)
        print("已保存到 %s（%s）" % (args.output, human_size(len(data))))
    else:
        sys.stdout.buffer.write(data)
    return 0


def cmd_write(args):
    server = base_url()
    if args.file:
        content = Path(args.file).read_bytes()
    else:
        content = sys.stdin.buffer.read()

    if len(content) <= CHUNK:
        request(server, "/api/skill/fs/write", {
            "path": args.path,
            "encoding": "base64",
            "data": base64.b64encode(content).decode("ascii"),
        })
        print("已写入 %s（%s）" % (args.path, human_size(len(content))))
        return 0

    start = request(server, "/api/skill/fs/upload_start", {"path": args.path, "size": len(content)})
    upload_id = start["upload_id"]
    offset = 0
    while offset < len(content):
        chunk = content[offset:offset + CHUNK]
        request(server, "/api/skill/fs/upload_chunk", {
            "upload_id": upload_id,
            "offset": offset,
            "data": base64.b64encode(chunk).decode("ascii"),
        }, timeout=300)
        offset += len(chunk)
    request(server, "/api/skill/fs/upload_complete", {"upload_id": upload_id}, timeout=300)
    print("已写入 %s（%s）" % (args.path, human_size(len(content))))
    return 0


def cmd_mkdir(args):
    request(base_url(), "/api/skill/fs/mkdir", {"path": args.path})
    print("已创建 %s" % args.path)
    return 0


def cmd_rename(args):
    request(base_url(), "/api/skill/fs/rename", {"path": args.path, "name": args.name})
    print("已重命名为 %s" % args.name)
    return 0


def cmd_move(args):
    request(base_url(), "/api/skill/fs/move", {"from": args.path, "to": args.target})
    print("已移动到 %s" % args.target)
    return 0


def cmd_delete(args):
    request(base_url(), "/api/skill/fs/delete", {"paths": args.paths})
    print("已删除 %d 项" % len(args.paths))
    return 0


def cmd_search(args):
    payload = {"keyword": args.keyword, "limit": args.limit}
    if args.path:
        payload["path"] = args.path
    data = request(base_url(), "/api/skill/fs/search", payload)
    items = data.get("items") or []
    for item in items:
        print("%-50s %s" % (item["path"], human_size(item["size"]) if item["type"] == "file" else "目录"))
    if not items:
        print("没有匹配的文件")
    return 0


# ---------- memory ----------

MEMORY_CONTENT_MAX_CHARS = 10000


def read_memory_file(path):
    source = Path(path)
    try:
        content = source.read_bytes().decode("utf-8-sig")
    except FileNotFoundError:
        raise SystemExit("记忆文件不存在：%s" % source)
    except UnicodeDecodeError as exc:
        raise SystemExit("记忆文件不是 UTF-8 文本：%s（%s）" % (source, exc))
    except OSError as exc:
        raise SystemExit("无法读取记忆文件 %s：%s" % (source, exc))
    chars = len(content)
    if chars > MEMORY_CONTENT_MAX_CHARS:
        raise SystemExit(
            "内容过长：当前 %d 字符，上限 %d 字符。未上传，请精简或拆分后重试。"
            % (chars, MEMORY_CONTENT_MAX_CHARS)
        )
    return content, chars


def cmd_memory(args):
    server = base_url()
    title = (args.title or "").strip()
    if args.action == "list":
        data = request(server, "/api/skill/memory/list", {})
        for item in data.get("items") or []:
            print("%s  %s" % (item.get("title") or "", item.get("updated_at") or ""))
        return 0
    if args.action == "read":
        if not title:
            raise SystemExit("memory read 需要 --title")
        data = request(server, "/api/skill/memory/read", {"title": title})
        content = data.get("content") or ""
        print(content)
        chars = data.get("chars", len(content))
        limit = data.get("limit", MEMORY_CONTENT_MAX_CHARS)
        if chars > limit:
            print(
                "警告：这条记忆有 %d 字符，超过单条上限 %d 字符；内容已完整返回，请拆分后重新写入。"
                % (chars, limit),
                file=sys.stderr,
            )
        return 0
    if args.action in ("write", "edit"):
        if not title:
            raise SystemExit("memory %s 需要 --title" % args.action)
        if args.content is not None:
            raise SystemExit(
                "memory %s 不再接受 --content。请先把内容写入本地 UTF-8 文件，再用 --file <文件> 上传，避免命令行转义导致内容被截断。"
                % args.action
            )
        if not args.file:
            raise SystemExit(
                "memory %s 必须用 --file <本地 UTF-8 文件> 提供内容；不要用命令行拼接或转义正文。"
                % args.action
            )
        content, chars = read_memory_file(args.file)
        payload = {"title": title, "content": content}
        if args.tags:
            payload["tags"] = [tag.strip() for tag in args.tags.split(",") if tag.strip()]
        data = request(server, "/api/skill/memory/%s" % args.action, payload)
        uploaded = data.get("chars")
        if uploaded is not None and uploaded != chars:
            raise SystemExit(
                "上传校验失败：本地文件 %d 字符，服务端记录 %d 字符，本次内容可能不完整。"
                % (chars, uploaded)
            )
        print(
            "记忆已%s %s（%d 字符，来源：%s）"
            % ("写入" if args.action == "write" else "更新", title, chars, Path(args.file))
        )
        return 0
    if args.action == "delete":
        if not title:
            raise SystemExit("memory delete 需要 --title")
        request(server, "/api/skill/memory/delete", {"title": title})
        print("记忆已删除 %s" % title)
        return 0
    if args.action == "search":
        keyword = args.keyword or ""
        data = request(server, "/api/skill/memory/search", {"keyword": keyword})
        for item in data.get("items") or []:
            print("%s  %s" % (item.get("title") or "", item.get("updated_at") or ""))
        return 0
    print("未知动作：%s" % args.action, file=sys.stderr)
    return 2


# ---------- notify ----------

def cmd_notify(args):
    payload = {"title": args.title, "body": args.body or "", "level": args.level}
    data = request(base_url(), "/api/skill/notify", payload)
    print("消息已发送（id=%s）" % data.get("id"))
    return 0


# ---------- app ----------

def zip_dir(path):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        base = Path(path)
        for file in sorted(base.rglob("*")):
            if file.is_dir() or file.name.startswith("."):
                continue
            archive.write(file, file.relative_to(base).as_posix())
    return buffer.getvalue()


def app_manifest_file(path):
    root = Path(path)
    manifest = root / "app.json"
    if manifest.is_file():
        return root, manifest
    if root.is_dir():
        candidates = [
            child for child in root.iterdir()
            if child.is_dir()
            and not child.name.startswith(".")
            and (child / "app.json").is_file()
        ]
        if len(candidates) == 1:
            return candidates[0], candidates[0] / "app.json"
    return root, manifest


def validate_app_icon(path):
    root, manifest_file = app_manifest_file(path)
    if not manifest_file.is_file():
        return "app.json 不存在"
    try:
        manifest = json.loads(manifest_file.read_text(encoding="utf-8"))
    except Exception as exc:
        return "app.json 解析失败：%s" % exc
    if not isinstance(manifest, dict):
        return "app.json 必须是对象"
    icon = manifest.get("icon")
    if not isinstance(icon, str) or not icon.strip():
        return "app.json.icon 必填，需指向包内 SVG 或图片图标"
    icon = icon.strip()
    if icon.startswith("/") or ".." in icon or "\\" in icon or "\0" in icon:
        return "app.json.icon 必须是包内相对路径：%s" % icon
    lower = icon.lower()
    if lower.endswith(".svg"):
        max_bytes = 64 * 1024
    elif lower.endswith((".png", ".jpg", ".jpeg", ".webp", ".gif")):
        max_bytes = 512 * 1024
    else:
        return "app.json.icon 必须是 SVG 或 PNG/JPEG/WebP/GIF：%s" % icon
    icon_path = root / icon
    if not icon_path.is_file():
        return "图标文件不存在：%s" % icon
    if icon_path.stat().st_size > max_bytes:
        return "图标文件过大：%s" % icon
    return None


def upload_zip(server, endpoint, path, app_id=None, dev=False):
    if app_id:
        meta_file = Path(path) / "meta.json"
        try:
            meta = json.loads(meta_file.read_text(encoding="utf-8"))
        except Exception:
            meta = {}
        meta["app_id"] = app_id
        meta_file.write_text(json.dumps(meta, ensure_ascii=False, indent=2), encoding="utf-8")
    payload = zip_dir(path)

    boundary = "----brookfile%d" % int(time.time() * 1000)
    body = io.BytesIO()
    body.write(("--%s\r\n" % boundary).encode())
    body.write(b'Content-Disposition: form-data; name="package"; filename="package.zip"\r\n')
    body.write(b"Content-Type: application/zip\r\n\r\n")
    body.write(payload)
    body.write(("\r\n--%s--\r\n" % boundary).encode())

    url = server + endpoint + ("?dev=1" if dev else "")
    req = urllib.request.Request(url, data=body.getvalue(), method="POST")
    req.add_header("Content-Type", "multipart/form-data; boundary=%s" % boundary)
    req.add_header("Authorization", "Bearer " + token())
    req.add_header("X-BF-CLI-Version", CLI_VERSION)
    try:
        with urllib.request.urlopen(req, timeout=300) as resp:
            parsed = json.loads(resp.read().decode("utf-8"))
            if isinstance(parsed, dict) and parsed.get("tips"):
                _print_cli_tip(parsed.get("tips"))
            else:
                _print_cli_update(server, dict(resp.headers))
    except urllib.error.HTTPError as exc:
        try:
            parsed = json.loads(exc.read().decode("utf-8"))
        except Exception:
            _print_cli_update(server, dict(exc.headers or {}))
            raise ApiError("HTTP_%d" % exc.code)
        if isinstance(parsed, dict) and parsed.get("tips"):
            _print_cli_tip(parsed.get("tips"))
        else:
            _print_cli_update(server, dict(exc.headers or {}))
    if not parsed.get("success"):
        errors = parsed.get("errors")
        if errors:
            raise ApiError(parsed.get("fail_code", "UNKNOWN"), "\n".join(errors))
        raise ApiError(parsed.get("fail_code", "UNKNOWN"), parsed.get("detail", ""))
    return parsed.get("data")


def cmd_app(args):
    if args.action in ("submit", "update"):
        problem = validate_app_icon(args.dir)
        if problem:
            print("应用图标校验失败：%s" % problem, file=sys.stderr)
            return 2
    server = base_url()
    if args.action == "list":
        data = request(server, "/api/skill/app/list", {})
        if getattr(args, "json_output", False):
            print(json.dumps(data, ensure_ascii=False, indent=2))
            return 0
        items = data.get("items") or []
        if not items:
            print("没有可用的应用")
            return 0
        print("%-24s %-24s %-10s %s" % ("app_id", "名称", "版本", "状态"))
        for item in items:
            state = "启用" if item.get("enabled") else "停用"
            if not item.get("dir_ready", True):
                state += "（待绑定目录）"
            dirs = ", ".join("%s=%s" % (d.get("key"), d.get("path")) for d in item.get("bound_dirs") or [])
            print("%-24s %-24s %-10s %s%s" % (
                item.get("app_id") or "",
                item.get("name") or "",
                item.get("version") or "",
                state,
                ("  " + dirs) if dirs else "",
            ))
        return 0
    if args.action == "submit":
        data = upload_zip(server, "/api/skill/app/submit", args.dir, args.app_id, getattr(args, "dev", False))
        print("已提交 app_id=%s，状态=%s" % (data.get("app_id"), data.get("status")))
        if getattr(args, "dev", False):
            print("已创建调试会话；调试目录已自动生成，执行 app dev start 启动调试。")
        else:
            print("请让用户在网盘「应用管理」中确认上架并设置数据目录。")
        return 0
    if args.action == "update":
        data = upload_zip(server, "/api/skill/app/update", args.dir, args.app_id, getattr(args, "dev", False))
        print("已提交更新 app_id=%s，状态=%s" % (data.get("app_id"), data.get("status")))
        if getattr(args, "dev", False):
            print("已创建调试会话；调试目录已自动生成，执行 app dev start 启动调试。")
        else:
            print("等待用户确认更新")
        return 0
    if args.action == "status":
        data = request(server, "/api/skill/app/status", {"app_id": args.app_id})
        print(json.dumps(data, ensure_ascii=False, indent=2))
        return 0
    if args.action == "call":
        app_id = args.app_id or args.value
        method = args.method or args.dir_path
        if not app_id:
            print("请用 --app-id 或第一个位置参数指定 app_id", file=sys.stderr)
            return 2
        if not method:
            print("请用 --method 或第二个位置参数指定函数名", file=sys.stderr)
            return 2
        raw = args.body
        if args.body_file:
            raw = Path(args.body_file).read_text(encoding="utf-8")
        payload = {}
        if raw:
            try:
                payload = json.loads(raw)
            except Exception:
                print("--body/--body-file 必须是合法 JSON", file=sys.stderr)
                return 2
        if not isinstance(payload, dict):
            print("调用参数必须是 JSON 对象", file=sys.stderr)
            return 2
        for item in getattr(args, "files", None) or []:
            if "=" not in item:
                print("--file 需要 字段=路径 格式，例如 --file torrent=./a.torrent", file=sys.stderr)
                return 2
            field, path_text = item.split("=", 1)
            field = field.strip()
            path_text = path_text.strip()
            if not field or not path_text:
                print("--file 需要 字段=路径 格式，例如 --file torrent=./a.torrent", file=sys.stderr)
                return 2
            try:
                content = Path(path_text).read_bytes()
            except Exception as exc:
                print("读取文件失败：%s (%s)" % (path_text, exc), file=sys.stderr)
                return 2
            if len(content) > 32 * 1024 * 1024:
                print("文件过大，--file 单文件上限 32 MB", file=sys.stderr)
                return 2
            payload[field] = base64.b64encode(content).decode("ascii")
        data = request(server, "/api/skill/app/call", {
            "app_id": app_id,
            "method": method,
            "payload": payload,
        })
        print(json.dumps(data, ensure_ascii=False, indent=2))
        return 0
    if args.action == "dev":
        action = args.value or "status"
        app_id = args.app_id
        if not app_id:
            print("请用 --app-id 指定 app_id", file=sys.stderr)
            return 2
        if action == "call":
            method = args.method or ""
            if not method:
                print("请用 --method 指定方法名", file=sys.stderr)
                return 2
            payload = {}
            if args.body:
                try:
                    payload = json.loads(args.body)
                except Exception:
                    payload = args.body
            data = request(server, "/api/dev-apps/%s/%s" % (app_id, method), payload)
            print(json.dumps(data, ensure_ascii=False, indent=2))
            return 0
        if action == "settings":
            data = request(server, "/api/skill/app/dev/settings", {"app_id": app_id, "ttl_minutes": args.ttl})
            print("TTL=%s 分钟" % data.get("ttl_minutes"))
            return 0
        if action in ("status", "close", "resume", "destroy", "clean", "start"):
            endpoint = "resume" if action == "start" else action
            data = request(server, "/api/skill/app/dev/%s" % endpoint, {"app_id": app_id})
            if action == "status":
                print(json.dumps(data, ensure_ascii=False, indent=2))
            elif action == "start":
                print("启动完成")
            elif action == "clean":
                print("调试数据已清理")
            else:
                print("%s 完成" % action)
            return 0
        print("未知 dev 动作：%s" % action, file=sys.stderr)
        return 2
    if args.action == "source":
        data, _ = request(server, "/api/skill/app/source", {"app_id": args.app_id}, raw=True, timeout=300)
        out = Path(args.output or ("%s-src" % args.app_id))
        out.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(io.BytesIO(data)) as zf:
            zf.extractall(out)
        print("已保存到 %s" % out)
        return 0
    if args.action == "logs":
        payload = {"app_id": args.app_id, "limit": 50}
        if args.cursor:
            payload["cursor"] = args.cursor
        if args.user:
            payload["user"] = args.user
        if args.level:
            payload["level"] = args.level
        if args.source:
            payload["source"] = args.source
        data = request(server, "/api/skill/app/logs", payload)
        for item in data.get("items") or []:
            print("%s [%s] %s %s" % (item.get("time"), item.get("level"), item.get("source"), item.get("message")))
        if data.get("next_cursor"):
            print("--cursor %s 继续" % data["next_cursor"])
        return 0
    print("未知动作：%s" % args.action, file=sys.stderr)
    return 2


# ---------- tunnel ----------

async def run_tunnel(args):
    try:
        import asyncio
        import inspect
        import websockets
    except ImportError:
        print("缺少依赖 websockets，请先 pip install websockets", file=sys.stderr)
        return 2

    server = base_url()
    ws_url = server.replace("https://", "wss://").replace("http://", "ws://") + "/api/skill/tunnel"
    headers = {"Authorization": "Bearer " + token()}
    kind = args.type
    upstream = args.upstream
    header_kw = "additional_headers" if "additional_headers" in inspect.signature(websockets.connect).parameters else "extra_headers"

    delay = 3
    while True:
        try:
            await tunnel_session(args, ws_url, headers, header_kw, kind, upstream)
            delay = 3
        except asyncio.CancelledError:
            raise
        except Exception as exc:
            print("通道连接中断：%s，%s 秒后重连" % (exc, delay), file=sys.stderr, flush=True)
            await asyncio.sleep(delay)
            delay = min(delay * 2, 30)


async def tunnel_session(args, ws_url, headers, header_kw, kind, upstream):
    import asyncio
    import queue
    import ssl
    import threading
    import urllib.parse
    import websockets
    from http.client import HTTPConnection, HTTPSConnection

    async with websockets.connect(
        ws_url,
        max_size=None,
        ping_interval=20,
        ping_timeout=20,
        close_timeout=5,
        **{header_kw: headers}
    ) as ws:
        await ws.send(json.dumps({"app_id": args.app, "name": args.name, "dev": args.dev}))
        first = json.loads(await ws.recv())
        if first.get("t") != "ready":
            raise RuntimeError("通道注册失败：%s" % first.get("fail_code", first))
        print("通道已就绪：app=%s name=%s type=%s upstream=%s%s" % (args.app, args.name, kind, upstream, " (dev)" if args.dev else ""), file=sys.stderr, flush=True)

        stream_http = bool(first.get("stream_http"))
        loop = asyncio.get_running_loop()
        send_lock = asyncio.Lock()

        async def send_frame(frame):
            async with send_lock:
                await ws.send(json.dumps(frame, ensure_ascii=False))

        def send_frame_sync(frame):
            future = asyncio.run_coroutine_threadsafe(send_frame(frame), loop)
            return future.result()

        conns = {}
        http_conns = {}

        def upstream_base():
            base = urllib.parse.urlsplit(upstream.rstrip("/"))
            if not base.hostname:
                raise ValueError("无效的上游地址：%s" % upstream)
            return base

        def upstream_target(base, path):
            if not path.startswith("/"):
                path = "/" + path
            prefix = base.path.rstrip("/")
            return prefix + path if prefix else path

        def http_worker(conn_id, method, path, req_headers, has_body, state):
            hc = None
            headers_sent = False
            try:
                base = upstream_base()
                scheme = (base.scheme or "http").lower()
                port = base.port or (443 if scheme == "https" else 80)
                target = upstream_target(base, path)
                if scheme == "https":
                    hc = HTTPSConnection(base.hostname, port, timeout=30, context=ssl.create_default_context())
                else:
                    hc = HTTPConnection(base.hostname, port, timeout=30)
                state["hc"] = hc
                if state["cancel"].is_set():
                    raise ConnectionAbortedError("cancelled")
                hc.putrequest(method, target, skip_accept_encoding=True)
                skip_headers = {
                    "host", "content-length", "transfer-encoding", "connection",
                    "keep-alive", "proxy-connection", "proxy-authorization",
                    "proxy-authenticate", "upgrade", "te", "trailer", "expect",
                }
                content_length = None
                for key, value in (req_headers or {}).items():
                    lower = str(key).lower()
                    if lower == "content-length":
                        content_length = str(value).strip()
                        continue
                    if lower in skip_headers:
                        continue
                    hc.putheader(str(key), str(value))
                chunked = False
                if has_body and not content_length:
                    chunked = True
                    hc.putheader("Transfer-Encoding", "chunked")
                elif content_length is not None:
                    hc.putheader("Content-Length", content_length)
                hc.endheaders()
                if has_body:
                    while True:
                        chunk = state["queue"].get()
                        if chunk is None:
                            break
                        if state["cancel"].is_set():
                            raise ConnectionAbortedError("cancelled")
                        if chunked:
                            hc.send(("%x\r\n" % len(chunk)).encode("ascii") + chunk + b"\r\n")
                        else:
                            hc.send(chunk)
                    if state["cancel"].is_set():
                        raise ConnectionAbortedError("cancelled")
                    if chunked:
                        hc.send(b"0\r\n\r\n")
                if state["cancel"].is_set():
                    raise ConnectionAbortedError("cancelled")
                resp = hc.getresponse()
                resp_headers = {str(k): str(v) for k, v in resp.getheaders()}
                headers_sent = True
                send_frame_sync({
                    "t": "res",
                    "conn": conn_id,
                    "status": resp.status,
                    "headers": resp_headers,
                    "stream": True,
                })
                while not state["cancel"].is_set():
                    try:
                        data = resp.read1(65536)
                    except AttributeError:
                        data = resp.read(65536)
                    if not data:
                        break
                    send_frame_sync({
                        "t": "res_body",
                        "conn": conn_id,
                        "b": base64.b64encode(data).decode(),
                    })
                send_frame_sync({"t": "res_end", "conn": conn_id})
            except Exception as exc:
                try:
                    if not headers_sent:
                        body = str(exc).encode("utf-8")
                        send_frame_sync({
                            "t": "res",
                            "conn": conn_id,
                            "status": 502,
                            "headers": {"Content-Type": "text/plain; charset=utf-8"},
                            "stream": True,
                        })
                        if body:
                            send_frame_sync({
                                "t": "res_body",
                                "conn": conn_id,
                                "b": base64.b64encode(body).decode(),
                            })
                        send_frame_sync({"t": "res_end", "conn": conn_id})
                    else:
                        end = {"t": "res_end", "conn": conn_id}
                        if not state["cancel"].is_set():
                            end["e"] = str(exc)
                        send_frame_sync(end)
                except Exception:
                    pass
            finally:
                try:
                    if hc is not None:
                        hc.close()
                except Exception:
                    pass
                http_conns.pop(conn_id, None)

        async def local_ws(conn_id, url):
            try:
                remote = await websockets.connect(url, max_size=None)
                conns[conn_id] = {"remote": remote, "task": None}

                async def pump():
                    try:
                        async for message in remote:
                            if isinstance(message, bytes):
                                await send_frame({"t": "data", "conn": conn_id, "b": base64.b64encode(message).decode(), "x": "binary"})
                            else:
                                await send_frame({"t": "data", "conn": conn_id, "s": message, "x": "text"})
                    except Exception:
                        pass
                    finally:
                        conns.pop(conn_id, None)
                        try:
                            await send_frame({"t": "close", "conn": conn_id})
                        except Exception:
                            pass

                conns[conn_id]["task"] = __import__("asyncio").create_task(pump())
            except Exception as exc:
                print("上游 WebSocket 连接失败：%s" % exc, file=sys.stderr)

        async def local_tcp(conn_id, target):
            import asyncio
            host, _, port = target.rpartition(":")
            try:
                reader, writer = await asyncio.open_connection(host, int(port))
            except Exception as exc:
                print("上游 TCP 连接失败：%s" % exc, file=sys.stderr)
                await send_frame({"t": "close", "conn": conn_id})
                return
            conns[conn_id] = {"reader": reader, "writer": writer}

            async def pump():
                try:
                    while True:
                        data = await reader.read(65536)
                        if not data:
                            break
                        await send_frame({"t": "data", "conn": conn_id, "b": base64.b64encode(data).decode(), "x": "binary"})
                except Exception:
                    pass
                finally:
                    conns.pop(conn_id, None)
                    try:
                        await send_frame({"t": "close", "conn": conn_id})
                    except Exception:
                        pass

            __import__("asyncio").create_task(pump())

        async def dispatch(frame):
            action = frame.get("t")
            conn_id = frame.get("conn")
            if action == "open":
                if kind == "ws":
                    await local_ws(conn_id, upstream)
                elif kind == "tcp":
                    await local_tcp(conn_id, upstream)
            elif action == "data":
                raw = base64.b64decode(frame["b"]) if frame.get("b") else None
                text = frame.get("s")
                conn = conns.get(conn_id)
                if not conn:
                    return
                if kind == "ws":
                    if text is not None:
                        await conn["remote"].send(text)
                    elif raw is not None:
                        if frame.get("x") == "text":
                            await conn["remote"].send(raw.decode())
                        else:
                            await conn["remote"].send(raw)
                elif kind == "tcp":
                    if raw is not None:
                        conn["writer"].write(raw)
                        await conn["writer"].drain()
            elif action == "close":
                conn = conns.pop(conn_id, None)
                if not conn:
                    return
                if kind == "ws":
                    await conn["remote"].close()
                elif kind == "tcp":
                    conn["writer"].close()
            elif kind == "http" and action == "cancel":
                state = http_conns.get(conn_id)
                if state:
                    state["cancel"].set()
                    state["queue"].put(None)
                    hc = state.get("hc")
                    if hc is not None:
                        try:
                            hc.close()
                        except Exception:
                            pass
            elif kind == "http" and action == "req" and stream_http:
                path = frame.get("path") or "/"
                method = frame.get("method") or "GET"
                req_headers = dict(frame.get("headers") or {})
                body = None
                if frame.get("b"):
                    try:
                        body = base64.b64decode(frame["b"])
                    except Exception:
                        body = None
                has_body = bool(frame.get("body")) or body is not None
                state = {"queue": queue.Queue(), "cancel": threading.Event(), "hc": None}
                http_conns[conn_id] = state
                if body is not None:
                    state["queue"].put(body)
                    state["queue"].put(None)
                threading.Thread(
                    target=http_worker,
                    args=(conn_id, method, path, req_headers, has_body, state),
                    daemon=True,
                ).start()
            elif kind == "http" and action == "req_body":
                raw = base64.b64decode(frame["b"]) if frame.get("b") else b""
                state = http_conns.get(conn_id)
                if state and raw:
                    state["queue"].put(raw)
            elif kind == "http" and action == "req_end":
                state = http_conns.get(conn_id)
                if state:
                    state["queue"].put(None)
            elif action == "req" and kind == "http":
                path = frame.get("path") or "/"
                method = frame.get("method") or "GET"
                req_headers = {
                    k: v for k, v in (frame.get("headers") or {}).items()
                    if str(k).lower() not in ("host", "content-length")
                }
                body = base64.b64decode(frame["b"]) if frame.get("b") else None

                def do_request():
                    req = urllib.request.Request(upstream.rstrip("/") + path, data=body, headers=req_headers, method=method)
                    try:
                        with urllib.request.urlopen(req, timeout=30) as resp:
                            return resp.status, dict(resp.headers), resp.read()
                    except urllib.error.HTTPError as exc:
                        return exc.code, dict(exc.headers or {}), exc.read()
                    except Exception as exc:
                        return 502, {"Content-Type": "text/plain; charset=utf-8"}, str(exc).encode()

                loop_ = asyncio.get_event_loop()
                status, resp_headers, resp_body = await loop_.run_in_executor(None, do_request)
                await send_frame({
                    "t": "res",
                    "conn": conn_id,
                    "status": status,
                    "headers": resp_headers,
                    "b": base64.b64encode(resp_body).decode(),
                })

        try:
            async for message in ws:
                try:
                    frame = json.loads(message)
                except Exception:
                    continue
                try:
                    await dispatch(frame)
                except Exception as exc:
                    print("处理通道消息失败：%s" % exc, file=sys.stderr, flush=True)
        finally:
            for state in list(http_conns.values()):
                state["cancel"].set()
                state["queue"].put(None)
                hc = state.get("hc")
                if hc is not None:
                    try:
                        hc.close()
                    except Exception:
                        pass
            http_conns.clear()
            for conn in list(conns.values()):
                task = conn.get("task")
                if task:
                    task.cancel()
                remote = conn.get("remote")
                if remote:
                    try:
                        await remote.close()
                    except Exception:
                        pass
                writer = conn.get("writer")
                if writer:
                    try:
                        writer.close()
                    except Exception:
                        pass
            conns.clear()
    return 0


def cmd_tunnel(args):
    import asyncio
    try:
        return asyncio.run(run_tunnel(args))
    except KeyboardInterrupt:
        return 0


def cmd_skin(args):
    server = base_url()
    if args.action == "list":
        data = request(server, "/api/skill/skin/list", {})
        if getattr(args, "json_output", False):
            print(json.dumps(data, ensure_ascii=False, indent=2))
            return 0
        items = data.get("items") or []
        if not items:
            print("还没有皮肤")
            return 0
        for item in items:
            state = []
            if item.get("is_active"):
                state.append("当前使用")
            if item.get("has_active"):
                active = item.get("active") or {}
                state.append("线上 %s" % active.get("version", ""))
            if item.get("has_pending"):
                pending = item.get("pending") or {}
                state.append("待确认 %s" % pending.get("version", ""))
            print("%-24s %-20s %s" % (item.get("id") or "", item.get("name") or "", "，".join(state)))
            if item.get("preview_url"):
                print("  预览：%s%s" % (server, item.get("preview_url")))
        return 0
    if args.action == "submit":
        skin_dir = args.value
        if not skin_dir:
            print("请指定皮肤目录，例如：skin submit ./my-skin", file=sys.stderr)
            return 2
        data = upload_zip(server, "/api/skill/skin/submit", skin_dir)
        print("已提交 skin_id=%s，状态=%s" % (data.get("skin_id"), data.get("status")))
        preview_url = data.get("preview_url") or ""
        if preview_url:
            print("预览地址：%s%s" % (server, preview_url))
        print("请在浏览器打开预览地址查看效果，确认后再应用到首页。")
        return 0
    if args.action == "status":
        skin_id = args.skin_id or args.value
        if not skin_id:
            print("请用 --skin-id 指定皮肤 id", file=sys.stderr)
            return 2
        data = request(server, "/api/skill/skin/status", {"skin_id": skin_id})
        print(json.dumps(data, ensure_ascii=False, indent=2))
        return 0
    print("未知皮肤动作：%s" % args.action, file=sys.stderr)
    return 2


def cmd_docs(args):
    server = base_url()
    path = {
        "install": "/api/skill/docs/install",
        "skill": "/api/skill/docs/skill",
        "app": "/api/skill/docs/app",
        "skin": "/api/skill/docs/skin",
    }[args.which]
    data, _ = request(server, path, None, raw=True, method="GET")
    sys.stdout.write(data.decode("utf-8"))
    return 0


def main():
    parser = argparse.ArgumentParser(description="BrookFile Skill CLI")
    sub = parser.add_subparsers(dest="command")

    p = sub.add_parser("auth", help="发起授权")
    p.add_argument("--server", required=True)
    p.add_argument("--client-name", required=True, dest="client_name")
    p.add_argument("--no-wait", action="store_true", dest="no_wait")
    p.set_defaults(func=cmd_auth)

    p = sub.add_parser("status", help="查看授权状态")
    p.set_defaults(func=cmd_status)

    p = sub.add_parser("revoke", help="撤销授权")
    p.set_defaults(func=cmd_revoke)

    p = sub.add_parser("roots", help="列出授权目录")
    p.set_defaults(func=cmd_roots)

    p = sub.add_parser("list", help="列出目录")
    p.add_argument("path", nargs="?", default="/")
    p.add_argument("--json", action="store_true")
    p.set_defaults(func=cmd_list)

    p = sub.add_parser("read", help="读取文件")
    p.add_argument("path")
    p.add_argument("--output", "-o")
    p.set_defaults(func=cmd_read)

    p = sub.add_parser("write", help="写入文件")
    p.add_argument("path")
    p.add_argument("--file", "-f")
    p.set_defaults(func=cmd_write)

    p = sub.add_parser("mkdir", help="创建目录")
    p.add_argument("path")
    p.set_defaults(func=cmd_mkdir)

    p = sub.add_parser("rename", help="重命名")
    p.add_argument("path")
    p.add_argument("name")
    p.set_defaults(func=cmd_rename)

    p = sub.add_parser("move", help="移动")
    p.add_argument("path")
    p.add_argument("target")
    p.set_defaults(func=cmd_move)

    p = sub.add_parser("delete", help="删除")
    p.add_argument("paths", nargs="+")
    p.set_defaults(func=cmd_delete)

    p = sub.add_parser("search", help="搜索文件")
    p.add_argument("keyword")
    p.add_argument("--path")
    p.add_argument("--limit", type=int, default=50)
    p.set_defaults(func=cmd_search)

    p = sub.add_parser("memory", help="记忆")
    p.add_argument("action", choices=["list", "read", "write", "edit", "delete", "search"])
    p.add_argument("--title")
    p.add_argument("--tags")
    p.add_argument("--content", help=argparse.SUPPRESS)
    p.add_argument("--file", "-f")
    p.add_argument("--keyword")
    p.set_defaults(func=cmd_memory)

    p = sub.add_parser("notify", help="发送消息")
    p.add_argument("--title", required=True)
    p.add_argument("--body", default="")
    p.add_argument("--level", default="info", choices=["info", "warn", "error"])
    p.set_defaults(func=cmd_notify)

    p = sub.add_parser("app", help="应用")
    p.add_argument("action", choices=["list", "submit", "status", "update", "call", "source", "logs", "dev"])
    p.add_argument("value", nargs="?")
    p.add_argument("dir_path", nargs="?")
    p.add_argument("--app-id", dest="app_id")
    p.add_argument("--output", "-o")
    p.add_argument("--cursor")
    p.add_argument("--user", help="管理员查看指定用户的日志")
    p.add_argument("--level", choices=["debug", "warn", "error"], help="按日志级别筛选")
    p.add_argument("--source", help="按日志来源筛选，如 http、timer、background、lifecycle")
    p.add_argument("--json", action="store_true", dest="json_output")
    p.add_argument("--dev", action="store_true", help="上传后创建 dev 调试会话（默认休眠，可用 app dev start 启动）")
    p.add_argument("--method", help="应用函数名")
    p.add_argument("--body", help="调用参数的 JSON")
    p.add_argument("--body-file", dest="body_file", help="从文件读取调用参数的 JSON")
    p.add_argument("--file", dest="files", action="append", help="上传本地文件并以 base64 放入调用参数，格式 字段=路径，可重复")
    p.add_argument("--ttl", type=int, default=10, help="dev 会话无访问休眠时间（分钟）")
    p.set_defaults(func=cmd_app)

    p = sub.add_parser("skin", help="自定义皮肤")
    p.add_argument("action", choices=["list", "submit", "status"])
    p.add_argument("value", nargs="?")
    p.add_argument("--skin-id", dest="skin_id")
    p.add_argument("--json", action="store_true", dest="json_output")
    p.set_defaults(func=cmd_skin)

    p = sub.add_parser("tunnel", help="建立通道")
    p.add_argument("--app", required=True)
    p.add_argument("--name", required=True)
    p.add_argument("--type", required=True, choices=["http", "ws", "tcp"])
    p.add_argument("--upstream", "--target", dest="upstream", required=True)
    p.add_argument("--dev", action="store_true", help="注册为 dev 应用的通道")
    p.set_defaults(func=cmd_tunnel)

    p = sub.add_parser("docs", help="打印文档（app 为应用开发文档，skin 为皮肤开发文档）")
    p.add_argument("which", nargs="?", default="install", choices=["install", "skill", "app", "skin"],
                   help="install 安装说明 / skill Skill 说明 / app 应用开发文档 / skin 皮肤开发文档")
    p.set_defaults(func=cmd_docs)

    args = parser.parse_args()
    if not hasattr(args, "func"):
        parser.print_help()
        return 2

    if args.command == "app":
        value = args.value
        if args.action == "submit":
            if not value:
                print("请指定应用目录", file=sys.stderr)
                return 2
            args.dir = value
        elif args.action == "update":
            if args.dir_path:
                if args.app_id is None:
                    args.app_id = value
                args.dir = args.dir_path
            elif args.app_id and value:
                args.dir = value
            else:
                print("用法：app update <app_id> <应用目录>", file=sys.stderr)
                return 2
        if args.action in ("status", "source", "logs"):
            if args.app_id is None:
                args.app_id = value
            if not args.app_id:
                print("请指定 app_id", file=sys.stderr)
                return 2
        if args.action == "call":
            if args.app_id is None:
                args.app_id = value
            if args.method is None:
                args.method = args.dir_path
            if not args.app_id or not args.method:
                print("用法：app call <app_id> <method> [--body '<json>'] 或 app call --app-id <app_id> --method <method>", file=sys.stderr)
                return 2
    if args.command == "memory":
        if args.action in ("read", "write", "edit", "delete") and not args.title:
            print("请用 --title 指定记忆标题", file=sys.stderr)
            return 2
        if args.action in ("write", "edit"):
            if args.content is not None:
                print("memory %s 不再接受 --content；请先写入本地 UTF-8 文件，再用 --file 上传。" % args.action, file=sys.stderr)
                return 2
            if not args.file:
                print("memory %s 必须用 --file <本地 UTF-8 文件> 提供内容。" % args.action, file=sys.stderr)
                return 2
        if args.action == "search" and not args.keyword:
            print("请用 --keyword 指定搜索关键词", file=sys.stderr)
            return 2

    try:
        return args.func(args)
    except ApiError as exc:
        message = "%s%s" % (exc.code, (": " + exc.detail) if exc.detail else "")
        print("失败：%s" % message, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
