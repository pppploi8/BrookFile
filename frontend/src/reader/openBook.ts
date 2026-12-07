// 打开一本书的唯一入口：校验源文件、命中本地缓存、必要时下载并写缓存。
//
// 书架页与阅读页都要走这条流程，只是结果画成不同的界面（弹窗 / 全屏进度页），
// 所以判断与下载放在这里，两处都不再各写一遍。

import { ebookBookMeta, type BookMetaResponse, type SourceStatus } from '../../apps/ebooks/src/ebook'
import { cacheBookData, downloadWithProgress, getCachedBookData } from '@/utils/ebookCache'

export type OpenBookResult =
  /** 可以开始阅读；`data` 是书的完整内容（缓存命中或刚下载） */
  | { kind: 'ready'; meta: BookMetaResponse; data: ArrayBuffer }
  /** 源文件有问题（被删 / 被替换），此时拿不到内容 */
  | { kind: 'source'; meta: BookMetaResponse; status: SourceStatus }
  /** 元数据都没取到 */
  | { kind: 'failed'; code: string }

export interface OpenBookOptions {
  /** 缓存没命中、即将开始下载（界面可在此切到下载进度） */
  onDownloadStart?: () => void
  onProgress?: (loaded: number, total: number) => void
  signal?: AbortSignal
}

// 书架下载完立刻跳阅读页，此时 IndexedDB 未必可读（写入还在提交 / 写入失败）。
// 把刚下载的数据直接交给同一次会话的阅读页，既不重复下载，也不会因缓存异常打不开。
// 只留最近一本，消费一次即清，避免整本书常驻内存。
let handoff: { bookId: string; sha256: string; data: ArrayBuffer } | null = null

export async function openBook(bookId: string, opts: OpenBookOptions = {}): Promise<OpenBookResult> {
  const meta = await ebookBookMeta(bookId)
  if (!meta.success) return { kind: 'failed', code: meta.fail_code ?? 'LOAD_FAILED' }
  if (meta.source_status !== 'ok') {
    return { kind: 'source', meta, status: meta.source_status }
  }

  if (handoff?.bookId === bookId && handoff.sha256 === meta.book.sha256) {
    const data = handoff.data
    handoff = null
    return { kind: 'ready', meta, data }
  }

  const cached = await getCachedBookData(bookId, meta.book.sha256)
  if (cached) return { kind: 'ready', meta, data: cached }

  // 取消由调用方按 AbortError 处理；这里不吞，避免把「用户取消」当成下载失败
  opts.onDownloadStart?.()
  const data = await downloadWithProgress(
    bookId,
    (loaded, total) => opts.onProgress?.(loaded, total),
    opts.signal,
    meta.book.file_size,
  )
  handoff = { bookId, sha256: meta.book.sha256, data }
  // 写缓存只是为了让下次打开更快（大文件在部分浏览器上会失败或很慢），
  // 失败不能让用户打不开书：数据已经在内存里，直接进阅读器，下次再缓存。
  try {
    await cacheBookData(bookId, meta.book.sha256, data)
  } catch (e) {
    console.warn('[ebook] 本地缓存写入失败，本次仍继续打开', e)
  }
  return { kind: 'ready', meta, data }
}
