import { ffmpegRuntime, type MediaInfo } from './ffmpeg'

const WINDOW_SECONDS = 20
const AHEAD_SECONDS = 45
const PRELOAD_WINDOWS = 3

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

export interface StreamOptions {
  url: string
  size: number
  info: MediaInfo
  video: HTMLVideoElement
  encode: boolean
  single: boolean
  mime: string
  onError?: (error: unknown) => void
}

export class WasmStream {
  private mediaSource: MediaSource | null = null
  private buffer: SourceBuffer | null = null
  private queue: Uint8Array[] = []
  private generation = 0
  private objectUrl = ''
  private waiters: Array<() => void> = []
  private failHandler: ((error: unknown) => void) | null = null
  private firstDone: (() => void) | null = null

  constructor(private readonly options: StreamOptions) {}

  get duration(): number {
    return this.options.info.duration
  }

  get single(): boolean {
    return this.options.single
  }

  private get video(): HTMLVideoElement {
    return this.options.video
  }

  async start(at = 0): Promise<void> {
    const generation = ++this.generation
    const source = new MediaSource()
    this.mediaSource = source
    this.objectUrl = URL.createObjectURL(source)
    this.video.src = this.objectUrl
    await new Promise<void>((resolve) => {
      source.addEventListener('sourceopen', () => resolve(), { once: true })
    })
    if (generation !== this.generation) return
    const buffer = source.addSourceBuffer(this.options.mime)
    buffer.mode = 'segments'
    buffer.addEventListener('updateend', () => {
      this.flush()
      this.settle()
    })
    this.buffer = buffer
    if (this.options.info.duration > 0) {
      try {
        source.duration = this.options.info.duration
      } catch {
        // 时长写入失败时由分片自然增长
      }
    }
    const ready = new Promise<void>((resolve) => {
      this.firstDone = resolve
    })
    if (at > 0) {
      try {
        this.video.currentTime = at
      } catch {
        // 起播位置设置失败时从头播放
      }
    }
    void this.pump(at, generation)
    await Promise.race([ready, sleep(15000)])
  }

  private fail(error: unknown): void {
    if (this.failHandler) return
    this.failHandler = this.options.onError || null
    this.failHandler?.(error)
  }

  private enqueue(chunk: Uint8Array): void {
    this.queue.push(chunk)
    this.flush()
  }

  private flush(): void {
    const buffer = this.buffer
    if (!buffer || buffer.updating || !this.queue.length) return
    const chunk = this.queue.shift()
    if (!chunk) return
    try {
      buffer.appendBuffer(chunk as unknown as BufferSource)
    } catch (error) {
      this.fail(error)
    }
  }

  private settle(): void {
    const buffer = this.buffer
    if (!buffer || buffer.updating || this.queue.length) return
    const waiters = this.waiters
    this.waiters = []
    for (const resolve of waiters) resolve()
  }

  private drain(): Promise<void> {
    const buffer = this.buffer
    if (!buffer) return Promise.resolve()
    if (!buffer.updating && !this.queue.length) return Promise.resolve()
    return new Promise((resolve) => this.waiters.push(resolve))
  }

  private bufferedEnd(): number {
    const buffer = this.buffer
    if (!buffer || !buffer.buffered.length) return 0
    return buffer.buffered.end(buffer.buffered.length - 1)
  }

  private async waitRoom(start: number, generation: number): Promise<void> {
    for (;;) {
      if (generation !== this.generation) return
      const end = this.bufferedEnd()
      const now = this.video.currentTime || 0
      const preload = start + WINDOW_SECONDS * PRELOAD_WINDOWS
      if (end < now + AHEAD_SECONDS || end < preload) return
      await sleep(250)
    }
  }

  private async pump(start: number, generation: number): Promise<void> {
    const { url, size, encode, info } = this.options
    const total = info.duration
    let cursor = Math.max(0, start)
    let first = true
    let empty = 0
    try {
      if (this.options.single) {
        if (!this.buffer) return
        this.buffer.timestampOffset = 0
        await ffmpegRuntime.window({ url, size, start: 0, length: 0, encode }, (chunk) => this.enqueue(chunk))
        await this.drain()
        if (generation !== this.generation) return
        this.firstDone?.()
        this.firstDone = null
        this.finish()
        return
      }
      while (generation === this.generation) {
        if (total > 0 && cursor >= total - 0.1) {
          this.finish()
          return
        }
        await this.waitRoom(start, generation)
        if (generation !== this.generation) return
        if (!this.buffer) return
        const previous = this.bufferedEnd()
        this.buffer.timestampOffset = cursor
        await ffmpegRuntime.window({ url, size, start: cursor, length: WINDOW_SECONDS, encode }, (chunk) =>
          this.enqueue(chunk),
        )
        await this.drain()
        if (generation !== this.generation) return
        const produced = this.bufferedEnd()
        if (first) {
          first = false
          this.firstDone?.()
          this.firstDone = null
          const buffered = this.buffer?.buffered
          const from = buffered && buffered.length ? buffered.start(0) : start
          const target = Math.max(start, from) + 0.02
          if (Math.abs(this.video.currentTime - target) > 0.2) {
            try {
              this.video.currentTime = target
            } catch (error) {
            }
          }
        }
        if (produced > previous + 0.05) cursor = produced
        else {
          empty += 1
          cursor += WINDOW_SECONDS
          if (empty >= 3) {
            this.finish()
            return
          }
          continue
        }
        empty = 0
      }
    } catch (error) {
      if (generation === this.generation) this.fail(error)
    }
  }

  private finish(): void {
    const source = this.mediaSource
    setTimeout(() => {
      if (!source || source.readyState !== 'open') return
      try {
        source.endOfStream()
      } catch {
        // 结束标记失败时由浏览器自然结束
      }
    }, 200)
  }

  async seek(at: number): Promise<void> {
    const target = Math.max(0, Math.min(at, this.options.info.duration || at))
    this.generation += 1
    this.teardown()
    await ffmpegRuntime.restart()
    await this.start(target)
  }

  private teardown(): void {
    const buffer = this.buffer
    if (buffer) {
      try {
        if (buffer.updating) buffer.abort()
      } catch {
        // 缓冲已分离
      }
    }
    this.buffer = null
    this.queue = []
    this.waiters = []
    const source = this.mediaSource
    this.mediaSource = null
    if (source && source.readyState === 'open') {
      try {
        source.endOfStream()
      } catch {
        // 结束标记失败时忽略
      }
    }
    this.video.removeAttribute('src')
    this.video.load()
    if (this.objectUrl) {
      URL.revokeObjectURL(this.objectUrl)
      this.objectUrl = ''
    }
  }

  destroy(): void {
    this.generation += 1
    this.teardown()
  }
}
