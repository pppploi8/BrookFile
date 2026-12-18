import * as Y from 'yjs'

export type CollabStatus = 'connected' | 'syncing' | 'disconnected'

export type NoteCollabTarget =
  | { kind: 'notebook'; id: string; path: string }
  | { kind: 'ebook'; id: string; name: string }

const BF = (window as any).bf || {}

function toBase64(bytes: Uint8Array): string {
  let binary = ''
  const chunkSize = 8192
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const chunk = bytes.slice(i, i + chunkSize)
    binary += String.fromCharCode(...chunk)
  }
  return btoa(binary)
}

function fromBase64(value: string): Uint8Array {
  const binary = atob(value)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
  return bytes
}

function sameTarget(a: any, b: any): boolean {
  if (!a || !b) return false
  return a.kind === b.kind && a.id === b.id && (a.path || '') === (b.path || '') && (a.name || '') === (b.name || '')
}

export class NoteCollabProvider {
  private channel: any = null
  private doc: Y.Doc
  private target: NoteCollabTarget
  private initialContent: string
  private destroyed = false
  private receivedSnapshot = false
  private resolvedReady = false
  private bridgeOpen = false
  private editSeq = 0
  private ackedSeq = 0
  private pendingUpdates: Uint8Array[] = []
  private snapshotTimer: ReturnType<typeof setTimeout> | null = null
  private joinTimer: ReturnType<typeof setTimeout> | null = null
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null
  private fallbackTimer: ReturnType<typeof setTimeout> | null = null
  private attempts = 0

  public onStatusChange: ((status: CollabStatus) => void) | null = null
  public ready: Promise<void>
  private resolveReady!: () => void

  constructor(target: NoteCollabTarget, doc: Y.Doc, initialContent: string) {
    this.target = target
    this.doc = doc
    this.initialContent = initialContent
    this.ready = new Promise((resolve) => { this.resolveReady = resolve })
    this.doc.on('update', this.handleLocalUpdate)
    if (typeof window !== 'undefined') {
      window.addEventListener('pagehide', this.handleFlush)
      window.addEventListener('beforeunload', this.handleFlush)
      document.addEventListener('visibilitychange', this.handleVisibility)
    }
    this.fallbackTimer = setTimeout(() => {
      if (this.destroyed || this.receivedSnapshot) return
      this.seedFromContent()
      this.markReady()
    }, 4000)
    this.connect()
  }

  private markReady(): void {
    if (this.resolvedReady) return
    this.resolvedReady = true
    if (this.fallbackTimer) {
      clearTimeout(this.fallbackTimer)
      this.fallbackTimer = null
    }
    this.resolveReady()
  }

  private setStatus(status: CollabStatus): void {
    this.onStatusChange?.(status)
  }

  private updateStatus(): void {
    if (this.destroyed) return
    if (!this.channel || !this.bridgeOpen) {
      this.setStatus('disconnected')
      return
    }
    if (!this.receivedSnapshot) {
      this.setStatus('syncing')
      return
    }
    this.setStatus(this.editSeq > this.ackedSeq ? 'syncing' : 'connected')
  }

  private clearJoinTimer(): void {
    if (this.joinTimer) {
      clearTimeout(this.joinTimer)
      this.joinTimer = null
    }
  }

  private detachChannel(): void {
    const channel = this.channel
    this.channel = null
    this.bridgeOpen = false
    if (!channel) return
    channel.onopen = null
    channel.onclose = null
    channel.onmessage = null
    try { channel.close() } catch { /* ignore */ }
  }

  private connect(): void {
    if (this.destroyed) return
    this.clearJoinTimer()
    this.setStatus('syncing')
    if (!BF.channel) {
      this.setStatus('disconnected')
      this.seedFromContent()
      this.markReady()
      return
    }
    let channel: any
    try {
      channel = BF.channel('notes')
    } catch {
      this.setStatus('disconnected')
      this.scheduleReconnect()
      return
    }
    this.channel = channel
    channel.onopen = () => {
      if (this.destroyed || this.channel !== channel) return
      this.attempts = 0
      this.bridgeOpen = true
      this.sendJoin()
      this.updateStatus()
    }
    channel.onclose = () => {
      if (this.destroyed || this.channel !== channel) return
      this.bridgeOpen = false
      this.clearJoinTimer()
      this.detachChannel()
      this.setStatus('disconnected')
      this.scheduleReconnect()
    }
    channel.onmessage = (data: any) => {
      if (this.destroyed || this.channel !== channel) return
      this.handleMessage(data)
    }
  }

  private scheduleReconnect(): void {
    if (this.destroyed || this.reconnectTimer) return
    this.attempts += 1
    const delay = Math.min(15000, 800 * Math.pow(2, Math.min(this.attempts - 1, 4)))
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null
      this.connect()
    }, delay)
  }

  private scheduleJoin(delay: number): void {
    this.clearJoinTimer()
    this.joinTimer = setTimeout(() => {
      this.joinTimer = null
      if (this.destroyed || this.receivedSnapshot || !this.bridgeOpen) return
      this.sendJoin()
    }, delay)
  }

  private sendJoin(): void {
    if (!this.channel || !this.bridgeOpen) return
    try {
      this.channel.send({ type: 'join', target: this.target })
    } catch { /* ignore */ }
  }

  private applyRemote(update: Uint8Array): void {
    try {
      Y.applyUpdate(this.doc, update, 'remote')
    } catch { /* ignore */ }
  }

  private handleMessage(data: any): void {
    if (!data || !sameTarget(data.target, this.target)) return
    if (data.type === 'wait') {
      if (!this.receivedSnapshot) this.scheduleJoin(250)
      return
    }
    if (data.type === 'update' && data.update) {
      let bytes: Uint8Array
      try { bytes = fromBase64(String(data.update)) } catch { return }
      if (!this.receivedSnapshot) {
        this.pendingUpdates.push(bytes)
      } else {
        this.applyRemote(bytes)
      }
      return
    }
    if (data.type === 'ack') {
      const seq = Number(data.seq) || 0
      if (seq > this.ackedSeq) this.ackedSeq = seq
      this.updateStatus()
      return
    }
    if (data.type !== 'snapshot') return
    const wasReceived = this.receivedSnapshot
    const dirtyBefore = this.editSeq > this.ackedSeq
    if (data.state) {
      try { this.applyRemote(fromBase64(String(data.state))) } catch { /* ignore */ }
    } else if (typeof data.text === 'string' && data.text) {
      const yText = this.doc.getText('content')
      if (yText.length === 0) {
        if (data.initialize) {
          this.doc.transact(() => yText.insert(0, String(data.text)), 'seed')
          this.editSeq += 1
          this.receivedSnapshot = true
          this.clearJoinTimer()
          const initializedQueued = this.pendingUpdates.splice(0)
          for (const update of initializedQueued) this.applyRemote(update)
          this.markReady()
          this.updateStatus()
          this.sendSnapshotNow()
          return
        }
        this.doc.transact(() => yText.insert(0, String(data.text)), 'remote')
      }
    }
    this.receivedSnapshot = true
    this.clearJoinTimer()
    const queued = this.pendingUpdates.splice(0)
    for (const update of queued) this.applyRemote(update)
    this.markReady()
    this.updateStatus()
    if (wasReceived && dirtyBefore) this.sendSnapshotNow()
  }

  private seedFromContent(): void {
    const yText = this.doc.getText('content')
    if (yText.length === 0 && this.initialContent) {
      this.doc.transact(() => yText.insert(0, this.initialContent), 'seed')
      if (this.receivedSnapshot) {
        this.editSeq += 1
        this.sendSnapshotNow()
      }
    }
  }

  private handleLocalUpdate = (update: Uint8Array, origin: unknown): void => {
    if (this.destroyed || origin === 'remote' || origin === 'seed') return
    this.editSeq += 1
    if (this.channel && this.bridgeOpen) {
      try {
        this.channel.send({ type: 'update', target: this.target, update: toBase64(update) })
      } catch { /* ignore */ }
    }
    this.updateStatus()
    this.scheduleSnapshot()
  }

  private scheduleSnapshot(): void {
    if (this.snapshotTimer) clearTimeout(this.snapshotTimer)
    this.snapshotTimer = setTimeout(() => {
      this.snapshotTimer = null
      this.sendSnapshotNow()
    }, 1500)
  }

  private sendSnapshotNow(): boolean {
    if (!this.channel || !this.bridgeOpen) return false
    try {
      const state = Y.encodeStateAsUpdate(this.doc)
      this.channel.send({
        type: 'snapshot',
        target: this.target,
        state: toBase64(state),
        text: this.doc.getText('content').toString(),
        seq: this.editSeq,
      })
      return true
    } catch {
      return false
    }
  }

  private handleFlush = (): void => {
    if (this.destroyed) return
    if (this.snapshotTimer) {
      clearTimeout(this.snapshotTimer)
      this.snapshotTimer = null
    }
    this.sendSnapshotNow()
  }

  private handleVisibility = (): void => {
    if (document.visibilityState === 'hidden') this.handleFlush()
  }

  destroy(skipSnapshot = false): void {
    if (this.destroyed) return
    if (this.snapshotTimer) {
      clearTimeout(this.snapshotTimer)
      this.snapshotTimer = null
    }
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer)
      this.reconnectTimer = null
    }
    this.clearJoinTimer()
    if (this.fallbackTimer) {
      clearTimeout(this.fallbackTimer)
      this.fallbackTimer = null
    }
    if (!skipSnapshot) this.sendSnapshotNow()
    if (typeof window !== 'undefined') {
      window.removeEventListener('pagehide', this.handleFlush)
      window.removeEventListener('beforeunload', this.handleFlush)
      document.removeEventListener('visibilitychange', this.handleVisibility)
    }
    this.destroyed = true
    this.doc.off('update', this.handleLocalUpdate)
    this.detachChannel()
    this.markReady()
  }
}