import { reactive } from 'vue'
import { request, requestRaw } from './system'

export type PermissionLevel = 'readonly' | 'readwrite' | 'all'
export type AppForm = 'static' | 'tunnel'
export type RenderMode = 'fullscreen' | 'embedded'
export type AppStatus = 'pending' | 'active' | 'offline' | 'dev'
export type AppOrigin = 'builtin' | 'custom'
export type LogLevel = 'debug' | 'warn' | 'error'
export type LogSource = 'http' | 'timer' | 'background' | 'lifecycle'

export interface AccessDir {
  path: string
  permission: PermissionLevel
}

export class AccessSaveError extends Error {
  readonly code: string
  readonly field?: string
  readonly path?: string
  constructor(code: string, field?: string, path?: string) {
    super(code)
    this.name = 'AccessSaveError'
    this.code = code
    this.field = field
    this.path = path
  }
}

export interface Connection {
  id: string
  clientName: string
  expiresDays: number | null
  lastUsed: string
  status: 'active' | 'expired'
}

export interface DirNeed {
  key: string
  purpose: string
  required: boolean
}

export interface ProgramNeed {
  key: string
  purpose: string
  command: string
  required: boolean
  path: string
  detected: string
}

export interface ProgramBinding {
  programKey: string
  path: string
}

export interface AppPermissions {
  notify: boolean
  udp: boolean
  process: boolean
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
  programNeeds?: ProgramNeed[]
  permissions?: AppPermissions
  pendingPermissions?: AppPermissions | null
  devPermissions?: AppPermissions | null
  bindings: { dirKey: string; path: string }[]
  dirReady?: boolean
  programReady?: boolean
  settingsReady?: boolean
  channelOnline: boolean
  lastUsed: string
  accent: string
  iconUrl?: string | null
  pendingIconUrl?: string | null
  version: string
  origin: AppOrigin
  enabled: boolean
  updatePending?: boolean
  lastLogLevel?: LogLevel | ''
  devActive?: boolean
  devRunning?: boolean
  devAvailable?: boolean
  devTarget?: string | null
  devName?: string | null
  devRenderMode?: RenderMode | null
  devLastAccess?: string | null
  devTtlMinutes?: number | null
  devPreviewUrl?: string | null
}

export interface Notice {
  id: string
  client: string
  title: string
  body: string
  time: string
  read: boolean
  link?: string | null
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

export interface RunnerInfo {
  id: string
  name: string
  form: AppForm
  renderMode: RenderMode
  version: string
  pageUrl: string | null
  entryUrl: string | null
  tunnelReady: boolean
  enabled: boolean
}

/** 应用与偏好是全局共享状态：首页菜单、应用列表、运行器都读同一份。 */
export const appsState = reactive<AiApp[]>([])
export const prefsState = reactive<UserAppPref[]>([])
export const connectionsState = reactive<Connection[]>([])
export const accessState = reactive<{ dirs: AccessDir[]; memoryDir: string }>({ dirs: [], memoryDir: '' })
export const noticesState = reactive<Notice[]>([])
export const aiSettings = reactive({ noticeRetentionDays: 30, activityRetentionDays: 30 })

export async function listConnections(): Promise<Connection[]> {
  const res = await request<{ success: boolean; data: { items: Connection[] } }>({
    url: '/ai/connections/list',
    method: 'POST',
    data: {},
  })
  connectionsState.splice(0, connectionsState.length, ...res.data.items)
  return res.data.items
}

export async function updateConnection(id: string, expiresDays: number | null): Promise<void> {
  await request({ url: '/ai/connections/update', method: 'POST', data: { id, expires_days: expiresDays ?? 0 } })
}

export async function deleteConnection(id: string): Promise<void> {
  await request({ url: '/ai/connections/delete', method: 'POST', data: { id } })
}

export async function getAccess(): Promise<{ dirs: AccessDir[]; memoryDir: string }> {
  const res = await request<{ success: boolean; data: { dirs: AccessDir[]; memoryDir: string | null } }>({
    url: '/ai/access/get',
    method: 'POST',
    data: {},
  })
  accessState.dirs.splice(0, accessState.dirs.length, ...res.data.dirs)
  accessState.memoryDir = res.data.memoryDir ?? ''
  return { dirs: res.data.dirs, memoryDir: accessState.memoryDir }
}

export async function saveAccess(dirs: AccessDir[], memoryDir: string): Promise<void> {
  const res = await request<{ success: boolean; fail_code?: string; field?: string; path?: string }>({
    url: '/ai/access/save',
    method: 'POST',
    data: { dirs: dirs.map(d => ({ path: d.path, permission: d.permission })), memory_dir: memoryDir || null },
    rawResponse: true,
    skipErrorMessage: true,
  })
  if (!res.success) {
    throw new AccessSaveError(res.fail_code || 'UNKNOWN_ERROR', res.field, res.path)
  }
  accessState.dirs.splice(0, accessState.dirs.length, ...dirs.map(d => ({ ...d })))
  accessState.memoryDir = memoryDir
}

export async function getDeviceInfo(code: string): Promise<{ clientName: string; expiresIn: number }> {
  const res = await request<{ success: boolean; data: { clientName: string; expiresIn: number } }>({
    url: '/ai/device/info',
    method: 'POST',
    data: { code },
  })
  return res.data
}

export async function authorizeDevice(code: string, clientName: string, validityDays: number): Promise<void> {
  await request({
    url: '/ai/device/authorize',
    method: 'POST',
    data: {
      code,
      client_name: clientName,
      validity_days: validityDays,
    },
  })
}

export async function rejectDevice(code: string): Promise<void> {
  await request({ url: '/ai/device/authorize_reject', method: 'POST', data: { code } })
}

export async function listApps(): Promise<AiApp[]> {
  const res = await request<{ success: boolean; data: { items: AiApp[]; prefs: UserAppPref[] } }>({
    url: '/ai/apps/list',
    method: 'POST',
    data: {},
  })
  appsState.splice(0, appsState.length, ...res.data.items)
  prefsState.splice(0, prefsState.length, ...res.data.prefs)
  let nextOrder = prefsState.length
    ? Math.max(...prefsState.map(pref => pref.order)) + 10
    : 0
  for (const app of res.data.items) {
    if (!prefsState.some(p => p.appId === app.id)) {
      // 未启用的新应用也占用固定排序位，避免启用后从中间跳到末尾。
      prefsState.push({ appId: app.id, enabled: app.enabled, order: nextOrder })
      nextOrder += 10
    }
  }
  return res.data.items
}

export async function setAppEnabled(id: string, enabled: boolean): Promise<void> {
  await request({ url: '/ai/apps/enable', method: 'POST', data: { id, enabled } })
  const pref = prefsState.find(p => p.appId === id)
  if (pref) pref.enabled = enabled
  const app = appsState.find(a => a.id === id)
  if (app) app.enabled = enabled
}

export async function saveAppOrder(items: string[]): Promise<void> {
  await request({ url: '/ai/apps/order', method: 'POST', data: { items } })
  items.forEach((appId, index) => {
    const pref = prefsState.find(p => p.appId === appId)
    if (pref) pref.order = index
  })
}

export type LauncherPlatform = 'pc' | 'mobile'

export async function getLauncherLayout(platform: LauncherPlatform = 'pc'): Promise<string> {
  const res = await request<{ success: boolean; data: { layout: string } }>({
    url: '/ai/launcher/get',
    method: 'POST',
    data: { platform },
  })
  return res.data.layout || ''
}

export async function saveLauncherLayout(platform: LauncherPlatform, layout: string): Promise<void> {
  await request({ url: '/ai/launcher/save', method: 'POST', data: { platform, layout } })
}

export interface LauncherWidget {
  id: string
  appId: string
  widgetId: string
  name: string
  description: string
  appName: string
  iconUrl?: string
  entryUrl: string
  settingsUrl?: string | null
  width: number
  height: number
  minWidth: number
  minHeight: number
  maxWidth: number
  maxHeight: number
  actions: string[]
}

export async function getLauncherWidgets(): Promise<LauncherWidget[]> {
  const res = await request<{ success: boolean; data: { items: LauncherWidget[] } }>({
    url: '/ai/launcher/widgets/list',
    method: 'POST',
    data: {},
  })
  return res.data.items || []
}

export interface LauncherBackgroundState {
  image: string
  images: string[]
}

export async function getLauncherBackground(): Promise<LauncherBackgroundState> {
  const res = await request<{ success: boolean; data: { image: string; images: string[] } }>({
    url: '/ai/launcher/background/get',
    method: 'POST',
    data: {},
  })
  return {
    image: res.data.image || '',
    images: res.data.images || [],
  }
}

export async function uploadLauncherBackground(image: string): Promise<string[]> {
  const res = await request<{ success: boolean; data: { images: string[] } }>({
    url: '/ai/launcher/background/upload',
    method: 'POST',
    data: { image },
  })
  return res.data.images || []
}

export async function deleteLauncherBackground(image: string): Promise<LauncherBackgroundState> {
  const res = await request<{ success: boolean; data: { image: string; images: string[] } }>({
    url: '/ai/launcher/background/delete',
    method: 'POST',
    data: { image },
  })
  return {
    image: res.data.image || '',
    images: res.data.images || [],
  }
}

export async function saveLauncherBackground(image: string): Promise<void> {
  await request({ url: '/ai/launcher/background/save', method: 'POST', data: { image } })
}

export type DesktopOpenMode = 'double' | 'single'
export type DesktopAppearance = 'windows' | 'mac'

export interface LauncherSettings {
  openMode: DesktopOpenMode
  appearance: DesktopAppearance
}

export async function getLauncherSettings(): Promise<LauncherSettings> {
  const res = await request<{ success: boolean; data: LauncherSettings }>({
    url: '/ai/launcher/settings/get',
    method: 'POST',
    data: {},
  })
  return {
    openMode: res.data.openMode === 'double' ? 'double' : 'single',
    appearance: res.data.appearance === 'mac' ? 'mac' : 'windows',
  }
}

export async function saveLauncherSettings(settings: LauncherSettings): Promise<void> {
  await request({
    url: '/ai/launcher/settings/save',
    method: 'POST',
    data: { open_mode: settings.openMode, appearance: settings.appearance },
  })
}

export interface LauncherIconState {
  icons: string[]
  overrides: Record<string, string>
}

export async function getLauncherIcons(): Promise<LauncherIconState> {
  const res = await request<{ success: boolean; data: LauncherIconState }>({
    url: '/ai/launcher/icons/get',
    method: 'POST',
    data: {},
  })
  return {
    icons: res.data.icons || [],
    overrides: res.data.overrides || {},
  }
}

export async function uploadLauncherIcon(icon: string): Promise<string[]> {
  const res = await request<{ success: boolean; data: { icons: string[] } }>({
    url: '/ai/launcher/icons/upload',
    method: 'POST',
    data: { icon },
  })
  return res.data.icons || []
}

export async function deleteLauncherIcon(icon: string): Promise<LauncherIconState> {
  const res = await request<{ success: boolean; data: LauncherIconState }>({
    url: '/ai/launcher/icons/delete',
    method: 'POST',
    data: { icon },
  })
  return {
    icons: res.data.icons || [],
    overrides: res.data.overrides || {},
  }
}

export async function saveLauncherIcon(appKey: string, icon: string): Promise<void> {
  await request({ url: '/ai/launcher/icons/save', method: 'POST', data: { app_key: appKey, icon } })
}

export interface AppSettings {
  appId: string
  name: string
  description: string
  dirs: DirNeed[]
  programs: ProgramNeed[]
  bindings: { dirKey: string; path: string }[]
  root?: string | null
}

export async function getBindings(id: string): Promise<AppSettings> {
  const res = await request<{ success: boolean; data: AppSettings }>({
    url: '/ai/apps/bindings/get',
    method: 'POST',
    data: { id },
  })
  return res.data
}

export async function saveBindings(
  id: string,
  bindings: { dirKey: string; path: string }[],
  programs: ProgramBinding[] = [],
): Promise<void> {
  await request({
    url: '/ai/apps/bindings/save',
    method: 'POST',
    data: {
      id,
      bindings: bindings.map(b => ({ dir_key: b.dirKey, path: b.path })),
      programs: programs.map(p => ({ program_key: p.programKey, path: p.path })),
    },
  })
  const app = appsState.find(a => a.id === id)
  if (app) {
    app.bindings = bindings.map(b => ({ ...b }))
    const dirsReady = app.dirNeeds
      .filter(need => need.required !== false)
      .every(need => bindings.some(binding => binding.dirKey === need.key && binding.path.trim().length > 0))
    app.dirReady = dirsReady
    app.settingsReady = dirsReady
  }
}

export async function getRunnerInfo(id: string): Promise<RunnerInfo> {
  const res = await request<{ success: boolean; data: RunnerInfo }>({
    url: '/ai/apps/runner_info',
    method: 'POST',
    data: { id },
  })
  return res.data
}

export interface AdminApp {
  id: string
  name: string
  description: string
  version: string
  form: AppForm
  renderMode: RenderMode
  status: AppStatus
  updatePending: boolean
  pendingVersion?: string | null
  pendingSummary?: string | null
  pendingTime?: string | null
  builtin: boolean
  source: string
  clientName?: string | null
  submittedAt: string
  dirs: DirNeed[]
  permissions: AppPermissions
  pendingPermissions?: AppPermissions | null
  devPermissions?: AppPermissions | null
  accent: string
  iconUrl?: string | null
  pendingIconUrl?: string | null
  channelOnline: boolean
  devActive?: boolean
  devRunning?: boolean
  devAvailable?: boolean
  devTarget?: string | null
  devName?: string | null
  devRenderMode?: RenderMode | null
  devLastAccess?: string | null
  devTtlMinutes?: number | null
  devPreviewUrl?: string | null
}

export async function listAdminApps(): Promise<AdminApp[]> {
  const res = await request<{ success: boolean; data: { items: AdminApp[] } }>({
    url: '/ai/admin/apps/list',
    method: 'POST',
    data: {},
  })
  return res.data.items
}

export async function publishApp(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/publish', method: 'POST', data: { id } })
}

export async function uploadAppIcon(id: string, payload: { svg?: string; image?: string }): Promise<{ iconUrl: string }> {
  const res = await request<{ success: boolean; data: { iconUrl: string } }>({
    url: '/ai/admin/apps/icon',
    method: 'POST',
    data: { id, ...payload },
  })
  return res.data
}

export async function unpublishApp(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/unpublish', method: 'POST', data: { id } })
}

export async function deleteApp(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/delete', method: 'POST', data: { id } })
}

export async function acceptAppUpdate(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/accept_update', method: 'POST', data: { id } })
}

export async function rejectAppUpdate(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/reject_update', method: 'POST', data: { id } })
}

export async function startDevApp(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/dev_open', method: 'POST', data: { id } })
}

export async function closeDevApp(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/dev_close', method: 'POST', data: { id } })
}

export async function deleteDevApp(id: string): Promise<void> {
  await request({ url: '/ai/admin/apps/dev_destroy', method: 'POST', data: { id } })
}

export async function importAppPackage(file: File): Promise<{ id: string; name: string }> {
  const form = new FormData()
  form.append('package', file)
  const res = await requestRaw({ url: '/ai/admin/apps/import', formData: form })
  const body = await res.json() as { success: boolean; data?: { id: string; name: string }; errors?: string[] }
  if (!body.success) {
    const err = new Error((body.errors && body.errors[0]) || 'IMPORT_FAILED')
    ;(err as any).errors = body.errors
    throw err
  }
  return body.data as { id: string; name: string }
}

export async function exportAppPackage(id?: string): Promise<Blob> {
  const res = await requestRaw({ url: '/ai/admin/apps/export', data: id ? { id } : {} })
  return res.blob()
}

export interface BackupArchiveApp {
  id: string
  name: string
  version: string
  builtin: boolean
  exists: boolean
}

export interface BackupArchiveInfo {
  file: string
  apps: BackupArchiveApp[]
}

export async function backupAllApps(dir: string): Promise<{ file: string; count: number; size: number }> {
  const res = await request<{ success: boolean; data: { file: string; count: number; size: number } }>({
    url: '/ai/admin/apps/backup_all',
    method: 'POST',
    data: { dir },
  })
  return res.data
}

export async function inspectAppBackup(path: string): Promise<BackupArchiveInfo> {
  const res = await request<{ success: boolean; data: BackupArchiveInfo }>({
    url: '/ai/admin/apps/backup_inspect',
    method: 'POST',
    data: { path },
  })
  return res.data
}

export async function restoreAppArchive(path: string, ids: string[], overwrite = true): Promise<{ restored: { id: string }[]; pending: string[] }> {
  const res = await request<{ success: boolean; data: { restored: { id: string }[]; pending: string[] } }>({
    url: '/ai/admin/apps/restore',
    method: 'POST',
    data: { path, ids, overwrite },
  })
  return res.data
}

export interface LogQuery {
  id: string
  page?: number
  page_size?: number
  level?: string
  source?: string
  keyword?: string
}

export async function listAppLogs(query: LogQuery): Promise<{ items: AppLog[]; total: number }> {
  const res = await request<{ success: boolean; data: { items: AppLog[]; total: number } }>({
    url: '/ai/logs/list',
    method: 'POST',
    data: {
      id: query.id,
      page: query.page ?? 1,
      page_size: query.page_size ?? 100,
      level: query.level ?? '',
      source: query.source ?? '',
      keyword: query.keyword ?? '',
    },
  })
  return res.data
}

export async function clearAppLogs(id: string): Promise<void> {
  await request({ url: '/ai/logs/clear', method: 'POST', data: { id } })
}

export async function listNotices(limit = 60, offset = 0, unreadOnly = false): Promise<Notice[]> {
  const res = await request<{ success: boolean; data: { items: Notice[]; unread: number } }>({
    url: '/ai/notices/list',
    method: 'POST',
    data: { limit, offset, unread_only: unreadOnly },
  })
  noticesState.splice(0, noticesState.length, ...res.data.items)
  return res.data.items
}

export async function unreadNoticeCount(): Promise<number> {
  const res = await request<{ success: boolean; data: { count: number } }>({
    url: '/ai/notices/unread',
    method: 'POST',
    data: {},
  })
  return res.data.count
}

export async function readNotice(id: string): Promise<void> {
  await request({ url: '/ai/notices/read', method: 'POST', data: { id } })
  const notice = noticesState.find(n => n.id === id)
  if (notice) notice.read = true
}

export async function readAllNotices(): Promise<void> {
  await request({ url: '/ai/notices/read_all', method: 'POST', data: {} })
  noticesState.forEach(n => { n.read = true })
}

export async function deleteNotice(id: string): Promise<void> {
  await request({ url: '/ai/notices/delete', method: 'POST', data: { id } })
  const index = noticesState.findIndex(n => n.id === id)
  if (index >= 0) noticesState.splice(index, 1)
}

export async function listActivities(params: { client?: string; action?: string; path?: string; page?: number; page_size?: number } = {}): Promise<{ items: Activity[]; total: number; clients: string[] }> {
  const res = await request<{ success: boolean; data: { items: Activity[]; total: number; clients: string[] } }>({
    url: '/ai/activities/list',
    method: 'POST',
    data: {
      client: params.client ?? '',
      action: params.action ?? '',
      path: params.path ?? '',
      page: params.page ?? 1,
      page_size: params.page_size ?? 100,
    },
  })
  return res.data
}

export interface MailConfigForm {
  sender: string
  host: string
  port: number
  security: 'starttls' | 'ssl' | 'none'
  account: string
  password: string
}

export async function getMailConfig(): Promise<MailConfigForm> {
  const res = await request<{ success: boolean; data: MailConfigForm }>({
    url: '/ai/mail/config/get',
    method: 'POST',
    data: {},
  })
  return res.data
}

export async function saveMailConfig(form: MailConfigForm): Promise<void> {
  await request({ url: '/ai/mail/config/save', method: 'POST', data: form })
}

export async function testMailConfig(form: MailConfigForm): Promise<void> {
  await request({ url: '/ai/mail/config/test', method: 'POST', data: form })
}

export interface MailHistoryItem {
  time: string
  subject: string
  status: string
}

export async function getMailHistory(): Promise<MailHistoryItem[]> {
  const res = await request<{ success: boolean; data: { items: MailHistoryItem[] } }>({
    url: '/ai/mail/history',
    method: 'POST',
    data: {},
  })
  return res.data.items
}

export async function getUserMail(): Promise<{ address: string; enabled: boolean; mailConfigured: boolean }> {
  const res = await request<{ success: boolean; data: { address: string | null; enabled: boolean; configured: boolean } }>({
    url: '/ai/mail/user/get',
    method: 'POST',
    data: {},
  })
  return { address: res.data.address ?? '', enabled: res.data.enabled, mailConfigured: res.data.configured }
}

export async function saveUserMail(address: string, enabled: boolean): Promise<void> {
  await request({ url: '/ai/mail/user/save', method: 'POST', data: { address, enabled } })
}

export async function testUserMail(address: string): Promise<void> {
  await request({ url: '/ai/mail/user/test', method: 'POST', data: { address } })
}

export type PushChannel = 'mail' | 'qq' | 'off'
export type PushHistoryStatus = 'sending' | 'success' | 'failed'

export interface PushHistoryItem {
  id: number
  time: string
  channel: 'mail' | 'qq'
  status: PushHistoryStatus
}

export interface PushSettingsResult {
  activeChannel: PushChannel
  mail: {
    address: string
    configured: boolean
  }
  qq: {
    appId: string
    hasSecret: boolean
    hasCredentials: boolean
    pushId: string
    bound: boolean
    paused: boolean
  }
  recent: PushHistoryItem[]
}

export interface PushActionResponse {
  success: boolean
  fail_code?: string
  data?: Record<string, unknown>
}

export interface QqPendingStatus {
  state: 'none' | 'waiting' | 'bound' | 'disconnected'
  pushId: string
}

async function pushAction(url: string, data: Record<string, unknown> = {}): Promise<PushActionResponse> {
  return request<PushActionResponse>({
    url,
    method: 'POST',
    data,
    rawResponse: true,
    skipErrorMessage: true,
  })
}

export async function getPushSettings(): Promise<PushSettingsResult> {
  const res = await request<{ success: boolean; data: PushSettingsResult }>({
    url: '/ai/push/settings/get',
    method: 'POST',
    data: {},
  })
  return res.data
}

export async function getPushHistory(): Promise<PushHistoryItem[]> {
  const res = await request<{ success: boolean; data: { items: PushHistoryItem[] } }>({
    url: '/ai/push/history',
    method: 'POST',
    data: {},
  })
  return res.data.items
}

export function savePushMail(address: string): Promise<PushActionResponse> {
  return pushAction('/ai/push/mail/save', { address })
}

export function testPushMail(address: string): Promise<PushActionResponse> {
  return pushAction('/ai/push/mail/test', { address })
}

export function savePushOff(): Promise<PushActionResponse> {
  return pushAction('/ai/push/off/save')
}

export function testQqConnection(appId: string, appSecret: string, clientToken: string): Promise<PushActionResponse> {
  return pushAction('/ai/push/qq/test', { app_id: appId, app_secret: appSecret, client_token: clientToken })
}

export async function getQqPendingStatus(clientToken: string): Promise<QqPendingStatus> {
  const res = await pushAction('/ai/push/qq/status', { client_token: clientToken })
  if (!res.success) return { state: 'none', pushId: '' }
  const data = res.data ?? {}
  const state = String(data.state ?? 'none')
  return {
    state: (state === 'waiting' || state === 'bound' || state === 'disconnected' ? state : 'none'),
    pushId: String(data.pushId ?? ''),
  }
}

export function sendQqTestMessage(clientToken: string, mode: 'saved' | 'pending'): Promise<PushActionResponse> {
  return pushAction('/ai/push/qq/send_test', { client_token: clientToken, mode })
}

export function saveQqPush(clientToken: string, mode: 'saved' | 'pending'): Promise<PushActionResponse> {
  return pushAction('/ai/push/qq/save', { client_token: clientToken, mode })
}

export function rebindQqPush(): Promise<PushActionResponse> {
  return pushAction('/ai/push/qq/rebind')
}

export async function getAiSettings(): Promise<{ noticeRetentionDays: number; activityRetentionDays: number }> {
  const res = await request<{ success: boolean; data: { noticeRetentionDays: number; activityRetentionDays: number } }>({
    url: '/ai/settings/get',
    method: 'POST',
    data: {},
  })
  aiSettings.noticeRetentionDays = res.data.noticeRetentionDays
  aiSettings.activityRetentionDays = res.data.activityRetentionDays
  return res.data
}

export async function saveAiSettings(): Promise<void> {
  await request({
    url: '/ai/settings/save',
    method: 'POST',
    data: {
      notice_retention_days: aiSettings.noticeRetentionDays,
      activity_retention_days: aiSettings.activityRetentionDays,
    },
  })
}

export async function fetchDoc(kind: 'install' | 'skill' | 'cli'): Promise<string> {
  const res = await requestRaw({ url: `/skill/docs/${kind}`, method: 'GET' })
  return res.text()
}

export type OpenApiScopeKind = 'app' | 'system'

export interface OpenApiEndpoint {
  kind: OpenApiScopeKind
  app_id: string | null
  app_name: string
  method: string
  name: string
  description: string
  input: string
  path: string
  available: boolean
}

export interface OpenApiScope {
  kind: OpenApiScopeKind
  app_id: string | null
  method: string
  app_name: string
  name: string
  description: string
  path: string
  available: boolean
}

export interface OpenApiKey {
  id: string
  name: string
  token_prefix: string
  enabled: boolean
  last_used_at: string | null
  generated_at: string | null
  created_at: string | null
  scopes: OpenApiScope[]
}

export interface OpenApiScopeInput {
  kind: OpenApiScopeKind
  app_id: string | null
  method: string
}

export async function listOpenApiEndpoints(): Promise<OpenApiEndpoint[]> {
  const res = await request<{ success: boolean; data: { items: OpenApiEndpoint[] } }>({
    url: '/ai/open-api/endpoints',
    method: 'POST',
    data: {},
  })
  return res.data.items
}

export async function listOpenApiKeys(): Promise<OpenApiKey[]> {
  const res = await request<{ success: boolean; data: { items: OpenApiKey[] } }>({
    url: '/ai/open-api/keys',
    method: 'POST',
    data: {},
  })
  return res.data.items
}

export async function createOpenApiKey(name: string, scopes: OpenApiScopeInput[]): Promise<{ key: OpenApiKey; token: string }> {
  const res = await request<{ success: boolean; data: { key: OpenApiKey; token: string } }>({
    url: '/ai/open-api/keys/create',
    method: 'POST',
    data: { name, scopes },
  })
  return res.data
}

export async function updateOpenApiKey(id: string, payload: {
  name?: string
  enabled?: boolean
  scopes?: OpenApiScopeInput[]
}): Promise<OpenApiKey> {
  const res = await request<{ success: boolean; data: { key: OpenApiKey } }>({
    url: '/ai/open-api/keys/update',
    method: 'POST',
    data: { id, ...payload },
  })
  return res.data.key
}

export async function rotateOpenApiKey(id: string): Promise<{ id: string; name: string; token: string; token_prefix: string }> {
  const res = await request<{ success: boolean; data: { id: string; name: string; token: string; token_prefix: string } }>({
    url: '/ai/open-api/keys/rotate',
    method: 'POST',
    data: { id },
  })
  return res.data
}

export async function deleteOpenApiKey(id: string): Promise<void> {
  await request({ url: '/ai/open-api/keys/delete', method: 'POST', data: { id } })
}
