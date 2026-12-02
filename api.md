# API 文档

## 接口概述

> AI 授权与轻应用管理、运行时、Skill CLI 分别见 [AI 开放接口](api/ai_open.md)、[轻应用运行时接口](api/apps.md)、[Skill CLI 接口](api/skill.md)。

本项目提供以下核心接口：
1. **系统信息接口**：POST /api/system/info
2. **初始化接口**：POST /api/system/init
3. **文件夹浏览接口**：POST /api/system/browse
4. **登录接口**：POST /api/auth/login
5. **退出登录接口**：POST /api/auth/logout
6. **文件浏览接口**：POST /api/file/browse
7. **文件下载接口**：POST /api/file/download
8. **创建文件夹接口**：POST /api/file/create_folder
9. **删除文件接口**：POST /api/file/delete
10. **文件移动接口**：POST /api/file/move
11. **批量删除接口**：POST /api/file/batch_delete
12. **上传开始接口**：POST /api/file/upload_start
13. **上传分块接口**：POST /api/file/upload_chunk
14. **上传完成接口**：POST /api/file/upload_complete
15. **取消上传接口**：POST /api/file/upload_cancel
16. **下载文件夹接口**：POST /api/file/download_folder
17. **获取用户列表接口**：POST /api/user/list
18. **获取用户接口**：POST /api/user/get
19. **创建用户接口**：POST /api/user/create
20. **更新用户接口**：POST /api/user/update
21. **删除用户接口**：POST /api/user/delete
22. **上传头像接口**：POST /api/user/upload_avatar
23. **获取头像接口**：POST /api/user/get_avatar
24. **删除头像接口**：POST /api/user/delete_avatar
25. **修改密码接口**：POST /api/user/change_password
26. **获取备份规则列表接口**：POST /api/backup/list
27. **获取备份规则详情接口**：POST /api/backup/get
28. **创建备份规则接口**：POST /api/backup/create
29. **更新备份规则接口**：POST /api/backup/update
30. **删除备份规则接口**：POST /api/backup/delete
31. **立即开始备份接口**：POST /api/backup/start
32. **取消备份任务接口**：POST /api/backup/cancel
33. **获取任务进度接口**：POST /api/backup/progress
34. **获取历史备份日志接口**：POST /api/backup/logs
35. **获取分享信息接口**：POST /api/share/info
36. **获取下载令牌接口**：POST /api/share/get_download_token
37. **下载分享文件接口**：GET /api/share/file/{code}
38. **创建分享接口**：POST /api/share/create
39. **查询文件分享接口**：POST /api/share/get_by_path
40. **分享列表接口**：POST /api/share/list
41. **删除分享接口**：POST /api/share/delete
42. **检查恢复目标接口**：POST /api/restore/check
43. **启动恢复接口**：POST /api/restore/start
44. **恢复进度接口**：POST /api/restore/progress
45. **取消恢复接口**：POST /api/restore/cancel
46. **重试文件接口**：POST /api/restore/retry_file
47. **WebDAV配置列表接口**：POST /api/webdav/list
48. **创建WebDAV配置接口**：POST /api/webdav/create
49. **更新WebDAV配置接口**：POST /api/webdav/update
50. **删除WebDAV配置接口**：POST /api/webdav/delete
51. **回收站列表接口**：POST /api/recycle/list
52. **恢复回收站项目接口**：POST /api/recycle/restore
53. **批量恢复回收站项目接口**：POST /api/recycle/batch_restore
54. **删除回收站项目接口**：POST /api/recycle/delete
55. **批量删除回收站项目接口**：POST /api/recycle/batch_delete
56. **清空回收站接口**：POST /api/recycle/empty

## 系统全局错误编码

以下错误编码为系统通用错误编码，可在多个接口中使用：

| 错误编码 | 说明 |
|---------|------|
| `NOT_LOGGED_IN` | 用户未登录，无法执行需要登录的操作 |
| `INTERNAL_ERROR` | 内部错误，服务器处理请求时发生异常 |
| `SYSTEM_NOT_INITIALIZED` | 系统未初始化，无法执行需要初始化的操作 |

## 接口详情

接口详情按模块分类，请参阅以下文档：
- [系统模块接口](api/system.md)
- [认证模块接口](api/auth.md)
- [文件模块接口](api/file.md)
- [用户模块接口](api/user.md)
- [备份模块接口](api/backup.md)
- [分享模块接口](api/share.md)
- [恢复模块接口](api/restore.md)
- [WebDAV模块接口](api/webdav.md)
- [回收站模块接口](api/recycle.md)
- [AI 开放接口](api/ai_open.md)
- [轻应用运行时接口](api/apps.md)
- [Skill CLI 接口](api/skill.md)
