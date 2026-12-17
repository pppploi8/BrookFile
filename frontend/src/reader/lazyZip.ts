import { RangeReader } from './rangeReader'

interface ZipEntry {
  name: string
  method: number
  compSize: number
  uncompSize: number
  localOffset: number
}

const TEXT_CACHE_LIMIT = 12

// 按需读取的 ZIP 解析器：只读取尾部中央目录和当前需要的条目，
// 网络层走固定 128KB 块的 RangeReader，不把整本 EPUB 载入内存。
export class LazyZip {
  private entries = new Map<string, ZipEntry>()
  private cache = new Map<string, Uint8Array>()
  private cachedBytes = 0
  private readonly reader: RangeReader

  constructor(reader: RangeReader) {
    this.reader = reader
  }

  get size(): number {
    return this.reader.size
  }

  async init(): Promise<number> {
    const size = this.reader.size
    if (size <= 0) throw new Error('EPUB_EMPTY')
    const tailLen = Math.min(size, 65557)
    const tail = await this.reader.read(size - tailLen, size)
    const dv = new DataView(tail.buffer, tail.byteOffset, tail.byteLength)
    let eocd = -1
    for (let i = tail.length - 22; i >= 0; i--) {
      if (dv.getUint32(i, true) === 0x06054b50) {
        eocd = i
        break
      }
    }
    if (eocd < 0) throw new Error('EPUB_INVALID_ZIP')
    const totalEntries = dv.getUint16(eocd + 10, true)
    const cdSize = dv.getUint32(eocd + 12, true)
    const cdOffset = dv.getUint32(eocd + 16, true)
    if (totalEntries === 0xffff || cdOffset === 0xffffffff) throw new Error('EPUB_ZIP64_UNSUPPORTED')
    const cd = await this.reader.read(cdOffset, cdOffset + cdSize)
    const cdv = new DataView(cd.buffer, cd.byteOffset, cd.byteLength)
    let p = 0
    const decoder = new TextDecoder('utf-8')
    for (let i = 0; i < totalEntries; i++) {
      if (p + 46 > cd.length || cdv.getUint32(p, true) !== 0x02014b50) throw new Error('EPUB_INVALID_CENTRAL_DIR')
      const method = cdv.getUint16(p + 10, true)
      const compSize = cdv.getUint32(p + 20, true)
      const uncompSize = cdv.getUint32(p + 24, true)
      const nameLen = cdv.getUint16(p + 28, true)
      const extraLen = cdv.getUint16(p + 30, true)
      const commentLen = cdv.getUint16(p + 32, true)
      const localOffset = cdv.getUint32(p + 42, true)
      const name = decoder.decode(cd.subarray(p + 46, p + 46 + nameLen))
      this.entries.set(name, { name, method, compSize, uncompSize, localOffset })
      p += 46 + nameLen + extraLen + commentLen
    }
    return this.entries.size
  }

  private putCache(name: string, bytes: Uint8Array): void {
    const existing = this.cache.get(name)
    if (existing) this.cachedBytes -= existing.byteLength
    this.cache.delete(name)
    this.cache.set(name, bytes)
    this.cachedBytes += bytes.byteLength
    while (this.cache.size > TEXT_CACHE_LIMIT || this.cachedBytes > 16 * 1024 * 1024) {
      const oldest = this.cache.keys().next().value
      if (oldest === undefined || oldest === name) break
      const old = this.cache.get(oldest)
      if (old) this.cachedBytes -= old.byteLength
      this.cache.delete(oldest)
    }
  }

  has(name: string): boolean {
    return this.findEntry(name) !== null
  }

  private findEntry(name: string): ZipEntry | null {
    const clean = (String(name || '').split('#')[0] ?? '').split('?')[0]!.replace(/^\/+/, '').replace(/^\.\//, '')
    const direct = this.entries.get(clean)
    if (direct) return direct
    try {
      const decoded = decodeURIComponent(clean)
      const hit = this.entries.get(decoded)
      if (hit) return hit
    } catch {
      // 保留原始名字继续尝试
    }
    return null
  }

  async readEntry(name: string): Promise<Uint8Array> {
    const entry = this.findEntry(name)
    if (!entry) throw new Error('EPUB_ENTRY_NOT_FOUND:' + name)
    const cached = this.cache.get(entry.name)
    if (cached) {
      this.putCache(entry.name, cached)
      return cached
    }
    const header = await this.reader.read(entry.localOffset, entry.localOffset + 30)
    if (header.byteLength < 30) throw new Error('EPUB_INVALID_LOCAL_HEADER')
    const lv = new DataView(header.buffer, header.byteOffset, header.byteLength)
    if (lv.getUint32(0, true) !== 0x04034b50) throw new Error('EPUB_INVALID_LOCAL_HEADER')
    const nameLen = lv.getUint16(26, true)
    const extraLen = lv.getUint16(28, true)
    const dataStart = entry.localOffset + 30 + nameLen + extraLen
    const comp = await this.reader.read(dataStart, dataStart + entry.compSize)
    let out: Uint8Array
    if (entry.method === 0) {
      out = comp
    } else if (entry.method === 8) {
      const copy = new Uint8Array(comp.byteLength)
      copy.set(comp)
      const stream = new Blob([copy.buffer as ArrayBuffer]).stream().pipeThrough(new DecompressionStream('deflate-raw'))
      out = new Uint8Array(await new Response(stream).arrayBuffer())
    } else {
      throw new Error('EPUB_ZIP_METHOD_UNSUPPORTED:' + entry.method)
    }
    if (entry.uncompSize > 0 && out.byteLength !== entry.uncompSize) {
      throw new Error('EPUB_ENTRY_SIZE_MISMATCH:' + name)
    }
    this.putCache(entry.name, out)
    return out
  }

  destroy(): void {
    this.entries.clear()
    this.cache.clear()
    this.cachedBytes = 0
    this.reader.clear()
  }
}