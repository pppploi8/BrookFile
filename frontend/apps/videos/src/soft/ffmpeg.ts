import FfmpegWorker from './ffmpeg-worker?worker&inline'

export interface MediaInfo {
  duration: number
  video: { codec: string; width: number; height: number } | null
  audio: { codec: string } | null
}

export interface FrameResult {
  bytes: Uint8Array | null
  code: number
  logs: string[]
  elapsed: number
  stats: Record<string, number>
}

export interface WindowTask {
  url: string
  size: number
  start: number
  length: number
  encode: boolean
}

declare const __FFMPEG_JS__: string
declare const __FFMPEG_WASM__: string

type ProgressHandler = (percent: number) => void

const WASM_HINT = 32232419
const CORE_CACHE = 'bf-ffmpeg-core-v1'
const coreUrl = new URL(`ffmpeg-core/${__FFMPEG_JS__}`, document.baseURI).href
const wasmUrl = new URL(`ffmpeg-core/${__FFMPEG_WASM__}`, document.baseURI).href

function concat(chunks: Uint8Array[], total: number): Uint8Array {
  const merged = new Uint8Array(total)
  let offset = 0
  for (const chunk of chunks) {
    merged.set(chunk, offset)
    offset += chunk.length
  }
  return merged
}

async function download(url: string, onProgress: ProgressHandler): Promise<Blob> {
  const response = await fetch(url)
  if (!response.ok) throw new Error('CORE_FETCH_FAILED')
  const total = Number(response.headers.get('content-length')) || WASM_HINT
  if (!response.body) {
    const buffer = await response.arrayBuffer()
    onProgress(100)
    return new Blob([buffer], { type: 'application/wasm' })
  }
  const reader = response.body.getReader()
  const chunks: Uint8Array[] = []
  let loaded = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    if (value) {
      chunks.push(value)
      loaded += value.length
      onProgress(Math.min(96, Math.round((loaded / total) * 96)))
    }
  }
  return new Blob([concat(chunks, loaded)], { type: 'application/wasm' })
}

async function coreBlobLoad(): Promise<Blob> {
  let cache: Cache | null = null
  try {
    if (typeof caches !== 'undefined') cache = await caches.open(CORE_CACHE)
  } catch {
    cache = null
  }
  const key = new Request(wasmUrl)
  if (cache) {
    const hit = await cache.match(key)
    if (hit) {
      notifyProgress(100)
      return await hit.blob()
    }
  }
  const blob = await download(wasmUrl, notifyProgress)
  if (cache) {
    try {
      await cache.put(key, new Response(blob))
    } catch {
      // 配额不足时退化为每次重新拉取
    }
  }
  return blob
}

export async function coreCached(): Promise<boolean> {
  try {
    if (typeof caches === 'undefined') return false
    const cache = await caches.open(CORE_CACHE)
    return !!(await cache.match(new Request(wasmUrl)))
  } catch {
    return false
  }
}

export function coreEnv(): { secure: boolean; storage: boolean } {
  let storage = false
  try {
    storage = typeof caches !== 'undefined'
  } catch {
    storage = false
  }
  return { secure: window.isSecureContext, storage }
}

function absolute(url: string): string {
  return new URL(url, document.baseURI).href
}

const progressListeners = new Set<ProgressHandler>()
let coreBlob: Promise<Blob> | null = null

export function onCoreProgress(handler: ProgressHandler): () => void {
  progressListeners.add(handler)
  return () => progressListeners.delete(handler)
}

function notifyProgress(percent: number): void {
  for (const handler of progressListeners) handler(percent)
}

class FfmpegRuntime {
  private worker: Worker | null = null
  private booted = false
  private booting: Promise<void> | null = null
  private taskId = 0
  private seq = 0
  private replies = new Map<number, (message: any) => void>()
  private streams = new Map<number, (chunk: Uint8Array) => void>()

  constructor(private readonly name: string) {}

  get loaded(): boolean {
    return this.booted
  }

  private spawn(): void {
    const worker = new FfmpegWorker()
    worker.onmessage = (event: MessageEvent) => {
      const message = event.data || {}
      if (message.kind === 'chunk') {
        this.streams.get(message.seq)?.(message.chunk)
        return
      }
      if (message.kind === 'fail') {
        this.streams.delete(message.seq)
      }
      if (message.kind === 'frameEmpty') {
      }
      const handler = this.replies.get(message.id)
      if (handler && message.kind !== 'chunk') {
        this.replies.delete(message.id)
        handler(message)
      }
    }
    worker.onerror = () => {
      this.booted = false
    }
    this.worker = worker
  }

  private send(message: Record<string, unknown>, transfer: Transferable[] = []): number {
    const id = ++this.taskId
    this.worker?.postMessage({ ...message, id }, transfer)
    return id
  }

  private await(id: number): Promise<any> {
    return new Promise((resolve) => this.replies.set(id, resolve))
  }

  async load(): Promise<void> {
    if (this.booted) return
    if (!this.booting) {
      this.booting = (async () => {
        notifyProgress(0)
        if (!coreBlob) coreBlob = coreBlobLoad()
        const blob = await coreBlob
        const blobUrl = URL.createObjectURL(blob)
        if (!this.worker) this.spawn()
        const reply = this.await(this.send({ cmd: 'boot', coreUrl, wasmUrl: blobUrl }))
        const message = await reply
        if (message.kind !== 'ready') throw new Error(`CORE_BOOT_FAILED:${this.name}`)
        this.booted = true
        notifyProgress(100)
      })().finally(() => {
        this.booting = null
      })
    }
    return this.booting
  }

  private async call(message: Record<string, unknown>): Promise<any> {
    await this.load()
    const reply = this.await(this.send(message))
    return reply
  }

  async probe(url: string, size: number): Promise<MediaInfo> {
    const message = await this.call({ cmd: 'probe', url: absolute(url), size })
    if (message.kind !== 'probe') throw new Error(message.message || 'PROBE_FAILED')
    if (message.logs && message.logs.length) {
    }
    return message.info as MediaInfo
  }

  async frame(url: string, size: number, at: number): Promise<FrameResult> {
    const message = await this.call({ cmd: 'frame', url: absolute(url), size, at })
    if (message.kind !== 'frame') {
      return { bytes: null, code: -1, logs: [String(message.message || 'FRAME_FAILED')], elapsed: 0, stats: {} }
    }
    return {
      bytes: message.bytes ? new Uint8Array(message.bytes) : null,
      code: Number(message.code) || 0,
      logs: Array.isArray(message.logs) ? message.logs.map(String) : [],
      elapsed: Number(message.elapsed) || 0,
      stats: (message.stats || {}) as Record<string, number>,
    }
  }

  async window(task: WindowTask, onChunk: (chunk: Uint8Array) => void): Promise<number> {
    await this.load()
    const seq = ++this.seq
    this.streams.set(seq, onChunk)
    const reply = this.await(this.send({ cmd: 'window', seq, ...task, url: absolute(task.url) }))
    const message = await reply
    this.streams.delete(seq)
    if (message.kind !== 'window') throw new Error(message.message || 'WINDOW_FAILED')
    return Number(message.code) || 0
  }

  async restart(): Promise<void> {
    this.abort()
    await this.load()
  }

  abort(): void {
    this.worker?.terminate()
    this.worker = null
    this.booted = false
    for (const [id, resolve] of this.replies) {
      this.replies.delete(id)
      resolve({ kind: 'fail', message: 'ABORTED' })
    }
    this.streams.clear()
  }
}

export const ffmpegRuntime = new FfmpegRuntime('play')
export const thumbRuntime = new FfmpegRuntime('thumb')
