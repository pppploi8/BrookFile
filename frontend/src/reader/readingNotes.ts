// 阅读笔记的数据访问层。
// 存储落点是电子书数据目录内的 notes/{book_id}/：一篇笔记一个 .md；截图不内联 base64，
// 而是作为独立文件落在同级的 assets/ 下，正文只留短引用 `assets/{名}`。
// 正文的写入由 /ws/note 的实时同步负责，因此这里没有「保存」接口。
import {
  ebookNoteAssetUpload,
  ebookNoteAssetUrl,
  ebookNoteCreate,
  ebookNoteDelete,
  ebookNoteList,
  ebookNoteRead,
  ebookNoteRename,
} from '../../apps/ebooks/src/ebook'

export interface ReadingNote {
  name: string
  title: string
  updatedAt: number
  size: number
}

/** 新建笔记的默认名字：yyyy-MM-dd HH-mm（被占用时由调用方留空） */
export function defaultNoteName(): string {
  const d = new Date()
  const p = (n: number): string => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}-${p(d.getMinutes())}`
}

export async function listReadingNotes(bookId: string): Promise<ReadingNote[]> {
  const res = await ebookNoteList(bookId)
  return (res.notes ?? []).map((n) => ({
    name: n.name,
    title: n.title,
    updatedAt: n.updated_at,
    size: n.size,
  }))
}

export async function readReadingNote(bookId: string, name: string): Promise<string> {
  const res = await ebookNoteRead(bookId, name)
  return res.content ?? ''
}

/** 新建只收名字，先建空文件（ws 要求文件已存在）；重名由后端以 NOTE_ALREADY_EXISTS 拒绝 */
export async function createReadingNote(
  bookId: string,
  name: string,
): Promise<{ name: string; title: string }> {
  const res = await ebookNoteCreate(bookId, name)
  return { name: res.name, title: res.title }
}

export async function renameReadingNote(
  bookId: string,
  name: string,
  newName: string,
): Promise<{ name: string; title: string }> {
  const res = await ebookNoteRename(bookId, name, newName)
  return { name: res.name, title: res.title }
}

export async function deleteReadingNote(bookId: string, name: string): Promise<void> {
  await ebookNoteDelete(bookId, name)
}

/** 上传一张截图，返回可供正文引用的资产名；失败返回 null（此时不应写入引用） */
export async function uploadReadingNoteAsset(bookId: string, dataUrl: string): Promise<string | null> {
  if (!dataUrl) return null
  const comma = dataUrl.indexOf(',')
  if (comma < 0) return null
  const meta = dataUrl.slice(5, comma)
  const mime = meta.split(';')[0] || 'image/png'
  try {
    const payload = meta.includes(';base64')
      ? atob(dataUrl.slice(comma + 1))
      : decodeURIComponent(dataUrl.slice(comma + 1))
    const bytes = new Uint8Array(payload.length)
    for (let i = 0; i < payload.length; i++) bytes[i] = payload.charCodeAt(i)
    // 后端按字节内容寻址（sha256 前 16 位），文件名只是 multipart 的载体
    const ext = mime === 'image/jpeg' ? 'jpg' : 'png'
    const res = await ebookNoteAssetUpload(bookId, new Blob([bytes], { type: mime }), `shot.${ext}`)
    return res.name
  } catch {
    return null
  }
}

/** 正文里的 `assets/{名}` 引用 → 可访问 URL（`<img src>` 只能走 GET） */
export function resolveReadingNoteAsset(bookId: string, name: string): string | null {
  if (!name) return null
  return ebookNoteAssetUrl(bookId, name)
}
