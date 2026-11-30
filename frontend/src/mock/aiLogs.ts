import { reactive } from 'vue'

export type LogLevel = 'info' | 'warn' | 'error'
export type LogSource = 'http' | 'timer' | 'background' | 'lifecycle'

export interface AppLogDetail {
  request?: string
  response?: string
  stack?: string
}

export interface AppLog {
  id: string
  time: string
  app: string
  source: LogSource
  sourceName: string
  level: LogLevel
  message: string
  duration: number
  detail?: AppLogDetail
}

const seeded: AppLog[] = [
  {
    id: 'g0a',
    time: '16:31:20',
    app: '月度看板',
    source: 'timer',
    sourceName: 'check',
    level: 'warn',
    message: '上游接口响应 3.8s，本轮降级使用缓存数据',
    duration: 3820,
    detail: {
      request: 'GET https://api.example.com/bills?month=11',
      response: '{ "cached": true, "items": 18 }',
    },
  },
  {
    id: 'g0b',
    time: '16:30:05',
    app: '格式转换器',
    source: 'http',
    sourceName: 'convert',
    level: 'error',
    message: '转换失败：不支持的源格式 .wps',
    duration: 16,
    detail: {
      request: '{ "from": "wps", "to": "docx" }',
      response: '{ "fail_code": "UNSUPPORTED_FORMAT" }',
      stack:
        'Error: unsupported source format\n    at convert (scripts/main.js:66:11)\n    at handle (scripts/main.js:18:20)',
    },
  },
  {
    id: 'g1',
    time: '16:28:41',
    app: '云笔记',
    source: 'timer',
    sourceName: 'check',
    level: 'info',
    message: '扫描 3 个笔记本，索引 12 篇变更',
    duration: 860,
    detail: {
      request: '{ "cursor": "2026-11-29T08:00:00Z" }',
      response: '{ "indexed": 12, "skipped": 204, "failed": 0 }',
    },
  },
  {
    id: 'g2',
    time: '16:27:12',
    app: '月度看板',
    source: 'http',
    sourceName: 'list',
    level: 'info',
    message: '返回 18 条记录，命中 财务/2026/',
    duration: 42,
    detail: {
      request: '{ "dir": "财务/2026/", "limit": 20 }',
      response: '{ "items": 18, "next": null }',
    },
  },
  {
    id: 'g3',
    time: '16:25:03',
    app: '云笔记',
    source: 'http',
    sourceName: 'save',
    level: 'info',
    message: '写入 笔记/设计.md（4.2 KB），sha256 已更新',
    duration: 35,
    detail: {
      request: '{ "path": "笔记/设计.md", "bytes": 4301 }',
      response: '{ "ok": true, "revision": 118 }',
    },
  },
  {
    id: 'g4',
    time: '16:21:55',
    app: '月度看板',
    source: 'timer',
    sourceName: 'check',
    level: 'warn',
    message: '上游接口 429，退避 2s 后重试成功',
    duration: 2110,
    detail: {
      request: 'GET https://api.example.com/bills?month=11',
      response: 'HTTP 429 → retry 1 → HTTP 200',
    },
  },
  {
    id: 'g5',
    time: '16:18:30',
    app: '云笔记',
    source: 'background',
    sourceName: 'runtime',
    level: 'error',
    message: '后台脚本异常退出，已自动重启（第 3 次）',
    duration: 0,
    detail: {
      stack:
        'TypeError: Cannot read properties of undefined (reading "doc")\n    at handleMessage (scripts/background.js:84:21)\n    at dispatch (runtime.js:1:1)',
      response: '{ "restart": 3, "within": "10m" }',
    },
  },
  {
    id: 'g6',
    time: '16:18:29',
    app: '云笔记',
    source: 'background',
    sourceName: 'ws',
    level: 'info',
    message: '通道 doc-8f21 连接关闭：code=1006',
    duration: 0,
  },
  {
    id: 'g7',
    time: '16:12:08',
    app: '记账小程序',
    source: 'http',
    sourceName: 'unlock',
    level: 'info',
    message: '写入 2 条流水，余额已重算',
    duration: 120,
  },
  {
    id: 'g8',
    time: '16:05:44',
    app: '云笔记',
    source: 'lifecycle',
    sourceName: 'onEnable',
    level: 'info',
    message: '索引库就绪，schema 版本 3',
    duration: 300,
  },
  {
    id: 'g9',
    time: '15:58:20',
    app: '月度看板',
    source: 'http',
    sourceName: 'export',
    level: 'error',
    message: '导出失败：APP_NO_DATA_DIR',
    duration: 12,
    detail: {
      request: '{ "format": "csv", "dir": "" }',
      response: '{ "fail_code": "APP_NO_DATA_DIR" }',
      stack:
        'Error: data directory is not bound\n    at exportCsv (scripts/main.js:52:11)\n    at handle (scripts/main.js:18:20)',
    },
  },
  {
    id: 'g10',
    time: '15:52:10',
    app: '字数统计',
    source: 'http',
    sourceName: 'count',
    level: 'info',
    message: '统计 12 个文件，共 38,420 字',
    duration: 95,
    detail: {
      request: '{ "dir": "草稿/" }',
      response: '{ "files": 12, "chars": 38420 }',
    },
  },
]

const apps = ['云笔记', '月度看板', '字数统计', '记账小程序', '格式转换器', '本地报表']
const messages: Array<[LogLevel, LogSource, string, string]> = [
  ['info', 'http', 'list', '列出 目录/，返回 6 项'],
  ['info', 'http', 'save', '写入 笔记/随手记.md，未触发索引重建'],
  ['info', 'timer', 'check', '本轮无变更，跳过索引'],
  ['warn', 'timer', 'check', '响应时间 3.4s，接近超时阈值'],
  ['error', 'http', 'upload', '上传被拒绝：目录权限为仅查看'],
  ['info', 'background', 'ws', '通道 doc-1c02 建立，peer=4'],
  ['info', 'lifecycle', 'onDisable', '已清理临时缓存，保留快照'],
  ['warn', 'background', 'ws', '慢消费者断开：待发 1.8 MB'],
]

export const logs = reactive<AppLog[]>([
  ...seeded,
  ...Array.from({ length: 26 }, (_, i) => {
    const [level, source, sourceName, message] = messages[i % messages.length]!
    const total = 15 * 60 + 48 - i * 2
    const hour = Math.floor(total / 60)
    const minute = total % 60
    const entries = i < 12
      ? `${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}:${String((i * 7) % 60).padStart(2, '0')}`
      : `11-${String(28 - (i % 3)).padStart(2, '0')} ${String(9 + (i % 9)).padStart(2, '0')}:${String(minute).padStart(2, '0')}:00`
    return {
      id: `g${i + 11}`,
      time: entries,
      app: apps[i % apps.length]!,
      source,
      sourceName,
      level,
      message,
      duration: level === 'error' ? 8 + (i % 20) : 20 + ((i * 37) % 600),
    }
  }),
])

/** 数据按时间倒序，第一条即最近一条。 */
export function lastLogOf(appName: string): AppLog | undefined {
  return logs.find(l => l.app === appName)
}

export function clearLogsOf(appName: string): void {
  for (let i = logs.length - 1; i >= 0; i -= 1) {
    if (logs[i]!.app === appName) logs.splice(i, 1)
  }
}
