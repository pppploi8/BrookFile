import * as pdfjsLib from 'pdfjs-dist'
import PdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
import type { PDFDocumentProxy } from 'pdfjs-dist'

// 复用 reader 的 pdf.js 初始化方式（Vite 将 worker 作为静态资源处理）。
pdfjsLib.GlobalWorkerOptions.workerSrc = PdfWorker

/**
 * 在浏览器端把 PDF 第一页渲染成压缩后的封面图。
 * 返回 JPEG Blob（已限制最大宽度并压缩），失败时返回 null。
 * 这样 PDF 封面无需后端依赖任何原生库，统一由前端生成后回传。
 */
export async function renderPdfFirstPageCover(
  buf: ArrayBuffer,
  maxWidth = 300,
): Promise<Blob | null> {
  // pdf.js 的文档对象持有整份 PDF 与 worker，不释放会按渲染次数累积内存
  // pdf.js 会把传入数据的底层 ArrayBuffer transfer 到 worker（原 buffer 被 detach 成 0 字节）。
  // 必须给它一份副本，否则调用方手里的书数据会被悄悄清空，第二次使用必然失败。
  let doc: PDFDocumentProxy | null = null
  try {
    doc = await pdfjsLib.getDocument({ data: new Uint8Array(buf.slice(0)) }).promise
    const page = await doc.getPage(1)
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
      await doc?.destroy()
    } catch {
      // 释放失败不影响封面结果
    }
  }
}
