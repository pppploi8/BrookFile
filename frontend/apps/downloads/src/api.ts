export interface DownloadTask {
  gid: string
  status: string
  phase: string
  filename: string
  dir: string
  filePath: string
  totalLength: number
  fileLength: number
  completedLength: number
  progress: number
  downloadSpeed: number
  uploadSpeed: number
  uploadLength: number
  seeding: boolean
  shareRatio: number
  seedRatio: number
  connections: number
  numSeeders: number
  announceCount: number
  trackerCount: number
  metadata: boolean
  metadataReady: boolean
  metadataHidden: boolean
  followedBy: string[]
  following: string
  fileCount: number
  selectedCount: number
  selectedLength: number
  multiple: boolean
  selectionRequired: boolean
  selectionLocked: boolean
  hasSelection: boolean
  torrentName: string
  warning: string
  errorCode: string
  errorMessage: string
  urls: string[]
  canPause: boolean
  canResume: boolean
  canCancel: boolean
  canDelete: boolean
  fileKey: string
}

export interface TaskFile {
  index: number
  path: string
  name: string
  length: number
  selected: boolean
  completedLength: number
}

export interface TaskFilesResult {
  gid: string
  parentGid: string
  name: string
  phase: string
  ready: boolean
  metadata: boolean
  status: string
  totalLength: number
  selectedLength: number
  completedLength: number
  fileCount: number
  selectedCount: number
  selectionRequired: boolean
  selectionLocked: boolean
  hasSelection: boolean
  canStart: boolean
  files: TaskFile[]
  offset: number
  limit: number
  hasMore: boolean
  errorCode: string
  errorMessage: string
}

export interface TrackerState {
  trackers: string[]
  count: number
}

export interface TrackerSetResult extends TrackerState {
  applied: boolean
  warning: string
}

export interface DownloadSettings extends TrackerState {
  uploadLimit: number
  uploadLimitKb: number
  seedRatio: number
}

export interface SettingsSaveResult extends DownloadSettings {
  applied: boolean
  warning: string
}

export interface DaemonState {
  running: boolean
  version: string
  downloadSpeed: number
  uploadSpeed: number
  numActive: number
  numWaiting: number
  numStopped: number
}

export interface TaskListParams {
  status?: string
  query?: string
  offset?: number
  limit?: number
}

export interface TaskListResult {
  daemon: DaemonState
  items: DownloadTask[]
  total: number
  hasMore: boolean
}

function bridge(): any {
  const value = (window as any).bf
  if (!value || typeof value.call !== 'function') {
    const error: any = new Error('BF_SDK_MISSING')
    error.fail_code = 'BF_SDK_MISSING'
    throw error
  }
  return value
}

export async function invoke(method: string, payload?: Record<string, unknown>): Promise<any> {
  return await bridge().call(method, payload || {})
}

export async function getTasks(params: TaskListParams = {}): Promise<TaskListResult> {
  const result = await invoke('taskList', params)
  const items = Array.isArray(result && result.items) ? result.items : []
  return {
    daemon: result && result.daemon
      ? result.daemon
      : { running: false, version: '', downloadSpeed: 0, uploadSpeed: 0, numActive: 0, numWaiting: 0, numStopped: 0 },
    items,
    total: Number(result && result.total !== undefined ? result.total : items.length),
    hasMore: Boolean(result && result.hasMore),
  }
}

export async function addDownload(urls: string[]): Promise<{
  gid: string
  warning?: string
  kind?: string
  requiresStart?: boolean
  mayRequireSelection?: boolean
}> {
  return await invoke('taskAdd', urls.length === 1 ? { url: urls[0] } : { urls })
}

export async function addTorrent(torrent: string, name?: string): Promise<{
  gid: string
  warning?: string
  kind?: string
  requiresStart?: boolean
  mayRequireSelection?: boolean
  name?: string
  size?: number
}> {
  return await invoke('taskAddTorrent', name ? { torrent, name } : { torrent })
}

export async function getTaskFiles(gid: string, offset = 0, limit = 2000): Promise<TaskFilesResult> {
  const result = await invoke('taskFiles', { gid, offset, limit })
  const files = Array.isArray(result && result.files) ? result.files : []
  return {
    gid: String((result && result.gid) || gid),
    parentGid: String((result && result.parentGid) || ''),
    name: String((result && result.name) || '任务'),
    phase: String((result && result.phase) || ''),
    ready: Boolean(result && result.ready),
    metadata: Boolean(result && result.metadata),
    status: String((result && result.status) || ''),
    totalLength: Number((result && result.totalLength) || 0),
    selectedLength: Number((result && result.selectedLength) || 0),
    completedLength: Number((result && result.completedLength) || 0),
    fileCount: Number((result && result.fileCount) || 0),
    selectedCount: Number((result && result.selectedCount) || 0),
    selectionRequired: Boolean(result && result.selectionRequired),
    selectionLocked: Boolean(result && result.selectionLocked),
    hasSelection: Boolean(result && result.hasSelection),
    canStart: Boolean(result && result.canStart),
    files,
    offset: Number((result && result.offset) || 0),
    limit: Number((result && result.limit) || limit),
    hasMore: Boolean(result && result.hasMore),
    errorCode: String((result && result.errorCode) || ''),
    errorMessage: String((result && result.errorMessage) || ''),
  }
}

export async function startTask(gid: string, indexes: number[] = [], all = false): Promise<any> {
  const payload: Record<string, unknown> = { gid }
  if (all) payload.all = true
  else if (indexes.length) payload.indexes = indexes
  return await invoke('taskStart', payload)
}

export async function startAllFiles(gid: string): Promise<any> {
  return await invoke('taskStart', { gid, all: true })
}

export async function getSettings(): Promise<DownloadSettings> {
  const result = await invoke('settingsGet')
  const trackers = Array.isArray(result && result.trackers) ? result.trackers : []
  const uploadLimit = Number((result && result.uploadLimit) || 0)
  return {
    trackers,
    count: Number(result && result.count !== undefined ? result.count : trackers.length),
    uploadLimit,
    uploadLimitKb: Number(result && result.uploadLimitKb !== undefined ? result.uploadLimitKb : Math.round(uploadLimit / 1024)),
    seedRatio: Number(result && result.seedRatio !== undefined ? result.seedRatio : 1),
  }
}

export async function saveSettings(payload: {
  trackers?: string[]
  uploadLimit?: number
  uploadLimitKb?: number
  seedRatio?: number
}): Promise<SettingsSaveResult> {
  const result = await invoke('settingsSet', payload)
  const trackers = Array.isArray(result && result.trackers) ? result.trackers : []
  const uploadLimit = Number((result && result.uploadLimit) || 0)
  return {
    trackers,
    count: Number(result && result.count !== undefined ? result.count : trackers.length),
    uploadLimit,
    uploadLimitKb: Number(result && result.uploadLimitKb !== undefined ? result.uploadLimitKb : Math.round(uploadLimit / 1024)),
    seedRatio: Number(result && result.seedRatio !== undefined ? result.seedRatio : 1),
    applied: Boolean(result && result.applied),
    warning: String((result && result.warning) || ''),
  }
}

export async function getTrackers(): Promise<TrackerState> {
  const result = await invoke('trackerGet')
  const trackers = Array.isArray(result && result.trackers) ? result.trackers : []
  return { trackers, count: Number(result && result.count !== undefined ? result.count : trackers.length) }
}

export async function setTrackers(trackers: string[]): Promise<TrackerSetResult> {
  const result = await invoke('trackerSet', { trackers })
  const saved = Array.isArray(result && result.trackers) ? result.trackers : []
  return {
    trackers: saved,
    count: Number(result && result.count !== undefined ? result.count : saved.length),
    applied: Boolean(result && result.applied),
    warning: String((result && result.warning) || ''),
  }
}

export async function pauseTask(gid: string): Promise<void> {
  await invoke('taskPause', { gid })
}

export async function resumeTask(gid: string): Promise<void> {
  await invoke('taskResume', { gid })
}

export async function cancelTask(gid: string): Promise<void> {
  await invoke('taskCancel', { gid })
}

export async function deleteTask(gid: string, cleanup = false): Promise<void> {
  await invoke('taskDelete', cleanup ? { gid, cleanup: true } : { gid })
}

export async function deleteTaskFile(gid: string): Promise<void> {
  await invoke('taskFileDelete', { gid })
}
