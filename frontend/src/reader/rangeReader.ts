import type { BookSource } from './source'

// 流式按需读取的字块大小固定为 128KB；尾块由服务端按文件长度截短。
export const STREAM_BLOCK_SIZE = 131072

// 在固定 128KB 块之上提供任意区间读取，并保留少量最近访问的块做 LRU 缓存。
export class RangeReader {
  private cache = new Map<number, Uint8Array>()
  private inflight = new Map<number, Promise<Uint8Array>>()
  private total: number
  private readonly source: BookSource
  private readonly maxBlocks: number

  constructor(source: BookSource, maxBlocks = 24) {
    this.source = source
    this.maxBlocks = maxBlocks
    this.total = source.size > 0 ? source.size : 0
  }

  get size(): number {
    return this.total
  }

  private put(index: number, data: Uint8Array): void {
    this.cache.delete(index)
    this.cache.set(index, data)
    while (this.cache.size > Math.max(2, this.maxBlocks)) {
      const oldest = this.cache.keys().next().value
      if (oldest === undefined) break
      this.cache.delete(oldest)
    }
  }

  async block(index: number, signal?: AbortSignal): Promise<Uint8Array> {
    if (index < 0) throw new Error('RANGE_INVALID')
    const cached = this.cache.get(index)
    if (cached) {
      this.put(index, cached)
      return cached
    }
    if (this.total > 0 && index * STREAM_BLOCK_SIZE >= this.total) return new Uint8Array(0)
    const pending = this.inflight.get(index)
    if (pending) return pending
    const start = index * STREAM_BLOCK_SIZE
    const task = this.source.readRange(start, STREAM_BLOCK_SIZE, signal).then((res) => {
      if (res.total > 0) this.total = res.total
      const bytes = new Uint8Array(res.data)
      this.put(index, bytes)
      return bytes
    }).finally(() => {
      this.inflight.delete(index)
    })
    this.inflight.set(index, task)
    return task
  }

  async read(start: number, end: number, signal?: AbortSignal): Promise<Uint8Array> {
    if (start < 0 || end < start) throw new Error('RANGE_INVALID')
    if (end === start) return new Uint8Array(0)
    if (this.total <= 0) await this.block(0, signal)
    const limit = this.total > 0 ? Math.min(end, this.total) : end
    const from = Math.min(start, limit)
    if (from >= limit) return new Uint8Array(0)
    const first = Math.floor(from / STREAM_BLOCK_SIZE)
    const last = Math.floor((limit - 1) / STREAM_BLOCK_SIZE)
    const blocks: Uint8Array[] = []
    for (let i = first; i <= last; i++) {
      blocks.push(await this.block(i, signal))
    }
    if (first === last) {
      const base = first * STREAM_BLOCK_SIZE
      return blocks[0]!.subarray(from - base, limit - base)
    }
    const out = new Uint8Array(limit - from)
    let offset = 0
    for (let i = first; i <= last; i++) {
      const block = blocks[i - first]!
      const base = i * STREAM_BLOCK_SIZE
      const s = Math.max(from, base) - base
      const e = Math.min(limit, base + block.byteLength) - base
      if (e > s) {
        const slice = block.subarray(s, e)
        out.set(slice, offset)
        offset += slice.byteLength
      }
    }
    return offset === out.byteLength ? out : out.subarray(0, offset)
  }

  async readExact(start: number, length: number, signal?: AbortSignal): Promise<Uint8Array> {
    return this.read(start, start + length, signal)
  }

  async readAll(signal?: AbortSignal): Promise<Uint8Array> {
    if (this.total <= 0) await this.block(0, signal)
    return this.read(0, this.total, signal)
  }

  clear(): void {
    this.cache.clear()
    this.inflight.clear()
  }
}