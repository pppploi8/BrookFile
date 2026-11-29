import { request, requestRaw, requestWithSuccess, type ApiResponse } from './system'
import type { ChapterItem } from '@/reader/types'

export type { ChapterItem }

export type EbookFormat = 'txt' | 'epub' | 'pdf'
export type ScanStatus = 'pending' | 'scanning' | 'ready' | 'failed'
export type SourceStatus = 'ok' | 'file_not_found' | 'content_changed'

export interface EbookConfigResponse extends ApiResponse {
  ebook_path: string | null
  ebook_enabled: boolean
  ebook_db_status: string
}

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

export interface ShelfAddResponse extends ApiResponse {
  added: ShelfAddedBook[]
  duplicates: ShelfDuplicateBook[]
  /** 没能加入的书与原因（PATH_INVALID / NOT_FOUND / FORMAT_UNSUPPORTED / READ_FAILED） */
  rejected: ShelfRejectedBook[]
  batch_id: string | null
}

export interface ShelfRejectedBook {
  path: string
  reason: string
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
    /** 源文件相对用户根目录的路径（用于「原文件在哪」提示） */
    source_path: string
  }
  chapters: ChapterItem[]
  source_status: SourceStatus
}

export interface ProgressSlot {
  slot: number
  content_coord: string
  summary: string | null
  updated_at: string
}

export interface ProgressGetResponse extends ApiResponse {
  slots: ProgressSlot[]
  /** 进度槽总数：轮转上限由后端定义，前端按这个值轮转 */
  slots_total: number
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

export async function ebookGetConfig(): Promise<EbookConfigResponse> {
  return request({ method: 'POST', url: '/ebook/config/get' })
}

export async function ebookSetConfig(ebookPath: string): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/config/set', data: { ebook_path: ebookPath } })
}

export async function ebookShelfList(): Promise<ShelfListResponse> {
  return request({ method: 'POST', url: '/ebook/shelf/list' })
}

export async function ebookShelfAdd(items: { path: string }[]): Promise<ShelfAddResponse> {
  return request({ method: 'POST', url: '/ebook/shelf/add', data: { items } })
}

export async function ebookShelfRemove(bookId: string): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/shelf/remove', data: { book_id: bookId } })
}

export async function ebookShelfRelink(bookId: string, newPath?: string): Promise<RelinkResponse> {
  return request({ method: 'POST', url: '/ebook/shelf/relink', data: { book_id: bookId, new_path: newPath } })
}

export async function ebookScanDiscover(path: string): Promise<DiscoverResponse> {
  return request({ method: 'POST', url: '/ebook/scan/discover', data: { path } })
}

export async function ebookScanProgress(batchId: string): Promise<ScanProgressResponse> {
  return request({ method: 'POST', url: '/ebook/scan/progress', data: { batch_id: batchId } })
}

export async function ebookCategoryList(): Promise<CategoryListResponse> {
  return request({ method: 'POST', url: '/ebook/category/list' })
}

export async function ebookCategoryAdd(name: string): Promise<CategoryAddResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/category/add', data: { name } })
}

export async function ebookCategoryRename(id: string, name: string): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/category/rename', data: { id, name } })
}

export async function ebookCategoryRemove(id: string): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/category/remove', data: { id } })
}

export async function ebookCategoryMoveBook(bookId: string, categoryId: string | null): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/category/move-book', data: { book_id: bookId, category_id: categoryId } })
}

export async function ebookBookMeta(bookId: string): Promise<BookMetaResponse> {
  return request({ method: 'POST', url: '/ebook/book/meta', data: { book_id: bookId } })
}

export async function ebookBookDownload(bookId: string): Promise<ArrayBuffer> {
  const resp = await requestRaw({ url: '/ebook/book/download', data: { book_id: bookId } })
  return resp.arrayBuffer()
}

export async function ebookPreviewGet(bookId: string): Promise<Blob> {
  const resp = await requestRaw({ url: '/ebook/preview/get', data: { book_id: bookId } })
  return resp.blob()
}

export interface ShelfCoverResponse extends ApiResponse {}

// Upload a client-rendered cover image (data URL) for a book.
export async function ebookShelfCover(bookId: string, imageDataUrl: string): Promise<ShelfCoverResponse> {
  return request({ method: 'POST', url: '/ebook/shelf/cover', data: { book_id: bookId, image: imageDataUrl } })
}

export async function ebookProgressSave(bookId: string, slot: number, contentCoord: string, summary: string | null): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/progress/save', data: { book_id: bookId, slot, content_coord: contentCoord, summary } })
}

export async function ebookProgressGet(bookId: string): Promise<ProgressGetResponse> {
  return request({ method: 'POST', url: '/ebook/progress/get', data: { book_id: bookId } })
}

export async function ebookBookmarkAdd(bookId: string, contentCoord: string, summary: string | null): Promise<BookmarkAddResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/bookmark/add', data: { book_id: bookId, content_coord: contentCoord, summary } })
}

export async function ebookBookmarkList(bookId: string): Promise<BookmarkListResponse> {
  return request({ method: 'POST', url: '/ebook/bookmark/list', data: { book_id: bookId } })
}

export async function ebookBookmarkRemove(id: string): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/bookmark/remove', data: { id } })
}

// ---- 阅读笔记：正文走 /ws/note 实时同步，这里只负责文件生命周期与截图资产 ----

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
  /** 文件名（带 .md），后续接口都用它 */
  name: string
  /** 界面用的标题（后端已剥掉 .md） */
  title: string
}

export interface NoteAssetResponse extends ApiResponse {
  /** 资产名 `{sha256 前 16 位}.{ext}`，正文里以 `assets/{名}` 引用 */
  name: string
}

export async function ebookNoteList(bookId: string): Promise<NoteListResponse> {
  return request({ method: 'POST', url: '/ebook/note/list', data: { book_id: bookId } })
}

export async function ebookNoteRead(bookId: string, name: string): Promise<NoteReadResponse> {
  return request({ method: 'POST', url: '/ebook/note/read', data: { book_id: bookId, name } })
}

export async function ebookNoteCreate(bookId: string, name: string): Promise<NoteNameResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/note/create', data: { book_id: bookId, name } })
}

export async function ebookNoteRename(bookId: string, name: string, newName: string): Promise<NoteNameResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/note/rename', data: { book_id: bookId, name, new_name: newName } })
}

export async function ebookNoteDelete(bookId: string, name: string): Promise<ApiResponse> {
  return requestWithSuccess({ method: 'POST', url: '/ebook/note/delete', data: { book_id: bookId, name } })
}

export async function ebookNoteAssetUpload(bookId: string, blob: Blob, fileName: string): Promise<NoteAssetResponse> {
  const formData = new FormData()
  formData.append('book_id', bookId)
  formData.append('file', blob, fileName)
  return requestWithSuccess<NoteAssetResponse>({
    method: 'POST',
    url: '/ebook/note/asset/upload',
    data: formData,
    headers: { 'Content-Type': 'multipart/form-data' },
  })
}

/** 截图按需读取：<img src> 发不出 POST，只能走这个 GET（鉴权靠同源会话 Cookie） */
export function ebookNoteAssetUrl(bookId: string, name: string): string {
  const params = new URLSearchParams({ book_id: bookId, name })
  return `/api/ebook/note/asset?${params.toString()}`
}

export async function fetchTestPdf(): Promise<ArrayBuffer> {
  const resp = await requestRaw({ url: '/ebook/test_pdf', headers: { 'Content-Type': 'application/json' } })
  return resp.arrayBuffer()
}
