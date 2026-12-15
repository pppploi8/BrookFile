# BrookFile Frontend

BrookFile 的宿主前端，以及内置轻应用的独立 SPA 源码。

- `src/`：宿主页面、文件管理、AI 接入、轻应用列表/管理/运行器/调试预览
- `apps/notes`、`apps/passwords`、`apps/ebooks`、`apps/schedule`、`apps/downloads`：五个内置轻应用的独立 SPA
- `apps/shared`：内置应用共用的启动壳

## 常用命令

```bash
npm install
npm run check       # vue-tsc 类型检查
npm run dev         # 开发服务器，0.0.0.0:8080，/api 代理到 localhost:3000
npm run build       # 类型检查 + 宿主生产构建
npm run build:apps  # 构建五个内置应用到 backend/builtin-apps/*/site
```

`backend/builtin-apps/*/site` 是生成物，已被 git 忽略。新克隆仓库后先执行一次 `npm run build:apps`，再编译后端。

完整项目说明、部署方式和 AI 轻应用开发流程见根目录 [README](../README.md)。
