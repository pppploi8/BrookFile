const BF = (window as any).bf || {}

type Any = any

export interface ApiResponse {
  success: boolean
  fail_code?: string | null
}

function failure(error: Any): ApiResponse {
  return { success: false, fail_code: (error && error.fail_code) || 'INTERNAL_ERROR' }
}

async function invoke(method: string, payload?: Any): Promise<Any> {
  try {
    return await BF.call(method, payload === undefined ? {} : payload)
  } catch (error) {
    return failure(error)
  }
}

function withSuccess(result: Any): Any {
  if (!result || typeof result !== 'object') return { success: true, data: result }
  if (result.success === undefined) return { success: true, ...result }
  return result
}

const attachmentUrls = new Map<string, string>()
let attachmentPreloading: Promise<void> | null = null

async function preloadAttachments(notebookId: string): Promise<void> {
  let manifest: Any
  try {
    manifest = await BF.call('attachmentManifest', { notebookId })
  } catch {
    return
  }
  const items: Any[] = Array.isArray(manifest && manifest.items) ? manifest.items : []
  const pending: Promise<void>[] = []
  for (const item of items) {
    const path = String(item && item.path || '')
    const key = `${notebookId}:${path}`
    if (!path || attachmentUrls.has(key)) continue
    pending.push(
      BF.file('readAttachment', { notebookId, path })
        .then((blob: Blob) => {
          attachmentUrls.set(key, URL.createObjectURL(blob))
        })
        .catch(() => {})
    )
  }
  await Promise.all(pending)
}

export interface NotebookItem {
  id: string
  name: string
  description: string
  path: string
  encrypted: boolean
  created_at: string | null
  updated_at: string | null
}

export interface NotebookListResponse {
  success: boolean
  notebooks: NotebookItem[]
}

export interface CreateNotebookRequest {
  name: string
  description?: string
  path: string
  encrypted?: boolean
  signature?: string
}

export interface CreateNotebookResponse {
  success: boolean
  fail_code?: string
  id?: string
}

export interface OpenNotebookRequest {
  name: string
  description?: string
  path: string
  encrypted?: boolean
}

export interface UpdateNotebookRequest {
  id: string
  name: string
  description?: string
}

export interface ReadNoteRequest {
  notebook_id: string
  path: string
}

export interface ReadNoteResponse {
  success: boolean
  content: string
  hash: string
  sync_enabled?: boolean
  sync_forced?: boolean
}

export interface SyncNoteRequest {
  notebook_id: string
  path: string
  enabled: boolean
}

export interface SyncNoteResponse extends ApiResponse {
  sync_enabled?: boolean
  sync_forced?: boolean
}

export interface ReadNoteErrorResponse {
  success: false
  fail_code: string
}

export interface SaveNoteRequest {
  notebook_id: string
  path: string
  content: string
  hash?: string
}

export interface SaveNoteResponse {
  success: boolean
  fail_code?: string
  hash?: string
  server_content?: string
  server_hash?: string
}

export interface SaveConflictRequest {
  notebook_id: string
  path: string
  content: string
}

export interface SaveConflictResponse {
  success: boolean
  fail_code?: string
  conflict_path?: string
  hash?: string
}

export interface FileTreeNode {
  name: string
  path: string
  is_dir: boolean
  children?: FileTreeNode[]
}

export interface FileTreeRequest {
  notebook_id: string
}

export interface FileTreeResponse {
  success: boolean
  tree: FileTreeNode[]
}

export interface RenameNoteRequest {
  notebook_id: string
  old_path: string
  new_name: string
}

export interface RenameNoteResponse {
  success: boolean
  fail_code?: string
  new_path?: string
}

export interface MoveNoteRequest {
  notebook_id: string
  source_path: string
  target_folder: string
}

export interface MoveNoteResponse {
  success: boolean
  fail_code?: string
  new_path?: string
}

export interface AttachmentTokenRequest {
  notebook_id: string
  key?: string
}

export interface AttachmentTokenResponse {
  success: boolean
  fail_code?: string
  token?: string
  expires_in?: number
}

export interface BatchDeleteNotebookRequest {
  notebook_id: string
  paths: string[]
}

export interface BatchDeleteNotebookResponse extends ApiResponse {
  failed_paths?: string[]
}

export interface SearchNotesRequest {
  keyword: string
  notebook_id?: string
}

export interface SearchMatch {
  line_number: number
  content: string
}

export interface SearchResultItem {
  notebook_id: string
  notebook_name: string
  note_path: string
  title: string
  title_matched: boolean
  matches: SearchMatch[]
  match_count: number
  modified: string | null
}

export interface SearchNotesResponse {
  success: boolean
  results: SearchResultItem[]
}

export async function listNotebooks(): Promise<NotebookListResponse> {
  return withSuccess(await invoke('notebookList'))
}

export async function createNotebook(data: CreateNotebookRequest): Promise<CreateNotebookResponse> {
  return invoke('notebookCreate', data)
}

export async function openNotebook(data: OpenNotebookRequest): Promise<CreateNotebookResponse> {
  return invoke('notebookOpen', data)
}

export async function updateNotebook(data: UpdateNotebookRequest): Promise<ApiResponse> {
  return invoke('notebookUpdate', data)
}

export async function deleteNotebook(id: string): Promise<ApiResponse> {
  return invoke('notebookDelete', { id })
}

export async function readNote(data: ReadNoteRequest): Promise<ReadNoteResponse | ReadNoteErrorResponse> {
  return withSuccess(await invoke('noteRead', { notebookId: data.notebook_id, path: data.path }))
}

export async function saveNote(data: SaveNoteRequest): Promise<SaveNoteResponse> {
  return invoke('noteSave', { notebookId: data.notebook_id, path: data.path, content: data.content, hash: data.hash })
}

export async function setNoteSync(data: SyncNoteRequest): Promise<SyncNoteResponse> {
  return invoke('noteSyncSet', { notebookId: data.notebook_id, path: data.path, enabled: data.enabled })
}

export async function saveConflict(data: SaveConflictRequest): Promise<SaveConflictResponse> {
  return invoke('noteSaveConflict', { notebookId: data.notebook_id, path: data.path, content: data.content })
}

export async function getFileTree(data: FileTreeRequest): Promise<FileTreeResponse> {
  return withSuccess(await invoke('noteTree', { notebookId: data.notebook_id }))
}

export async function createNotebookFolder(notebookId: string, path: string): Promise<ApiResponse> {
  return invoke('noteCreateFolder', { notebookId, path })
}

export async function renameNote(data: RenameNoteRequest): Promise<RenameNoteResponse> {
  return invoke('noteRename', { notebookId: data.notebook_id, oldPath: data.old_path, newName: data.new_name })
}

export async function moveNote(data: MoveNoteRequest): Promise<MoveNoteResponse> {
  return invoke('noteMove', { notebookId: data.notebook_id, sourcePath: data.source_path, targetFolder: data.target_folder })
}

export async function uploadNotebookAttachment(notebookId: string, path: string, file: File): Promise<ApiResponse & { path?: string }> {
  try {
    const result = await BF.save('prepareAttachment', file, { notebookId, path, fileName: file.name })
    const saved = String(result && result.path || '')
    const prefix = `${notebookId}/`
    const savedRel = saved.startsWith(prefix) ? saved.slice(prefix.length) : (saved || path)
    return { success: true, path: savedRel }
  } catch (error) {
    return failure(error)
  }
}

export async function batchDeleteNotebookFiles(data: BatchDeleteNotebookRequest): Promise<BatchDeleteNotebookResponse> {
  return invoke('noteBatchDelete', { notebookId: data.notebook_id, paths: data.paths })
}

export async function deleteNotebookFolder(notebookId: string, path: string): Promise<ApiResponse> {
  return invoke('noteDeleteFolder', { notebookId, path })
}

export async function getAttachmentToken(data: AttachmentTokenRequest): Promise<AttachmentTokenResponse> {
  const notebookId = String(data && data.notebook_id || '')
  if (attachmentPreloading) await attachmentPreloading
  attachmentPreloading = preloadAttachments(notebookId)
  await attachmentPreloading
  attachmentPreloading = null
  return { success: true, token: 'local', expires_in: 3600 }
}

export function getAttachmentUrl(notebookId: string, path: string, _token: string): string {
  return attachmentUrls.get(`${notebookId}:${path}`) || ''
}

export async function searchNotes(data: SearchNotesRequest): Promise<SearchNotesResponse> {
  const result = await invoke('noteSearch', { keyword: data.keyword, notebookId: data.notebook_id })
  return result && result.success === false ? result : withSuccess(result)
}
