// 阅读器与后端书签/进度接口之间的桥接逻辑，三种格式引擎共用。
// 书签采用乐观更新：先改内存列表，入库失败时回滚（错误提示由请求层统一弹出）。
import type { EngineOptions, ReaderBookmark, ReaderState } from './types'
import type { ProgressGetResponse, ProgressRecord, ProgressSaveResponse } from '../../apps/ebooks/src/ebook'

interface SyncParams {
  state: ReaderState
  opts: EngineOptions
  refresh: () => void
}

// 删除指定书签（乐观更新 + 失败回滚）。
export function removeBookmarkSynced(p: SyncParams, id: string): void {
  const snapshot = p.state.bookmarks.find((b) => b.id === id)
  if (!snapshot) return
  p.state.bookmarks = p.state.bookmarks.filter((b) => b.id !== id)
  p.refresh()
  if (p.opts.removeBookmark) {
    p.opts.removeBookmark(id).catch(() => {
      p.state.bookmarks = [...p.state.bookmarks, snapshot]
      p.refresh()
    })
  }
}

// 在当前位置添加/移除书签。matches 判断已有书签是否与当前坐标相同（命中则移除）。
export function toggleBookmarkSynced(
  p: SyncParams & {
    coord: string | null
    label: string
    matches: (b: ReaderBookmark, coord: string) => boolean
  },
): void {
  if (!p.coord) return
  const existing = p.state.bookmarks.find((b) => p.matches(b, p.coord!))
  if (existing) {
    removeBookmarkSynced(p, existing.id)
    return
  }
  const temp: ReaderBookmark = {
    id: `bm-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    label: p.label,
    location: p.coord,
  }
  p.state.bookmarks = [...p.state.bookmarks, temp]
  p.refresh()
  if (p.opts.addBookmark) {
    p.opts
      .addBookmark(p.coord, p.label)
      .then((id) => {
        temp.id = id
      })
      .catch(() => {
        p.state.bookmarks = p.state.bookmarks.filter((b) => b.id !== temp.id)
        p.refresh()
      })
  }
}

export interface ProgressSavePayload {
  slot: number
  coord: string
  summary: string | null
  updatedAtMs: number
  clientId: string
}

interface ProgressTrackerOptions {
  clientId: string
  getContentCoord: () => string | null
  applyRemote: (coord: string) => void
  save: (payload: ProgressSavePayload) => Promise<ProgressSaveResponse>
  onRemoteApplied?: (remote: ProgressRecord) => void
}

function progressNewer(aMs: number, aClient: string, bMs: number, bClient: string): boolean {
  if (aMs !== bMs) return aMs > bMs
  if (aClient !== bClient) return aClient > bClient
  return false
}

export class ProgressTracker {
  private slot = 1
  private slotsTotal = 1
  private timer = 0
  private retryTimer = 0
  private applyTimer = 0
  private initialized = false
  private disposed = false
  private paused = false
  private saving = false
  private applying = false
  private applyTarget: string | null = null
  private applyOldCoord: string | null = null
  private applyDeadline = 0
  private suppressUntil = 0
  private lastCoord: string | null = null
  private lastTimestampMs = 0
  private pending: ProgressSavePayload | null = null
  private serverProgress: ProgressRecord | null = null
  private serverOffsetMs = 0
  private readonly opts: ProgressTrackerOptions

  constructor(opts: ProgressTrackerOptions) {
    this.opts = opts
  }

  private now(): number {
    return Date.now() + this.serverOffsetMs
  }

  private nextTimestamp(): number {
    const value = Math.max(this.now(), this.lastTimestampMs + 1)
    this.lastTimestampMs = value
    return value
  }

  private calibrate(serverTimeMs?: number): void {
    if (typeof serverTimeMs === 'number' && Number.isFinite(serverTimeMs) && serverTimeMs > 0) {
      this.serverOffsetMs = serverTimeMs - Date.now()
    }
  }

  private normalizeSlot(slot: number): number {
    const total = Math.max(1, this.slotsTotal || 1)
    const value = Math.trunc(Number(slot) || 1)
    return ((value - 1) % total + total) % total + 1
  }

  private extractRemote(resp: ProgressGetResponse | ProgressSaveResponse | null | undefined): ProgressRecord | null {
    if (!resp) return null
    if (resp.progress && resp.progress.coord) return resp.progress
    const latest = resp.slots && resp.slots[0]
    if (!latest || !latest.content_coord) return null
    return {
      coord: latest.content_coord,
      summary: latest.summary ?? null,
      updated_at: latest.updated_at || '',
      updated_at_ms: Number(latest.updated_at_ms) || 0,
      client_id: latest.client_id || '',
      version: 0,
      slot: latest.slot,
    }
  }

  applyInitialProgress(resp: ProgressGetResponse): string | null {
    this.calibrate(resp.server_time_ms)
    this.slotsTotal = Math.max(1, resp.slots_total || 3)
    const remote = this.extractRemote(resp)
    this.serverProgress = remote
    this.slot = this.normalizeSlot(remote?.slot ?? resp.slots?.[0]?.slot ?? 1)
    this.lastCoord = remote?.coord ?? null
    this.initialized = true
    if (remote) this.opts.onRemoteApplied?.(remote)
    return remote?.coord ?? null
  }

  restore(coord: string | null): void {
    if (!coord) return
    if (this.opts.getContentCoord() === coord) {
      this.lastCoord = coord
      return
    }
    this.applyRemoteCoord(coord)
  }

  onPositionChange(jump: boolean): void {
    if (!this.initialized || this.disposed || this.paused || this.applying) return
    if (Date.now() < this.suppressUntil) return
    if (jump) this.slot = this.normalizeSlot(this.slot + 1)
    this.scheduleSave()
  }

  private scheduleSave(): void {
    if (this.timer) window.clearTimeout(this.timer)
    this.timer = window.setTimeout(() => {
      this.timer = 0
      this.queueCurrent()
    }, 500)
  }

  private queueCurrent(): void {
    if (!this.initialized || this.disposed || this.paused) return
    if (this.applying || Date.now() < this.suppressUntil) return
    const coord = this.opts.getContentCoord()
    if (!coord) return
    if (this.pending && this.pending.coord === coord && this.pending.slot === this.slot) {
      void this.flush()
      return
    }
    if (coord === this.lastCoord && !this.pending) return
    const payload: ProgressSavePayload = {
      slot: this.slot,
      coord,
      summary: null,
      updatedAtMs: this.nextTimestamp(),
      clientId: this.opts.clientId,
    }
    this.pending = payload
    this.lastCoord = coord
    void this.flush()
  }

  flushNow(): void {
    if (!this.initialized || this.disposed) return
    if (this.timer) {
      window.clearTimeout(this.timer)
      this.timer = 0
    }
    if (!this.pending) {
      if (this.applying || Date.now() < this.suppressUntil) return
      const coord = this.opts.getContentCoord()
      if (!coord || coord === this.lastCoord) return
      this.pending = {
        slot: this.slot,
        coord,
        summary: null,
        updatedAtMs: this.nextTimestamp(),
        clientId: this.opts.clientId,
      }
      this.lastCoord = coord
    }
    void this.flush()
  }

  pause(): void {
    this.paused = true
    if (this.retryTimer) {
      window.clearTimeout(this.retryTimer)
      this.retryTimer = 0
    }
    this.flushNow()
  }

  resume(): void {
    this.paused = false
  }

  private scheduleRetry(delay = 5000): void {
    if (this.disposed || this.paused || this.retryTimer) return
    this.retryTimer = window.setTimeout(() => {
      this.retryTimer = 0
      void this.flush()
    }, delay)
  }

  private flush(): Promise<void> {
    if (!this.initialized || this.disposed) return Promise.resolve()
    if (this.timer) {
      window.clearTimeout(this.timer)
      this.timer = 0
    }
    const snapshot = this.pending
    if (!snapshot) return Promise.resolve()
    if (this.saving) return Promise.resolve()
    if (this.retryTimer) {
      window.clearTimeout(this.retryTimer)
      this.retryTimer = 0
    }
    this.saving = true
    return (async () => {
      try {
        const resp = await this.opts.save(snapshot)
        if (this.disposed) return
        if (!resp || resp.success === false) {
          this.scheduleRetry()
          return
        }
        this.calibrate(resp.server_time_ms)
        const remote = this.extractRemote(resp)
        if (resp.applied === false) {
          if (remote) this.serverProgress = remote
          const currentPending = this.pending
          if (remote && currentPending && progressNewer(currentPending.updatedAtMs, currentPending.clientId, remote.updated_at_ms, remote.client_id)) {
            this.scheduleRetry(200)
            return
          }
          this.pending = null
          if (remote) this.applyRemoteRecord(remote)
          return
        }
        if (remote) this.serverProgress = remote
        if (this.pending === snapshot) {
          this.pending = null
          this.lastCoord = snapshot.coord
        }
      } catch {
        if (!this.disposed) this.scheduleRetry()
      } finally {
        this.saving = false
        if (!this.disposed && !this.paused && this.pending && this.pending !== snapshot && !this.timer && !this.retryTimer) {
          this.scheduleSave()
        }
      }
    })()
  }

  private scheduleApplyCheck(): void {
    if (this.applyTimer) window.clearTimeout(this.applyTimer)
    this.applyTimer = window.setTimeout(() => {
      this.applyTimer = 0
      if (!this.applying || this.disposed) return
      const actual = this.opts.getContentCoord()
      const changed = !!actual && actual !== this.applyOldCoord
      if (!changed && Date.now() < this.applyDeadline) {
        this.scheduleApplyCheck()
        return
      }
      this.applying = false
      const target = this.applyTarget
      this.applyTarget = null
      this.applyOldCoord = null
      if (actual) this.lastCoord = actual
      else if (target) this.lastCoord = target
      this.suppressUntil = Math.max(this.suppressUntil, Date.now() + 200)
    }, 150)
  }

  private applyRemoteCoord(coord: string): void {
    if (this.timer) {
      window.clearTimeout(this.timer)
      this.timer = 0
    }
    if (this.applyTimer) {
      window.clearTimeout(this.applyTimer)
      this.applyTimer = 0
    }
    this.applying = true
    this.applyTarget = coord
    this.applyOldCoord = this.opts.getContentCoord()
    this.applyDeadline = Date.now() + 1500
    this.suppressUntil = Date.now() + 200
    this.lastCoord = coord
    try {
      this.opts.applyRemote(coord)
    } catch {
    }
    this.scheduleApplyCheck()
  }

  private applyRemoteRecord(remote: ProgressRecord): void {
    this.serverProgress = remote
    if (remote.slot) this.slot = this.normalizeSlot(remote.slot)
    if (!remote.coord) return
    this.opts.onRemoteApplied?.(remote)
    const current = this.opts.getContentCoord()
    if (current === remote.coord) {
      this.lastCoord = remote.coord
      return
    }
    this.applyRemoteCoord(remote.coord)
  }

  handleSyncSnapshot(resp: ProgressGetResponse): void {
    if (this.disposed) return
    if (!this.initialized) {
      const coord = this.applyInitialProgress(resp)
      if (coord) this.restore(coord)
      return
    }
    this.calibrate(resp.server_time_ms)
    this.slotsTotal = Math.max(1, resp.slots_total || this.slotsTotal || 1)
    const remote = this.extractRemote(resp)
    if (this.pending) {
      if (remote && !progressNewer(this.pending.updatedAtMs, this.pending.clientId, remote.updated_at_ms, remote.client_id)) {
        this.pending = null
        this.applyRemoteRecord(remote)
      } else {
        if (remote) this.serverProgress = remote
        void this.flush()
      }
      return
    }
    if (!remote) return
    const prev = this.serverProgress
    if (!prev || progressNewer(remote.updated_at_ms, remote.client_id, prev.updated_at_ms, prev.client_id) || remote.version > prev.version) {
      this.applyRemoteRecord(remote)
    } else {
      this.serverProgress = remote
    }
  }

  handleRemoteProgress(remote: ProgressRecord | null | undefined, serverTimeMs?: number): void {
    if (!remote || !remote.coord || this.disposed || !this.initialized) return
    this.calibrate(serverTimeMs)
    const prev = this.serverProgress
    if (prev && !progressNewer(remote.updated_at_ms, remote.client_id, prev.updated_at_ms, prev.client_id) && remote.version <= prev.version) return
    if (this.pending) {
      if (!progressNewer(this.pending.updatedAtMs, this.pending.clientId, remote.updated_at_ms, remote.client_id)) {
        this.pending = null
        this.applyRemoteRecord(remote)
      } else {
        this.serverProgress = remote
        if (!this.paused) void this.flush()
      }
      return
    }
    this.applyRemoteRecord(remote)
  }

  dispose(): void {
    this.disposed = true
    this.initialized = false
    this.applying = false
    if (this.timer) window.clearTimeout(this.timer)
    this.timer = 0
    if (this.retryTimer) window.clearTimeout(this.retryTimer)
    this.retryTimer = 0
    if (this.applyTimer) window.clearTimeout(this.applyTimer)
    this.applyTimer = 0
    this.pending = null
  }
}
