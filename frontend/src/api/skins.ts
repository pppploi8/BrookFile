import { request, requestRaw } from './system'

export interface SkinPackageBrief {
  name: string
  version: string
  description: string
  author: string
  revision: number
  submitted_at: string
  client_name?: string | null
}

export interface SkinSummary {
  id: string
  name: string
  description: string
  author: string
  is_active: boolean
  has_active: boolean
  has_pending: boolean
  active: SkinPackageBrief | null
  pending: SkinPackageBrief | null
  preview_url: string
}

export interface SkinDetail {
  id: string
  target: 'active' | 'pending'
  name: string
  version: string
  description: string
  author: string
  style: string
  scripts: string[]
  revision: number
  base_url: string
  style_url: string
  script_urls: string[]
  submitted_at: string
  client_name?: string | null
  has_active: boolean
  has_pending: boolean
  is_active: boolean
}

export interface SkinStateResponse {
  active: string | null
  skin: SkinDetail | null
}

export interface SkinBackupArchiveSkin {
  id: string
  name: string
  version: string
  author: string
  description: string
  exists: boolean
}

export interface SkinBackupArchiveInfo {
  file: string
  skins: SkinBackupArchiveSkin[]
}

export interface SkinImportResult {
  imported: { id: string; name: string }[]
  count: number
}

export async function listSkins(): Promise<SkinSummary[]> {
  const res = await request<{ success: boolean; data: { items: SkinSummary[]; current: string | null } }>({
    url: '/skins/list',
    method: 'POST',
    data: {},
  })
  return res.data.items
}

export async function getSkinState(): Promise<SkinStateResponse> {
  const res = await request<{ success: boolean; data: SkinStateResponse }>({
    url: '/skins/state',
    method: 'POST',
    data: {},
  })
  return res.data
}

export async function getSkinDetail(skinId: string, target = ''): Promise<SkinDetail> {
  const res = await request<{ success: boolean; data: SkinDetail }>({
    url: '/skins/detail',
    method: 'POST',
    data: { skin_id: skinId, target },
  })
  return res.data
}

export async function acceptSkinPending(skinId: string): Promise<void> {
  await request({ url: '/skins/accept', method: 'POST', data: { skin_id: skinId } })
}

export async function rejectSkinPending(skinId: string): Promise<void> {
  await request({ url: '/skins/reject', method: 'POST', data: { skin_id: skinId } })
}

export async function activateSkin(skinId: string): Promise<void> {
  await request({ url: '/skins/activate', method: 'POST', data: { skin_id: skinId } })
}

export async function deleteSkin(skinId: string): Promise<void> {
  await request({ url: '/skins/delete', method: 'POST', data: { skin_id: skinId } })
}

export async function exportSkinArchive(): Promise<Blob> {
  const res = await requestRaw({ url: '/skins/export', data: {} })
  return res.blob()
}

export async function importSkinArchive(file: File): Promise<SkinImportResult> {
  const form = new FormData()
  form.append('package', file)
  const res = await requestRaw({ url: '/skins/import', formData: form })
  const body = await res.json() as { success: boolean; data: SkinImportResult }
  return body.data
}

export async function backupAllSkins(dir: string): Promise<{ file: string; count: number; size: number }> {
  const res = await request<{ success: boolean; data: { file: string; count: number; size: number } }>({
    url: '/skins/backup_all',
    method: 'POST',
    data: { dir },
  })
  return res.data
}

export async function inspectSkinBackup(path: string): Promise<SkinBackupArchiveInfo> {
  const res = await request<{ success: boolean; data: SkinBackupArchiveInfo }>({
    url: '/skins/backup_inspect',
    method: 'POST',
    data: { path },
  })
  return res.data
}

export async function restoreSkinArchive(path: string, ids: string[], overwrite = true): Promise<{ restored: { id: string }[] }> {
  const res = await request<{ success: boolean; data: { restored: { id: string }[] } }>({
    url: '/skins/restore',
    method: 'POST',
    data: { path, ids, overwrite },
  })
  return res.data
}