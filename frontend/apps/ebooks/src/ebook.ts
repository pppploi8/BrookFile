import type { ChapterItem } from '@/reader/types'

export type { ChapterItem }

export interface ApiResponse {
  success: boolean
  fail_code?: string | null
}

export type EbookFormat = 'txt' | 'epub' | 'pdf'
export type ScanStatus = 'pending' | 'scanning' | 'ready' | 'failed'
export type SourceStatus = 'ok' | 'file_not_found' | 'content_changed'

export interface ShelfBook {
  id: string
  title: string
  format: EbookFormat
  file_size: number
  sha256: string
  category_id: string | null
  added_at: string
  scan_status: ScanStatus
  has_preview: boolean
  txt_encoding?: string
}

export interface ShelfCategory {
  id: string
  name: string
  sort_order: number
}

export interface ShelfListResponse extends ApiResponse {
  books: ShelfBook[]
  categories: ShelfCategory[]
}

export interface ShelfAddedBook {
  id: string
  title: string
  format: EbookFormat
}

export interface ShelfDuplicateBook {
  path: string
  title: string
}

export interface ShelfRejectedBook {
  path: string
  reason: string
}

export interface ShelfAddResponse extends ApiResponse {
  added: ShelfAddedBook[]
  duplicates: ShelfDuplicateBook[]
  rejected: ShelfRejectedBook[]
  batch_id: string | null
}

export interface RelinkResponse extends ApiResponse {
  batch_id: string | null
}

export interface DiscoverFile {
  path: string
  format: EbookFormat
  title: string
  file_size: number
}

export interface DiscoverResponse extends ApiResponse {
  files: DiscoverFile[]
}

export interface ScanProgressResponse extends ApiResponse {
  is_running: boolean
  total: number
  completed: number
  failed: number
  current_book: string | null
}

export interface CategoryListResponse extends ApiResponse {
  categories: ShelfCategory[]
}

export interface CategoryAddResponse extends ApiResponse {
  id: string
}

export interface BookMetaResponse extends ApiResponse {
  book: ShelfBook & {
    source_path: string
    read_size?: number
  }
  chapters: ChapterItem[]
  source_status: SourceStatus
}

export interface ProgressSlot {
  slot: number
  content_coord: string
  summary: string | null
  updated_at: string
  updated_at_ms?: number
  client_id?: string
}

export interface ProgressRecord {
  coord: string
  summary: string | null
  page?: number
  updated_at: string
  updated_at_ms: number
  client_id: string
  version: number
  slot?: number
}

export interface ProgressGetResponse extends ApiResponse {
  slots: ProgressSlot[]
  slots_total: number
  progress?: ProgressRecord | null
  server_time_ms?: number
}

export interface ProgressSaveResponse extends ApiResponse {
  ok?: boolean
  applied?: boolean
  stale?: boolean
  progress?: ProgressRecord | null
  slots?: ProgressSlot[]
  slots_total?: number
  server_time_ms?: number
}

export interface BookmarkItem {
  id: string
  content_coord: string
  summary: string | null
  created_at: string
}

export interface BookmarkListResponse extends ApiResponse {
  bookmarks: BookmarkItem[]
}

export interface BookmarkAddResponse extends ApiResponse {
  id: string
}

export interface NoteListItem {
  name: string
  title: string
  updated_at: number
  size: number
}

export interface NoteListResponse extends ApiResponse {
  notes: NoteListItem[]
}

export interface NoteReadResponse extends ApiResponse {
  content: string
}

export interface NoteNameResponse extends ApiResponse {
  name: string
  title: string
}

export interface NoteAssetResponse extends ApiResponse {
  name: string
}

const BF = (window as any).bf || {}
const assetUrls = new Map<string, string>()

function failure(error: any) {
  return { success: false, fail_code: (error && error.fail_code) || 'INTERNAL_ERROR' }
}

async function invoke(method: string, payload?: any): Promise<any> {
  try {
    return await BF.call(method, payload === undefined ? {} : payload)
  } catch (error) {
    return failure(error)
  }
}

function withSuccess(result: any): any {
  if (!result || typeof result !== 'object') return { success: true, data: result }
  if (result.success === undefined) return { success: true, ...result }
  return result
}

function normalizeBook(book: any): any {
  if (!book || typeof book !== 'object') return book
  return {
    ...book,
    file_size: book.file_size ?? book.size ?? 0,
    category_id: book.category_id ?? book.categoryId ?? null,
    added_at: book.added_at ?? book.addedAt ?? '',
    updated_at: book.updated_at ?? book.updatedAt ?? '',
    scan_status: book.scan_status ?? (book.sha256 ? 'ready' : 'pending'),
    has_preview: book.has_preview ?? (!!book.coverPath || !!book.preview_filename),
  }
}

function imageDataUrlToBlob(dataUrl: string): Blob {
  const comma = dataUrl.indexOf(',')
  const header = comma >= 0 ? dataUrl.slice(0, comma) : ''
  const body = comma >= 0 ? dataUrl.slice(comma + 1) : dataUrl
  const mime = /data:([^;]+)/.exec(header)?.[1] || 'image/png'
  const binary = atob(body)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
  return new Blob([bytes], { type: mime })
}

async function preloadNoteAssets(bookId: string, content: string): Promise<void> {
  const pattern = /assets\/([^)\s>]+)/g
  const names = new Set<string>()
  let match: RegExpExecArray | null
  while ((match = pattern.exec(content)) !== null) {
    if (match[1]) names.add(match[1])
  }
  await Promise.all([...names].map(async (name) => {
    const key = `${bookId}:${name}`
    if (assetUrls.has(key)) return
    try {
      const blob: Blob = await BF.file('noteAsset', { bookId, name })
      assetUrls.set(key, URL.createObjectURL(blob))
    } catch { /* ignore */ }
  }))
}

export async function ebookShelfList(): Promise<ShelfListResponse> {
  const result = withSuccess(await invoke('listBooks'))
  return {
    ...result,
    books: (Array.isArray(result.books) ? result.books : []).map(normalizeBook),
  } as ShelfListResponse
}

export async function ebookShelfAdd(items: { path: string }[]): Promise<ShelfAddResponse> {
  return withSuccess(await invoke('shelfAdd', { items }))
}

export async function ebookShelfRemove(bookId: string): Promise<any> {
  return invoke('shelfRemove', { bookId })
}

export async function ebookShelfRelink(bookId: string, newPath?: string): Promise<any> {
  return invoke('shelfRelink', { bookId, newPath })
}

export async function ebookScanDiscover(path: string): Promise<DiscoverResponse> {
  return withSuccess(await invoke('scanDiscover', { path }))
}

export async function ebookScanProgress(batchId: string): Promise<any> {
  return withSuccess(await invoke('scanProgress', { batchId }))
}

export async function ebookCategoryList(): Promise<any> {
  return withSuccess(await invoke('categoryList'))
}

export async function ebookCategoryAdd(name: string): Promise<any> {
  return invoke('categoryAdd', { name })
}

export async function ebookCategoryRename(id: string, name: string): Promise<any> {
  return invoke('categoryRename', { id, name })
}

export async function ebookCategoryRemove(id: string): Promise<any> {
  return invoke('categoryRemove', { id })
}

export async function ebookCategoryMoveBook(bookId: string, categoryId: string | null): Promise<any> {
  return invoke('categoryMoveBook', { bookId, categoryId })
}

export async function ebookBookMeta(bookId: string): Promise<BookMetaResponse> {
  const result = await invoke('bookMeta', { bookId })
  if (result && result.book) result.book = normalizeBook(result.book)
  return result
}

export async function ebookPreviewGet(bookId: string): Promise<Blob> {
  return BF.file('previewGet', { bookId })
}

export async function ebookShelfCover(bookId: string, imageDataUrl: string): Promise<any> {
  try {
    const blob = imageDataUrlToBlob(imageDataUrl)
    const result = await BF.save('prepareCover', blob, { bookId })
    if (result && result.path) await BF.call('setCover', { bookId })
    return { success: true }
  } catch (error) {
    return failure(error)
  }
}

export async function ebookProgressSave(
  bookId: string,
  slot: number,
  contentCoord: string,
  summary: string | null,
  updatedAtMs: number,
  clientId: string,
): Promise<ProgressSaveResponse> {
  return withSuccess(await invoke('saveProgress', { bookId, slot, coord: contentCoord, summary, updatedAtMs, clientId }))
}

export async function ebookProgressGet(bookId: string): Promise<ProgressGetResponse> {
  return withSuccess(await invoke('getProgress', { bookId }))
}

export async function ebookBookmarkAdd(bookId: string, contentCoord: string, summary: string | null): Promise<any> {
  return invoke('bookmarkAdd', { bookId, coord: contentCoord, summary })
}

export async function ebookBookmarkList(bookId: string): Promise<BookmarkListResponse> {
  return withSuccess(await invoke('bookmarkList', { bookId }))
}

export async function ebookBookmarkRemove(id: string): Promise<any> {
  return invoke('bookmarkRemove', { id })
}

export async function ebookNoteList(bookId: string): Promise<NoteListResponse> {
  return withSuccess(await invoke('noteList', { bookId }))
}

export async function ebookNoteRead(bookId: string, name: string): Promise<any> {
  const result = withSuccess(await invoke('noteRead', { bookId, name }))
  if (result.success && typeof result.content === 'string') await preloadNoteAssets(bookId, result.content)
  return result
}

export async function ebookNoteCreate(bookId: string, name: string): Promise<any> {
  return invoke('noteCreate', { bookId, name })
}

export async function ebookNoteRename(bookId: string, name: string, newName: string): Promise<any> {
  return invoke('noteRename', { bookId, name, newName })
}

export async function ebookNoteDelete(bookId: string, name: string): Promise<any> {
  return invoke('noteDelete', { bookId, name })
}

export async function ebookNoteAssetUpload(bookId: string, blob: Blob, fileName: string): Promise<any> {
  try {
    const extMatch = /\.([A-Za-z0-9]+)$/.exec(fileName)
    const ext = extMatch ? extMatch[1] : 'png'
    const assetName = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}.${ext}`
    await BF.save('prepareNoteAsset', blob, { bookId, assetName })
    assetUrls.set(`${bookId}:${assetName}`, URL.createObjectURL(blob))
    return { success: true, name: assetName }
  } catch (error) {
    return failure(error)
  }
}

export function ebookNoteAssetUrl(bookId: string, name: string): string {
  return assetUrls.get(`${bookId}:${name}`) || ''
}

export async function fetchTestPdf(): Promise<ArrayBuffer> {
  throw Object.assign(new Error('not supported'), { fail_code: 'NOT_SUPPORTED' })
}
