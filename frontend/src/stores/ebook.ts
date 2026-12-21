import { defineStore } from 'pinia'
import { ref } from 'vue'
import {
  ebookShelfList,
  ebookShelfAdd,
  ebookShelfRemove,
  ebookShelfRelink,
  ebookScanDiscover,
  ebookScanProgress,
  ebookCategoryAdd,
  ebookCategoryRename,
  ebookCategoryRemove,
  ebookCategoryMoveBook,
  ebookProgressSave,
  ebookProgressGet,
  ebookBookmarkAdd,
  ebookBookmarkList,
  ebookBookmarkRemove,
  type ShelfBook,
  type ShelfCategory,
  type ScanProgressResponse,
} from '../../apps/ebooks/src/ebook'

export const useEbookStore = defineStore('ebook', () => {
  const books = ref<ShelfBook[]>([])
  const categories = ref<ShelfCategory[]>([])
  const loaded = ref(false)

  async function loadShelf() {
    const resp = await ebookShelfList()
    if (resp.success) {
      books.value = resp.books
      categories.value = resp.categories
      loaded.value = true
    }
  }

  async function addBooks(items: { path: string }[]) {
    const resp = await ebookShelfAdd(items)
    if (resp.success) {
      await loadShelf()
    }
    return resp
  }

  async function removeBook(bookId: string) {
    await ebookShelfRemove(bookId)
    await loadShelf()
  }

  async function relinkBook(bookId: string, newPath?: string) {
    const resp = await ebookShelfRelink(bookId, newPath)
    await loadShelf()
    return resp
  }

  async function discoverDirectory(path: string) {
    return await ebookScanDiscover(path)
  }

  /** 等一批元数据扫描结束；带进度回调时可直接驱动界面，不必再写一份轮询 */
  async function waitForScan(
    batchId: string,
    onProgress?: (p: ScanProgressResponse) => void,
    timeout = 120,
  ): Promise<ScanProgressResponse | null> {
    const deadline = Date.now() + timeout * 1000
    for (;;) {
      const resp = await ebookScanProgress(batchId)
      onProgress?.(resp)
      if (!resp.is_running) return resp
      if (Date.now() > deadline) return resp
      await new Promise((r) => setTimeout(r, 500))
    }
  }

  async function addCategory(name: string) {
    const resp = await ebookCategoryAdd(name)
    if (resp.success) {
      await loadShelf()
    }
    return resp
  }

  async function renameCategory(id: string, name: string) {
    await ebookCategoryRename(id, name)
    await loadShelf()
  }

  async function removeCategory(id: string) {
    await ebookCategoryRemove(id)
    await loadShelf()
  }

  async function moveBook(bookId: string, categoryId: string | null) {
    await ebookCategoryMoveBook(bookId, categoryId)
    await loadShelf()
  }

  async function saveProgress(
    bookId: string,
    slot: number,
    contentCoord: string,
    summary: string | null,
    updatedAtMs: number,
    clientId: string,
  ) {
    return await ebookProgressSave(bookId, slot, contentCoord, summary, updatedAtMs, clientId)
  }

  async function getProgress(bookId: string) {
    return await ebookProgressGet(bookId)
  }

  async function addBookmark(bookId: string, contentCoord: string, summary: string | null) {
    return await ebookBookmarkAdd(bookId, contentCoord, summary)
  }

  async function listBookmarks(bookId: string) {
    return await ebookBookmarkList(bookId)
  }

  async function removeBookmark(id: string) {
    await ebookBookmarkRemove(id)
  }

  return {
    books,
    categories,
    loaded,
    loadShelf,
    addBooks,
    removeBook,
    relinkBook,
    discoverDirectory,
    waitForScan,
    addCategory,
    renameCategory,
    removeCategory,
    moveBook,
    saveProgress,
    getProgress,
    addBookmark,
    listBookmarks,
    removeBookmark,
  }
})
