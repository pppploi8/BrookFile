import * as pdfjsLib from 'pdfjs-dist'
import PdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
import type { PDFDocumentProxy, PDFDocumentLoadingTask } from 'pdfjs-dist'
import { RangeReader, STREAM_BLOCK_SIZE } from './rangeReader'
import type { BookSource } from './source'

pdfjsLib.GlobalWorkerOptions.workerSrc = PdfWorker

class RangePdfTransport extends pdfjsLib.PDFDataRangeTransport {
  private controller = new AbortController()
  private readonly reader: RangeReader

  constructor(length: number, reader: RangeReader) {
    super(length, null)
    this.reader = reader
  }

  requestDataRange(begin: number, end: number): void {
    this.reader.read(begin, end, this.controller.signal).then((chunk) => {
      if (!this.controller.signal.aborted) this.onDataRange(begin, chunk)
    }).catch(() => {
      if (!this.controller.signal.aborted) this.onDataRange(begin, new Uint8Array(0))
    })
  }

  abort(): void {
    this.controller.abort()
  }
}

export interface PdfRangeDocument {
  doc: PDFDocumentProxy
  reader: RangeReader
  loadingTask: PDFDocumentLoadingTask
  destroy(): Promise<void>
}

export async function openPdfRange(source: BookSource, maxBlocks = 24): Promise<PdfRangeDocument> {
  const reader = new RangeReader(source, maxBlocks)
  if (reader.size <= 0) await reader.block(0)
  const transport = new RangePdfTransport(reader.size, reader)
  const loadingTask = pdfjsLib.getDocument({
    range: transport,
    rangeChunkSize: STREAM_BLOCK_SIZE,
    disableAutoFetch: true,
    disableStream: true,
  })
  const doc = await loadingTask.promise
  return {
    doc,
    reader,
    loadingTask,
    async destroy(): Promise<void> {
      transport.abort()
      try {
        await loadingTask.destroy()
      } catch {
        // 文档已经释放时忽略
      }
      reader.clear()
    },
  }
}