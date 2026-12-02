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
  private channel: any
  private doc: Y.Doc
  private target: NoteCollabTarget
  private initialContent: string
  private destroyed = false
  private receivedSnapshot = false
  private snapshotTimer: ReturnType<typeof setTimeout> | null = null
  private initTimeout: ReturnType<typeof setTimeout> | null = null
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null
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
    this.connect()
  }

  private setStatus(status: CollabStatus): void {
    this.onStatusChange?.(status)
  }

  private connect(): void {
    if (this.destroyed) return
    this.setStatus('syncing')
    if (!BF.channel) {
      this.setStatus('disconnected')
      this.seedFromContent()
      this.resolveReady()
      return
    }
    const channel = BF.channel('notes')
    this.channel = channel
    channel.onopen = () => {
      this.attempts = 0
      this.setStatus('connected')
      try { channel.send({ type: 'join', target: this.target }) } catch { /* ignore */ }
      if (!this.receivedSnapshot) {
        this.initTimeout = setTimeout(() => {
          if (!this.receivedSnapshot && !this.destroyed) {
            this.seedFromContent()
            this.resolveReady()
          }
        }, 300)
      }
    }
    channel.onclose = () => {
      if (this.destroyed) return
      this.setStatus('disconnected')
      this.attempts += 1
      this.reconnectTimer = setTimeout(() => this.connect(), Math.min(1000 * Math.pow(2, this.attempts - 1), 30000))
    }
    channel.onmessage = (data: any) => {
      if (!data || !sameTarget(data.target, this.target)) return
      if (data.type === 'update' && data.update) {
        try { Y.applyUpdate(this.doc, fromBase64(String(data.update)), 'remote') } catch { /* ignore */ }
      } else if (data.type === 'snapshot') {
        this.receivedSnapshot = true
        if (this.initTimeout) { clearTimeout(this.initTimeout); this.initTimeout = null }
        if (data.state) {
          try { Y.applyUpdate(this.doc, fromBase64(String(data.state)), 'remote') } catch { /* ignore */ }
        }
        if (this.doc.getText('content').length === 0 && data.text) {
          try { this.doc.transact(() => this.doc.getText('content').insert(0, String(data.text)), 'remote') } catch { /* ignore */ }
        }
        this.resolveReady()
      }
    }
  }

  private seedFromContent(): void {
    const yText = this.doc.getText('content')
    if (yText.length === 0 && this.initialContent) {
      this.doc.transact(() => yText.insert(0, this.initialContent))
      this.scheduleSnapshot()
    }
  }

  private handleLocalUpdate = (update: Uint8Array, origin: unknown): void => {
    if (origin === 'remote') return
    if (this.channel) {
      try { this.channel.send({ type: 'update', target: this.target, update: toBase64(update) }) } catch { /* ignore */ }
    }
    this.scheduleSnapshot()
  }

  private scheduleSnapshot(): void {
    if (this.snapshotTimer) clearTimeout(this.snapshotTimer)
    this.snapshotTimer = setTimeout(() => this.sendSnapshot(), 2000)
  }

  private sendSnapshot(): void {
    if (!this.channel || this.destroyed) return
    try {
      const state = Y.encodeStateAsUpdate(this.doc)
      this.channel.send({
        type: 'snapshot',
        target: this.target,
        state: toBase64(state),
        text: this.doc.getText('content').toString(),
      })
    } catch { /* ignore */ }
  }

  destroy(skipSnapshot = false): void {
    this.destroyed = true
    if (this.snapshotTimer) clearTimeout(this.snapshotTimer)
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer)
    if (this.initTimeout) clearTimeout(this.initTimeout)
    if (!skipSnapshot) this.sendSnapshot()
    this.doc.off('update', this.handleLocalUpdate)
    if (this.channel) {
      try { this.channel.close() } catch { /* ignore */ }
      this.channel = null
    }
  }
}
