export interface RangeReadResult {
  data: ArrayBuffer
  offset: number
  total: number
}

export interface BookSource {
  readonly bookId: string
  readonly size: number
  readRange(offset: number, length: number, signal?: AbortSignal): Promise<RangeReadResult>
}

export function createBookSource(bookId: string, expectedSize = 0): BookSource {
  const bf = (window as any).bf
  if (!bf || typeof bf.openFile !== 'function') {
    throw Object.assign(new Error('APP_FILE_API_UNSUPPORTED'), { fail_code: 'APP_FILE_API_UNSUPPORTED' })
  }
  const handle = bf.openFile('downloadBook', { bookId }, expectedSize > 0 ? { expectedSize } : {})
  return {
    bookId,
    get size(): number {
      return Math.max(0, Number(handle.size) || expectedSize || 0)
    },
    readRange(offset: number, length: number, signal?: AbortSignal): Promise<RangeReadResult> {
      return handle.read(offset, length, signal ? { signal } : {}) as Promise<RangeReadResult>
    },
  }
}