# BrookFile Skill 安装文档

本文件由网盘提供，供 AI 客户端直接读取并安装「网盘 Skill」。

## 一、环境与依赖

- Python 3.8 及以上
- 依赖：`websockets`（仅通道 / 内网穿透功能需要）
- 同目录文件：`SKILL.md`（Skill 说明）、`cli.py`（命令行脚本）

## 二、安装步骤

1. 在当前工作目录下载 `SKILL.md`、`cli.py`，与本文档放在同一个目录。
2. 安装依赖：`pip install websockets`
3. 在 `SKILL.md` 中登记 Skill，把 `cli.py` 作为唯一入口脚本。
4. 在当前工作目录运行 `python3 cli.py auth --server <网盘地址> --client-name <客户端名称>`，把输出中的授权地址交给用户，让用户在浏览器里同意授权。
5. 浏览器提示授权完成后，运行 `python3 cli.py status` 确认连接可用。

授权成功后凭证写入当前工作目录的 `./.brookfile/skill.json`，不会写入 `~/.brookfile`。后续命令必须在同一工作目录执行，否则读不到凭证。

CLI 脚本功能更新后，任意命令会输出重新下载 `cli.py` 的提示；按提示用最新文件覆盖当前脚本即可，不需要重新授权。

## 三、文件地址

本文件位于 `/ai/skill`，以下地址相对于本文件：

- Skill 说明：`./SKILL.md`
- 命令行脚本：`./cli.py`

AI 客户端应以当前文档地址为基准解析上述相对地址，直接读取文件内容；不需要浏览器页面，也不需要下载按钮。
