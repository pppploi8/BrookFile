const LEGACY_DB_NAME = 'brookfile-ebook'

let cleanupStarted = false

// 旧版本把整本书写进 IndexedDB（brookfile-ebook）做全量缓存。
// 升级后不再使用本地整书缓存，启动时删除旧库释放浏览器空间。
export function cleanupLegacyEbookCache(): void {
  if (cleanupStarted || typeof indexedDB === 'undefined') return
  cleanupStarted = true
  let attempts = 0
  const schedule = (delay: number) => {
    window.setTimeout(() => {
      if (attempts++ > 12) return
      try {
        const req = indexedDB.deleteDatabase(LEGACY_DB_NAME)
        req.onblocked = () => schedule(2000)
        req.onerror = () => schedule(2000)
      } catch {
        // 浏览器不支持或隐私模式禁用 IndexedDB 时无需处理
      }
    }, delay)
  }
  schedule(0)
}