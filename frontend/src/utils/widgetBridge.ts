interface PendingCall {
  source: Window
  childId: string | number
  timer: number
}

interface BridgeMessage {
  type?: string
  id?: string | number
  appId?: string
  method?: string
  params?: unknown
  channel?: string
  data?: unknown
}

interface ServerFrame {
  t?: string
  id?: number
  success?: boolean
  data?: unknown
  fail_code?: string
  message?: string
  detail?: string
  app?: string
  channel?: string
  ok?: boolean
}

interface ChannelBinding {
  appId: string
  channel: string
  sources: Set<Window>
  ready: boolean
}

const sources = new Set<Window>()
const sourceSubscriptions = new Map<Window, Set<string>>()
const appSubscriptionCounts = new Map<string, number>()
const channelBindings = new Map<string, ChannelBinding>()
const pending = new Map<number, PendingCall>()
const outbox: Record<string, unknown>[] = []
let socket: WebSocket | null = null
let reconnectTimer: number | null = null
let reconnectAttempts = 0
let hasConnected = false
let seq = 0

function isPageVisible(): boolean {
  return typeof document === 'undefined' || document.visibilityState === 'visible'
}

function liveSocket(): WebSocket | null {
  return socket && socket.readyState === WebSocket.OPEN ? socket : null
}

function channelKey(appId: string, channel: string): string {
  return `${appId}\u0000${channel}`
}

function postChannelState(binding: ChannelBinding, type: string): void {
  for (const source of binding.sources) {
    postToChild(source, { type, appId: binding.appId, channel: binding.channel })
  }
}

function closeChannelBinding(binding: ChannelBinding, sendServer: boolean): void {
  if (sendServer) {
    const ws = liveSocket()
    if (ws) {
      try {
        ws.send(JSON.stringify({ t: 'channel-close', app: binding.appId, channel: binding.channel }))
      } catch {
      }
    }
  }
}

function postToChild(source: Window, payload: Record<string, unknown>): void {
  try {
    source.postMessage(payload, window.location.origin)
  } catch {
  }
}

function failPending(code: string): void {
  const entries = Array.from(pending.values())
  pending.clear()
  outbox.length = 0
  for (const entry of entries) {
    window.clearTimeout(entry.timer)
    postToChild(entry.source, {
      type: 'bf:bridge-result',
      id: entry.childId,
      success: false,
      fail_code: code,
    })
  }
}

function scheduleReconnect(): void {
  if (reconnectTimer !== null || sources.size === 0 || !isPageVisible()) return
  const delay = Math.min(30000, 1000 * Math.pow(2, reconnectAttempts))
  reconnectAttempts += 1
  reconnectTimer = window.setTimeout(() => {
    reconnectTimer = null
    ensureSocket()
  }, delay)
}

function sendFrame(frame: Record<string, unknown>): void {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(frame))
    return
  }
  outbox.push(frame)
  ensureSocket()
}

function handleServerFrame(data: ServerFrame): void {
  if (data.t === 'result') {
    const id = Number(data.id)
    const entry = pending.get(id)
    if (!entry) return
    pending.delete(id)
    window.clearTimeout(entry.timer)
    const payload: Record<string, unknown> = {
      type: 'bf:bridge-result',
      id: entry.childId,
      success: data.success === true,
    }
    if (data.success === true) {
      payload.data = data.data === undefined ? null : data.data
    } else {
      payload.fail_code = typeof data.fail_code === 'string' ? data.fail_code : 'INTERNAL_ERROR'
      if (typeof data.message === 'string') payload.message = data.message
      if (typeof data.detail === 'string') payload.detail = data.detail
    }
    postToChild(entry.source, payload)
    return
  }
  if (data.t === 'push' && typeof data.app === 'string') {
    for (const [source, apps] of sourceSubscriptions) {
      if (!apps.has(data.app)) continue
      postToChild(source, {
        type: 'bf:bridge-push',
        appId: data.app,
        data: data.data === undefined ? null : data.data,
      })
    }
    return
  }
  if (data.t === 'channel-opened' && typeof data.app === 'string' && typeof data.channel === 'string') {
    const binding = channelBindings.get(channelKey(data.app, data.channel))
    if (!binding) return
    binding.ready = data.ok === true
    postChannelState(binding, binding.ready ? 'bf:bridge-channel-ready' : 'bf:bridge-channel-closed')
    return
  }
  if (data.t === 'channel' && typeof data.app === 'string' && typeof data.channel === 'string') {
    const binding = channelBindings.get(channelKey(data.app, data.channel))
    if (!binding) return
    for (const source of binding.sources) {
      postToChild(source, {
        type: 'bf:bridge-channel-data',
        appId: data.app,
        channel: data.channel,
        data: data.data === undefined ? null : data.data,
      })
    }
  }
}

function ensureSocket(): void {
  if (typeof WebSocket === 'undefined' || !isPageVisible()) return
  if (socket && (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING)) return
  const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
  let ws: WebSocket
  try {
    ws = new WebSocket(`${proto}://${window.location.host}/api/widgets/ws`)
  } catch {
    scheduleReconnect()
    return
  }
  socket = ws
  ws.onopen = () => {
    if (socket !== ws) return
    reconnectAttempts = 0
    for (const frame of outbox.splice(0)) {
      ws.send(JSON.stringify(frame))
    }
    for (const [appId, count] of appSubscriptionCounts) {
      if (count > 0) ws.send(JSON.stringify({ t: 'subscribe', app: appId }))
    }
    for (const binding of channelBindings.values()) {
      if (!binding.sources.size) continue
      binding.ready = false
      ws.send(JSON.stringify({ t: 'channel-open', app: binding.appId, channel: binding.channel }))
    }
    if (hasConnected) {
      for (const source of sources) {
        postToChild(source, { type: 'bf-widget-refresh' })
      }
    }
    hasConnected = true
  }
  ws.onmessage = (event) => {
    if (socket !== ws) return
    let frame: ServerFrame
    try {
      frame = JSON.parse(String(event.data)) as ServerFrame
    } catch {
      return
    }
    if (frame && typeof frame === 'object') handleServerFrame(frame)
  }
  ws.onclose = () => {
    if (socket !== ws) return
    socket = null
    failPending('APP_BRIDGE_DISCONNECTED')
    for (const binding of channelBindings.values()) {
      binding.ready = false
      if (binding.sources.size) postChannelState(binding, 'bf:bridge-channel-closed')
    }
    scheduleReconnect()
  }
  ws.onerror = () => {
  }
}

function subscribe(source: Window, appId: string): void {
  let apps = sourceSubscriptions.get(source)
  if (!apps) {
    apps = new Set<string>()
    sourceSubscriptions.set(source, apps)
  }
  if (apps.has(appId)) return
  apps.add(appId)
  const count = (appSubscriptionCounts.get(appId) || 0) + 1
  appSubscriptionCounts.set(appId, count)
  if (count === 1) {
    if (socket && socket.readyState === WebSocket.OPEN) {
      socket.send(JSON.stringify({ t: 'subscribe', app: appId }))
    } else {
      ensureSocket()
    }
  }
}

function unsubscribe(source: Window, appId: string): void {
  const apps = sourceSubscriptions.get(source)
  if (!apps || !apps.has(appId)) return
  apps.delete(appId)
  if (apps.size === 0) sourceSubscriptions.delete(source)
  const count = (appSubscriptionCounts.get(appId) || 0) - 1
  if (count > 0) {
    appSubscriptionCounts.set(appId, count)
    return
  }
  appSubscriptionCounts.delete(appId)
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify({ t: 'unsubscribe', app: appId }))
  }
}

function onWindowMessage(event: MessageEvent): void {
  if (event.origin !== window.location.origin) return
  const source = event.source as Window | null
  if (!source || typeof source.postMessage !== 'function') return
  const data = event.data as BridgeMessage | null
  if (!data || typeof data !== 'object') return
  if (data.type === 'bf:bridge-call') {
    if (typeof data.id !== 'string' && typeof data.id !== 'number') return
    if (typeof data.appId !== 'string' || typeof data.method !== 'string') return
    sources.add(source)
    if (!isPageVisible()) {
      postToChild(source, {
        type: 'bf:bridge-result',
        id: data.id,
        success: false,
        fail_code: 'APP_BRIDGE_DISCONNECTED',
      })
      return
    }
    const id = ++seq
    const timer = window.setTimeout(() => {
      const entry = pending.get(id)
      if (!entry) return
      pending.delete(id)
      postToChild(entry.source, {
        type: 'bf:bridge-result',
        id: entry.childId,
        success: false,
        fail_code: 'APP_TIMEOUT',
      })
    }, 35000)
    pending.set(id, { source, childId: data.id, timer })
    sendFrame({
      t: 'call',
      id,
      app: data.appId,
      method: data.method,
      params: data.params === undefined ? {} : data.params,
    })
    return
  }
  if (data.type === 'bf:bridge-subscribe' && typeof data.appId === 'string') {
    sources.add(source)
    subscribe(source, data.appId)
    return
  }
  if (data.type === 'bf:bridge-unsubscribe' && typeof data.appId === 'string') {
    unsubscribe(source, data.appId)
    return
  }
  if (data.type === 'bf:bridge-channel-open' && typeof data.appId === 'string' && typeof data.channel === 'string') {
    sources.add(source)
    const key = channelKey(data.appId, data.channel)
    let binding = channelBindings.get(key)
    if (!binding) {
      binding = { appId: data.appId, channel: data.channel, sources: new Set(), ready: false }
      channelBindings.set(key, binding)
    }
    binding.sources.add(source)
    const ws = liveSocket()
    if (ws) {
      if (binding.ready) {
        postToChild(source, { type: 'bf:bridge-channel-ready', appId: binding.appId, channel: binding.channel })
      } else {
        ws.send(JSON.stringify({ t: 'channel-open', app: binding.appId, channel: binding.channel }))
      }
    } else {
      ensureSocket()
    }
    return
  }
  if (data.type === 'bf:bridge-channel-send' && typeof data.appId === 'string' && typeof data.channel === 'string') {
    const binding = channelBindings.get(channelKey(data.appId, data.channel))
    const ws = liveSocket()
    if (!binding || !binding.sources.has(source) || !ws) return
    try {
      ws.send(JSON.stringify({ t: 'channel-send', app: data.appId, channel: data.channel, data: data.data === undefined ? null : data.data }))
    } catch {
    }
    return
  }
  if (data.type === 'bf:bridge-channel-close' && typeof data.appId === 'string' && typeof data.channel === 'string') {
    const key = channelKey(data.appId, data.channel)
    const binding = channelBindings.get(key)
    if (!binding) return
    binding.sources.delete(source)
    if (binding.sources.size === 0) {
      channelBindings.delete(key)
      closeChannelBinding(binding, true)
    }
  }
}

if (typeof window !== 'undefined') {
  window.addEventListener('message', onWindowMessage)
}

function suspendWidgetBridge(): void {
  if (reconnectTimer !== null) {
    window.clearTimeout(reconnectTimer)
    reconnectTimer = null
  }
  reconnectAttempts = 0
  const ws = socket
  socket = null
  if (ws) {
    try {
      ws.close()
    } catch {
    }
  }
  failPending('APP_BRIDGE_DISCONNECTED')
  for (const binding of channelBindings.values()) {
    binding.ready = false
    if (binding.sources.size) postChannelState(binding, 'bf:bridge-channel-closed')
  }
}

function resumeWidgetBridge(): void {
  if (!isPageVisible() || sources.size === 0) return
  ensureSocket()
}

if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') resumeWidgetBridge()
    else suspendWidgetBridge()
  })
  window.addEventListener('pageshow', () => {
    if (isPageVisible()) resumeWidgetBridge()
  })
  window.addEventListener('pagehide', suspendWidgetBridge)
  window.addEventListener('online', () => {
    if (!isPageVisible()) return
    reconnectAttempts = 0
    ensureSocket()
  })
}

export function registerWidgetSource(source: Window | null | undefined): void {
  if (!source) return
  sources.add(source)
  ensureSocket()
}

export function unregisterWidgetSource(source: Window | null | undefined): void {
  if (!source) return
  sources.delete(source)
  const apps = sourceSubscriptions.get(source)
  if (apps) {
    for (const appId of Array.from(apps)) unsubscribe(source, appId)
  }
  sourceSubscriptions.delete(source)
  for (const [key, binding] of Array.from(channelBindings)) {
    if (!binding.sources.has(source)) continue
    binding.sources.delete(source)
    if (binding.sources.size === 0) {
      channelBindings.delete(key)
      closeChannelBinding(binding, true)
    }
  }
  for (const [id, entry] of Array.from(pending)) {
    if (entry.source !== source) continue
    window.clearTimeout(entry.timer)
    pending.delete(id)
  }
}

export function closeWidgetBridge(): void {
  if (reconnectTimer !== null) {
    window.clearTimeout(reconnectTimer)
    reconnectTimer = null
  }
  reconnectAttempts = 0
  hasConnected = false
  const ws = socket
  socket = null
  if (ws) {
    try {
      ws.close()
    } catch {
    }
  }
  for (const entry of pending.values()) window.clearTimeout(entry.timer)
  pending.clear()
  outbox.length = 0
  sources.clear()
  sourceSubscriptions.clear()
  appSubscriptionCounts.clear()
  channelBindings.clear()
}