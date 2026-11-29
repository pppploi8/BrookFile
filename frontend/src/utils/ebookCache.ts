import { requestRaw } from '@/api/system'

const DB_NAME = 'brookfile-ebook'
const DB_VERSION = 1
const STORE_NAME = 'books'

const CACHE_KEY_SEP = '::'

// 缓存只是加速手段：大文件在移动浏览器上可能长时间不回调，甚至写入失败。
// 超时就当「没有缓存 / 没写成」，绝不能把用户卡在加载页。
const READ_TIMEOUT = 5000
const WRITE_TIMEOUT = 20000

function cacheKey(bookId: string, sha256: string): string {
  return `${bookId}${CACHE_KEY_SEP}${sha256}`
}

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION)
    req.onupgradeneeded = () => {
      const db = req.result
      if (!db.objectStoreNames.contains(STORE_NAME)) {
        db.createObjectStore(STORE_NAME)
      }
    }
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

function withTimeout<T>(task: Promise<T>, ms: number, fallback: T, label: string): Promise<T> {
  return new Promise<T>((resolve) => {
    let done = false
    const timer = window.setTimeout(() => {
      if (done) return
      done = true
      console.warn(`[ebook] ${label}超过 ${ms}ms，本次按未命中处理`)
      resolve(fallback)
    }, ms)
    const settle = (value: T): void => {
      if (done) return
      done = true
      window.clearTimeout(timer)
      resolve(value)
    }
    task.then(settle, () => settle(fallback))
  })
}

async function writeCache(bookId: string, sha256: string, data: ArrayBuffer): Promise<void> {
  const db = await openDb()
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, 'readwrite')
    tx.objectStore(STORE_NAME).put(data, cacheKey(bookId, sha256))
    tx.oncomplete = () => { db.close(); resolve() }
    tx.onerror = () => { db.close(); reject(tx.error) }
    tx.onabort = () => { db.close(); reject(tx.error) }
  })
}

async function readCache(bookId: string, sha256: string): Promise<ArrayBuffer | null> {
  const db = await openDb()
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, 'readonly')
    const req = tx.objectStore(STORE_NAME).get(cacheKey(bookId, sha256))
    req.onsuccess = () => { db.close(); resolve(req.result ?? null) }
    req.onerror = () => { db.close(); reject(req.error) }
  })
}

export function cacheBookData(bookId: string, sha256: string, data: ArrayBuffer): Promise<void> {
  return withTimeout(writeCache(bookId, sha256, data), WRITE_TIMEOUT, undefined, '写入缓存')
}

export function getCachedBookData(bookId: string, sha256: string): Promise<ArrayBuffer | null> {
  return withTimeout(readCache(bookId, sha256), READ_TIMEOUT, null, '读取缓存')
}

/** 只查 key 在不在：count 不会把整本书读进内存（书架对每本书都会问一次）。 */
export async function isBookCached(bookId: string, sha256: string): Promise<boolean> {
  try {
    const db = await openDb()
    return await new Promise<boolean>((resolve) => {
      const tx = db.transaction(STORE_NAME, 'readonly')
      const req = tx.objectStore(STORE_NAME).count(cacheKey(bookId, sha256))
      req.onsuccess = () => { db.close(); resolve(req.result > 0) }
      req.onerror = () => { db.close(); resolve(false) }
    })
  } catch {
    return false
  }
}

export async function removeCachedBook(bookId: string): Promise<void> {
  const db = await openDb()
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, 'readwrite')
    const store = tx.objectStore(STORE_NAME)
    const range = IDBKeyRange.bound(`${bookId}${CACHE_KEY_SEP}`, `${bookId}${CACHE_KEY_SEP}\uffff`)
    store.delete(range)
    tx.oncomplete = () => { db.close(); resolve() }
    tx.onerror = () => { db.close(); reject(tx.error) }
  })
}

export async function downloadWithProgress(
  bookId: string,
  onProgress: (loaded: number, total: number) => void,
  signal?: AbortSignal,
): Promise<ArrayBuffer> {
  const resp = await requestRaw({ url: '/ebook/book/download', data: { book_id: bookId }, signal })

  const total = Number(resp.headers.get('content-length') || 0)
  const reader = resp.body?.getReader()
  if (!reader) {
    return resp.arrayBuffer()
  }

  const chunks: Uint8Array[] = []
  let loaded = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    chunks.push(value)
    loaded += value.length
    onProgress(loaded, total)
  }
  const merged = new Uint8Array(loaded)
  let offset = 0
  for (const chunk of chunks) {
    merged.set(chunk, offset)
    offset += chunk.length
  }
  return merged.buffer
}
