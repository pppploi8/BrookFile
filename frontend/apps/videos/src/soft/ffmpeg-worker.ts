/* ffmpeg-core worker：自定义 Emscripten 设备实现 Range 流式输入与分片输出 */

declare function importScripts(...urls: string[]): void
declare const createFFmpegCore: (options: Record<string, unknown>) => Promise<any>

const scope = self as unknown as {
  postMessage: (message: unknown, transfer?: Transferable[]) => void
  onmessage: ((event: MessageEvent) => void) | null
}

const BLOCK_SIZE = 1 << 20
const MAX_BLOCKS = 6

let core: any = null
let inputUrl = ''
let inputSize = 0
let logged = false
const blocks = new Map<number, Uint8Array>()
const recent: number[] = []
const io = { requests: 0, bytes: 0, ms: 0, lastStart: 0, lastBytes: 0 }

function resetIo(): void {
  io.requests = 0
  io.bytes = 0
  io.ms = 0
  io.lastStart = 0
  io.lastBytes = 0
}

function ioStats(): Record<string, number> {
  return {
    requests: io.requests,
    bytes: io.bytes,
    ms: Math.round(io.ms),
    lastStart: io.lastStart,
    lastBytes: io.lastBytes,
  }
}

function post(kind: string, payload: Record<string, unknown> = {}, transfer?: Transferable[]): void {
  scope.postMessage({ kind, ...payload }, transfer)
}

function patchStat(FS: any): void {
  if (FS.__bfStatPatched) return
  const original = FS.stat.bind(FS)
  FS.__bfSizes = {}
  FS.stat = (path: string, dontFollow?: boolean) => {
    const value = original(path, dontFollow)
    const key = path && path[0] === '/' ? path : '/' + path
    const known = FS.__bfSizes[key]
    if (known && value) value.size = known
    return value
  }
  FS.__bfStatPatched = true
}

async function boot(coreUrl: string, wasmUrl: string): Promise<void> {
  if (core) return
  importScripts(coreUrl)
  const tag = coreUrl + '#' + btoa(JSON.stringify({ wasmURL: wasmUrl }))
  core = await createFFmpegCore({ mainScriptUrlOrBlob: tag })
  core.setLogger((data: any) => {
    if (!logged && data && data.message) logged = true
  })
  patchStat(core.FS)
}

function fetchRange(start: number, length: number): Uint8Array {
  const end = Math.min(start + length, inputSize) - 1
  const began = Date.now()
  const xhr = new XMLHttpRequest()
  xhr.open('GET', inputUrl, false)
  xhr.setRequestHeader('Range', `bytes=${start}-${end}`)
  xhr.responseType = 'arraybuffer'
  let status = 0
  try {
    xhr.send()
    status = xhr.status
  } catch {
    status = -1
  }
  const body = xhr.response || new ArrayBuffer(0)
  io.requests += 1
  io.bytes += body.byteLength
  io.ms += Date.now() - began
  io.lastStart = start
  io.lastBytes = body.byteLength
  if (status !== 206 && status !== 200) {
    post('ioFail', { status, start, end, bytes: body.byteLength })
  }
  return new Uint8Array(body)
}

function touch(index: number): void {
  const at = recent.indexOf(index)
  if (at >= 0) recent.splice(at, 1)
  recent.push(index)
  while (recent.length > MAX_BLOCKS) {
    const old = recent.shift()
    if (old !== undefined) blocks.delete(old)
  }
}

function readBlock(index: number): Uint8Array {
  const cached = blocks.get(index)
  if (cached) {
    touch(index)
    return cached
  }
  const start = index * BLOCK_SIZE
  const length = Math.min(start + BLOCK_SIZE, inputSize) - start
  if (length <= 0) return new Uint8Array(0)
  const data = fetchRange(start, length)
  if (!data.length) return new Uint8Array(0)
  blocks.set(index, data)
  touch(index)
  return data
}

function resetBlocks(): void {
  blocks.clear()
  recent.length = 0
}

function mountInput(path: string): void {
  const FS = core.FS
  const device = FS.makedev(64, 0)
  resetBlocks()
  FS.registerDevice(device, {
    open(stream: any) {
      stream.seekable = true
    },
    close() {},
    read(stream: any, buffer: Uint8Array, offset: number, length: number, position: number) {
      let done = 0
      while (done < length) {
        const at = position + done
        if (at >= inputSize) break
        const index = Math.floor(at / BLOCK_SIZE)
        const block = readBlock(index)
        if (!block.length) break
        const inner = at - index * BLOCK_SIZE
        const take = Math.min(block.length - inner, length - done)
        if (take <= 0) break
        buffer.set(block.subarray(inner, inner + take), offset + done)
        done += take
      }
      return done
    },
    llseek(stream: any, offset: number, whence: number) {
      let position = offset
      if (whence === 1) position += stream.position
      if (whence === 2) position += inputSize
      return position
    },
  })
  FS.mkdev(path, device)
  FS.__bfSizes[path] = inputSize
}

function mountOutput(path: string, seq: number): void {
  const FS = core.FS
  const device = FS.makedev(65, 0)
  FS.registerDevice(device, {
    open(stream: any) {
      stream.seekable = false
    },
    close() {},
    write(stream: any, buffer: Uint8Array, offset: number, length: number) {
      const chunk = new Uint8Array(length)
      chunk.set(buffer.subarray(offset, offset + length))
      post('chunk', { seq, chunk }, [chunk.buffer])
      return length
    },
    llseek(stream: any, offset: number) {
      return offset
    },
  })
  FS.mkdev(path, device)
}

function unlink(path: string): void {
  try {
    core.FS.unlink(path)
  } catch {
    // 节点不存在时忽略
  }
}

function readFile(path: string): Uint8Array | null {
  try {
    return core.FS.readFile(path)
  } catch {
    return null
  }
}

function parseInfo(logs: string[]): any {
  const info: any = { duration: 0, video: null, audio: null }
  for (const line of logs) {
    const duration = /Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)/.exec(line)
    if (duration && !info.duration) {
      info.duration = Number(duration[1]) * 3600 + Number(duration[2]) * 60 + Number(duration[3])
    }
    const video = /Stream #\d+:\d+.*?:\s*Video:\s*([\w-]+)/.exec(line)
    if (video && !info.video) {
      const size = /,\s*(\d{2,5})x(\d{2,5})/.exec(line)
      info.video = {
        codec: video[1].toLowerCase(),
        width: size ? Number(size[1]) : 0,
        height: size ? Number(size[2]) : 0,
      }
    }
    const audio = /Stream #\d+:\d+.*?:\s*Audio:\s*([\w-]+)/.exec(line)
    if (audio && !info.audio) info.audio = { codec: audio[1].toLowerCase() }
  }
  if (
    info.video &&
    info.video.width > 0 &&
    info.video.height > 0 &&
    logs.some((line) => /displaymatrix:\s*rotation of -?(?:90|270)(?:\.0+)? degrees/.test(line))
  ) {
    const width = info.video.width
    info.video.width = info.video.height
    info.video.height = width
  }
  return info
}

function collectLogs(): string[] {
  const logs: string[] = []
  core.setLogger((data: any) => {
    if (data && data.message) logs.push(data.message)
  })
  return logs
}

async function probe(url: string, size: number): Promise<any> {
  inputUrl = url
  inputSize = size
  resetIo()
  unlink('/in.bin')
  mountInput('/in.bin')
  const logs = collectLogs()
  const began = Date.now()
  let code = -1
  let error = ''
  try {
    code = core.exec('-hide_banner', '-i', '/in.bin', '-f', 'null', '-')
  } catch (value: any) {
    error = String((value && value.message) || value)
  }
  const elapsed = Date.now() - began
  const info = parseInfo(logs)
  unlink('/in.bin')
  delete core.FS.__bfSizes['/in.bin']
  const tail = error ? logs.concat(error).slice(-8) : logs.slice(-8)
  return { info, code, elapsed, logs: info.video ? [] : tail, stats: ioStats() }
}

async function frame(url: string, size: number, at: number): Promise<any> {
  inputUrl = url
  inputSize = size
  resetIo()
  unlink('/in.bin')
  unlink('/thumb.jpg')
  mountInput('/in.bin')
  const logs = collectLogs()
  const args = ['-hide_banner', '-loglevel', 'error']
  if (at > 0) args.push('-ss', String(at))
  args.push(
    '-i',
    '/in.bin',
    '-frames:v',
    '1',
    '-vf',
    'scale=480:-2',
    '-c:v',
    'mjpeg',
    '-q:v',
    '4',
    '-f',
    'image2',
    '-y',
    '/thumb.jpg',
  )
  const began = Date.now()
  let code = -1
  let error = ''
  try {
    code = core.exec(...args)
  } catch (value: any) {
    error = String((value && value.message) || value)
  }
  const elapsed = Date.now() - began
  const bytes = readFile('/thumb.jpg')
  unlink('/in.bin')
  unlink('/thumb.jpg')
  delete core.FS.__bfSizes['/in.bin']
  const tail = error ? logs.concat(error).slice(-8) : logs.slice(-8)
  if (!bytes || !bytes.length) post('frameEmpty', { at, logs: tail })
  return {
    bytes: bytes && bytes.length ? bytes : null,
    code,
    elapsed,
    logs: tail,
    stats: ioStats(),
  }
}

async function window_(args: {
  url: string
  size: number
  start: number
  length: number
  encode: boolean
  seq: number
}): Promise<void> {
  inputUrl = args.url
  inputSize = args.size
  unlink('/in.bin')
  unlink('/seg.mp4')
  mountInput('/in.bin')
  mountOutput('/seg.mp4', args.seq)
  const logs = collectLogs()
  const command = ['-hide_banner', '-loglevel', 'error']
  if (args.start > 0) command.push('-ss', String(args.start))
  if (args.length > 0) command.push('-t', String(args.length))
  command.push('-i', '/in.bin')
  if (args.encode) {
    command.push(
      '-c:v',
      'libx264',
      '-preset',
      'ultrafast',
      '-tune',
      'zerolatency',
      '-profile:v',
      'baseline',
      '-pix_fmt',
      'yuv420p',
      '-g',
      '48',
      '-crf',
      '23',
      '-c:a',
      'aac',
      '-b:a',
      '128k',
      '-ac',
      '2',
    )
  } else {
    command.push('-c', 'copy')
  }
  command.push(
    '-avoid_negative_ts',
    'make_zero',
    '-f',
    'mp4',
    '-movflags',
    'frag_keyframe+empty_moov+default_base_moof',
    '-y',
    '/seg.mp4',
  )
  const code = core.exec(...command)
  unlink('/in.bin')
  unlink('/seg.mp4')
  delete core.FS.__bfSizes['/in.bin']
  post('window', { id: args.id, seq: args.seq, code, logs: code === 0 ? [] : logs.slice(-6) })
}

scope.onmessage = (event: MessageEvent) => {
  const data = event.data || {}
  const run = async (): Promise<void> => {
    if (data.cmd === 'boot') {
      await boot(data.coreUrl, data.wasmUrl)
      post('ready', { id: data.id })
      return
    }
    if (data.cmd === 'probe') {
      const result = await probe(data.url, data.size)
      post('probe', {
        id: data.id,
        info: result.info,
        code: result.code,
        logs: result.logs,
        elapsed: result.elapsed,
        stats: result.stats,
      })
      return
    }
    if (data.cmd === 'frame') {
      const result = await frame(data.url, data.size, data.at)
      post(
        'frame',
        {
          id: data.id,
          bytes: result.bytes,
          code: result.code,
          logs: result.logs,
          elapsed: result.elapsed,
          stats: result.stats,
          at: data.at,
        },
        result.bytes ? [result.bytes.buffer] : [],
      )
      return
    }
    if (data.cmd === 'window') {
      await window_({ ...data, seq: data.seq })
    }
  }
  run().catch((error: any) => {
    post('fail', { id: data.id || 0, seq: data.seq || 0, message: String((error && error.message) || error) })
  })
}