import { reactive } from 'vue'

export type PermissionLevel = 'readonly' | 'readwrite' | 'all'
export type AppForm = 'static' | 'tunnel'
export type RenderMode = 'fullscreen' | 'embedded'
export type AppStatus = 'pending' | 'active' | 'offline'
export type AppOrigin = 'builtin' | 'custom'

export interface AccessDir {
  path: string
  permission: PermissionLevel
}

export interface Connection {
  id: string
  clientName: string
  /** 有效期天数；null 表示永久 */
  expiresDays: number | null
  lastUsed: string
  status: 'active' | 'expired'
}

export interface DirNeed {
  key: string
  purpose: string
}

export interface AiApp {
  id: string
  name: string
  source: string
  form: AppForm
  renderMode: RenderMode
  status: AppStatus
  description: string
  dirNeeds: DirNeed[]
  bindings: { dirKey: string; path: string }[]
  channelOnline: boolean
  lastUsed: string
  accent: string
  version: string
  origin: AppOrigin
}

export interface Notice {
  id: string
  client: string
  title: string
  body: string
  time: string
  read: boolean
}

export interface Activity {
  id: string
  time: string
  client: string
  action: string
  path: string
  result: 'success' | 'denied'
  reason?: string
}

export interface RegisteredClient {
  id: string
  name: string
  registeredAt: string
}

export interface AppUpdate {
  id: string
  appId: string
  client: string
  summary: string
  time: string
  version: string
}

export interface UserAppPref {
  appId: string
  enabled: boolean
  order: number
}

export const connections: Connection[] = [
  {
    id: 'c1',
    clientName: '豆包工作',
    expiresDays: 30,
    lastUsed: '今天 10:32',
    status: 'active',
  },
  {
    id: 'c2',
    clientName: '阅读助手',
    expiresDays: null,
    lastUsed: '昨天 20:10',
    status: 'active',
  },
]

/** 用户级 AI 目录权限：对所有已授权连接统一生效 */
export const accessDirs: AccessDir[] = reactive([
  { path: '财务/', permission: 'readwrite' },
  { path: '笔记/', permission: 'readonly' },
  { path: '书架/摘录', permission: 'readonly' },
])

/** 用户级 AI 配置：记忆目录 */
export const aiAccess = reactive({
  memoryDir: '记忆/',
})

export const apps: AiApp[] = [
  {
    id: 'a1',
    version: '1.0.0',
    name: '记账小程序',
    source: '豆包工作',
    form: 'static',
    renderMode: 'embedded',
    status: 'pending',
    description: '按月汇总账单，读取记账目录中的记录',
    dirNeeds: [{ key: 'ledger', purpose: '记账数据' }],
    bindings: [],
    channelOnline: false,
    lastUsed: '—',
    accent: '#0ea5e9',
    origin: 'custom',
  },
  {
    id: 'a2',
    version: '0.9.0',
    name: '格式转换器',
    source: '豆包工作',
    form: 'static',
    renderMode: 'embedded',
    status: 'pending',
    description: '纯本地运行的文本格式转换，无需访问网盘文件',
    dirNeeds: [],
    bindings: [],
    channelOnline: false,
    lastUsed: '—',
    accent: '#8b5cf6',
    origin: 'custom',
  },
  {
    id: 'a3',
    version: '1.3.0',
    name: '月度看板',
    source: '豆包工作',
    form: 'static',
    renderMode: 'fullscreen',
    status: 'active',
    description: '把财务目录里的账单汇总成可视化看板',
    dirNeeds: [{ key: 'finance', purpose: '财务数据' }],
    bindings: [{ dirKey: 'finance', path: '财务/' }],
    channelOnline: false,
    lastUsed: '今天 10:32',
    accent: '#f59e0b',
    origin: 'custom',
  },
  {
    id: 'a4',
    version: '1.1.2',
    name: '本地报表',
    source: '豆包工作',
    form: 'tunnel',
    renderMode: 'fullscreen',
    status: 'active',
    description: '调用本机上的报表服务生成报表',
    dirNeeds: [{ key: 'report', purpose: '报表输出' }],
    bindings: [{ dirKey: 'report', path: '财务/报表/' }],
    channelOnline: false,
    lastUsed: '昨天 18:40',
    accent: '#10b981',
    origin: 'custom',
  },
  {
    id: 'a5',
    version: '1.0.1',
    name: '字数统计',
    source: '阅读助手',
    form: 'static',
    renderMode: 'embedded',
    status: 'active',
    description: '统计指定目录里文本的字数与段落数',
    dirNeeds: [],
    bindings: [],
    channelOnline: false,
    lastUsed: '11-25 09:12',
    accent: '#6366f1',
    origin: 'custom',
  },
  {
    id: 'a6',
    version: '2.0.0',
    name: '云笔记',
    source: '网盘内置',
    form: 'static',
    renderMode: 'embedded',
    status: 'active',
    description: '笔记本、Markdown 编辑与附件管理',
    dirNeeds: [{ key: 'notes', purpose: '笔记数据' }],
    bindings: [{ dirKey: 'notes', path: '笔记/' }],
    channelOnline: false,
    lastUsed: '今天 09:40',
    accent: '#0ea5e9',
    origin: 'builtin',
  },
]

const noticeTitles = [
  '月账单已写入 财务/2026/', '读书摘录已整理完成', '月度汇总已生成',
  '格式转换任务已完成', '文章要点已写入 笔记/摘要/', '本周支出统计已更新',
  '图片已按日期归档', '会议纪要已整理', '账单分类已修正', '引用段落已汇总',
  '文件重命名已完成', '旧稿备份已写入 书架/备份/', '待办清单已同步',
  '读书笔记已补充', '费用明细已导出', '目录结构已整理', '年度汇总已生成',
  '重复文件已标记', '扫描件已转文字', '周报草稿已写入', '标签索引已更新',
  '归档文件已校验', '链接清单已整理',
]

export const notices: Notice[] = [
  {
    id: 'n1',
    client: '豆包工作',
    title: '记账小程序已发布，可以打开了',
    body: '在「轻应用」里确认上架后即可使用。',
    time: '10:32',
    read: false,
  },
  ...noticeTitles.map((title, i) => ({
    id: `n${i + 2}`,
    client: i % 3 === 0 ? '阅读助手' : '豆包工作',
    title,
    body: `处理结果已写入对应目录，共 ${3 + (i % 9)} 项。`,
    time: i < 6 ? `0${9 - i}:${String(12 + i * 7).padStart(2, '0')}` : i < 10 ? `昨天 ${String(20 - i).padStart(2, '0')}:${String(10 + i * 3).padStart(2, '0')}` : `11-${String(28 - (i - 10)).padStart(2, '0')} ${String(9 + i % 8).padStart(2, '0')}:${String(5 + i * 2).padStart(2, '0')}`,
    read: i % 4 === 0,
  })),
]

export const appUpdates: AppUpdate[] = [
  {
    id: 'u1',
    appId: 'a3',
    client: '豆包工作',
    summary: '增加按分类筛选的图表，并修正汇总金额的计算',
    time: '今天 11:05',
    version: '1.4.0',
  },
]

const activityActions: Activity['action'][] = ['upload', 'list', 'notify', 'delete', 'submitApp', 'download', 'rename']

export const activities: Activity[] = [
  { id: 'l1', time: '10:32:11', client: '豆包工作', action: 'upload', path: '财务/2026/账单.csv', result: 'success' },
  { id: 'l2', time: '10:30:04', client: '豆包工作', action: 'list', path: '财务/2026/', result: 'success' },
  { id: 'l3', time: '09:15:22', client: '豆包工作', action: 'notify', path: '—', result: 'success' },
  { id: 'l4', time: '09:02:18', client: '阅读助手', action: 'delete', path: '书架/旧稿.md', result: 'denied', reason: 'readonly' },
  { id: 'l5', time: '昨天 18:40:09', client: '豆包工作', action: 'submitApp', path: '月度看板', result: 'success' },
  ...Array.from({ length: 22 }, (_, i) => ({
    id: `l${i + 6}`,
    time: i < 8 ? `${String(8 + i).padStart(2, '0')}:${String((i * 13) % 60).padStart(2, '0')}:${String((i * 7) % 60).padStart(2, '0')}`
      : i < 14 ? `昨天 ${String(21 - i).padStart(2, '0')}:${String((i * 11) % 60).padStart(2, '0')}:${String((i * 5) % 60).padStart(2, '0')}`
      : `11-${String(28 - (i - 14)).padStart(2, '0')} ${String(8 + i % 10).padStart(2, '0')}:${String((i * 9) % 60).padStart(2, '0')}:00`,
    client: i % 3 === 0 ? '阅读助手' : '豆包工作',
    action: activityActions[i % activityActions.length] ?? 'list',
    path: i % 4 === 0 ? '笔记/摘要/' : i % 4 === 1 ? '财务/2026/' : i % 4 === 2 ? '—' : '书架/摘录/',
    result: i % 7 === 3 ? 'denied' as const : 'success' as const,
    reason: i % 7 === 3 ? 'readonly' : undefined,
  })),
]

export const userAppPrefs: UserAppPref[] = [
  { appId: 'a3', enabled: true, order: 0 },
  { appId: 'a5', enabled: true, order: 1 },
  { appId: 'a4', enabled: false, order: 2 },
]

export const registeredClients: RegisteredClient[] = [
  { id: 'r1', name: '豆包工作', registeredAt: '2026-11-20' },
  { id: 'r2', name: '阅读助手', registeredAt: '2026-11-26' },
]

export const permissionOptions: PermissionLevel[] = ['readonly', 'readwrite', 'all']

export const aiSettings = reactive({
  noticeRetentionDays: 30,
  activityRetentionDays: 30,
})
