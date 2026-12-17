import type { BookSource } from '@/reader/source'
import { openPdfRange } from '@/reader/pdfRange'

/**
 * 在浏览器端按需区间读取 PDF 并只渲染第一页作为封面图。
 * 返回 JPEG Blob（已限制最大宽度并压缩），失败时返回 null。
 */
export async function renderPdfFirstPageCover(
  source: BookSource,
  maxWidth = 300,
): Promise<Blob | null> {
  let handle: Awaited<ReturnType<typeof openPdfRange>> | null = null
  try {
    handle = await openPdfRange(source, 12)
    const page = await handle.doc.getPage(1)
    const baseViewport = page.getViewport({ scale: 1 })
    const scale = maxWidth / baseViewport.width
    const viewport = page.getViewport({ scale })

    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.ceil(viewport.width))
    canvas.height = Math.max(1, Math.ceil(viewport.height))
    const ctx = canvas.getContext('2d')
    if (!ctx) return null

    await page.render({ canvasContext: ctx, viewport }).promise

    return await new Promise<Blob | null>((resolve) =>
      canvas.toBlob((b) => resolve(b), 'image/jpeg', 0.82),
    )
  } catch {
    return null
  } finally {
    try {
      await handle?.destroy()
    } catch {
      // 释放失败不影响封面结果
    }
  }
}