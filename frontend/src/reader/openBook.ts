// 打开一本书的唯一入口：校验源文件并创建按需流式数据源。
// 不再整本下载或写本地缓存；阅读引擎按 128KB 块向服务端请求所需片段。

import { ebookBookMeta, type BookMetaResponse, type SourceStatus } from '../../apps/ebooks/src/ebook'
import { createBookSource, type BookSource } from './source'

export type OpenBookResult =
  /** 可以开始阅读；source 为按需流式数据源 */
  | { kind: 'ready'; meta: BookMetaResponse; source: BookSource }
  /** 源文件有问题（被删 / 被替换），此时拿不到内容 */
  | { kind: 'source'; meta: BookMetaResponse; status: SourceStatus }
  /** 元数据都没取到 */
  | { kind: 'failed'; code: string }

export async function openBook(bookId: string): Promise<OpenBookResult> {
  const meta = await ebookBookMeta(bookId)
  if (!meta.success) return { kind: 'failed', code: meta.fail_code ?? 'LOAD_FAILED' }
  if (meta.source_status !== 'ok') {
    return { kind: 'source', meta, status: meta.source_status }
  }
  try {
    const source = createBookSource(bookId, meta.book.read_size || meta.book.file_size || 0)
    return { kind: 'ready', meta, source }
  } catch (e) {
    return { kind: 'failed', code: (e as { fail_code?: string })?.fail_code ?? 'LOAD_FAILED' }
  }
}