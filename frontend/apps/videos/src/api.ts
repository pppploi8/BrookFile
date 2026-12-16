export interface VideoEntry {
  name: string
  path: string
  isDir: boolean
  size: number
  mtime: string
  ext: string
  position: number
  duration: number
  state: 'none' | 'watching' | 'finished'
  hasThumb: boolean
  thumbFailed: boolean
  thumbFailReason: string
}

export interface DirListing {
  ok: boolean
  path: string
  parent: string
  entries: VideoEntry[]
}

export function normalizePath(path: string): string {
  if (!path) return ''
  return path.replace(/\\/g, '/').replace(/^\/+|\/+$/g, '')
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

function unwrap(raw: any): any {
  return raw && raw.data ? raw.data : raw
}

export async function invoke(method: string, payload?: Record<string, unknown>): Promise<any> {
  return unwrap(await bridge().call(method, payload || {}))
}

export async function listDir(path: string): Promise<DirListing> {
  const result = await invoke('listDir', { path: normalizePath(path) })
  return {
    ok: Boolean(result && result.ok),
    path: normalizePath(String((result && result.path) || '')),
    parent: String((result && result.parent) || ''),
    entries: Array.isArray(result && result.entries) ? result.entries : [],
  }
}

export async function thumbnailUrl(path: string): Promise<string> {
  const blob = await bridge().file('thumbnail', { path })
  return URL.createObjectURL(blob)
}

export async function saveThumbnail(path: string, blob: Blob): Promise<void> {
  await bridge().save('thumbTarget', blob, { path })
}

export async function failThumbnail(path: string, reason: string, detail: Record<string, unknown>): Promise<void> {
  await invoke('thumbFail', { path, reason, detail: JSON.stringify(detail) })
}

export async function saveProgress(path: string, position: number, duration: number): Promise<void> {
  await invoke('progressSave', { path, position, duration })
}

export function mediaUrl(path: string): string {
  const app = (window as any).BF_APP || {}
  const id = app.id || app.appId || ''
  if (!id) return ''
  const api = app.api || '/api/apps'
  return `${api}/${id}/media/media?path=${encodeURIComponent(normalizePath(path))}`
}

export function errorText(value: unknown): string {
  if (value && typeof value === 'object') {
    const item = value as any
    return String(item.detail || item.message || item.fail_code || item)
  }
  return String(value)
}