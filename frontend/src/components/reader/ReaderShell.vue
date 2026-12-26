<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowLeft, ArrowRight, Loading, Close } from '@element-plus/icons-vue'
import { ElMessage } from '@/utils/message'
import { createEngine } from '@/reader/engines'
import { ProgressTracker } from '@/reader/persistence'
import { useImageViewer } from '@/composables/useImageViewer'
import ReadingNotesPanel from './ReadingNotesPanel.vue'
import type { BookFormat, PageLayout, PageTurnMode, ReaderBookmark, ReaderEngine, TocItem } from '@/reader/types'
import type { ChapterItem, ProgressSlot } from '../../../apps/ebooks/src/ebook'
import type { BookSource } from '@/reader/source'
import { useEbookStore } from '@/stores/ebook'

const props = defineProps<{
  bookId: string
  title: string
  format: BookFormat
  source: BookSource
  chapters?: ChapterItem[]
  encoding?: string
}>()
const emit = defineEmits<{ (e: 'back'): void }>()
const { t } = useI18n()

const ebookStore = useEbookStore()

const viewport = ref<HTMLElement>()
const engine = shallowRef<ReaderEngine>()
const { viewerOpen, viewerUrls, viewerIndex, openViewer, closeViewer } = useImageViewer()

const tocOpen = ref(false)
const bookmarksOpen = ref(false)
const notesOpen = ref(false)
const settingsOpen = ref(false)
const isMobile = ref(false)
const jumpInput = ref('')
// 触屏双指轻点阅读区（桌面端单击中间 / 按 H）隐藏/恢复顶部标题栏与底部进度栏（任何模式下都生效）
const chromeHidden = ref(false)
const chromeHintVisible = ref(false)
const isCoarsePointer = ref(false)
const chromeHintText = computed(() =>
  isCoarsePointer.value ? t('reader.chromeHintTouch') : t('reader.chromeHintDesktop'),
)
const CHROME_HINT_KEY = 'brookfile.reader.chromeHint.v1'
const CHROME_HINT_MS = 4200
let chromeHintTimer: number | null = null

// 顶部/底部栏是覆盖在阅读区之上的浮层：阅读区（.reader-viewport）恒满屏，
// 缩进的只是正文自身（首尾各留一段与栏等高的空白，随内容一起滚动）。
// 于是切换显隐既不改变渲染区尺寸（不触发重排），隐藏栏后又能看到原本压在栏下的正文。
const footerEl = ref<HTMLElement>()
const chromeTop = ref(0)
const chromeBottom = ref(45)
let chromeObserver: ResizeObserver | null = null
let chromeActionOff: (() => void) | null = null
let chromeInsetOff: (() => void) | null = null

// 顶部已迁到宿主统一标题栏：这里只量底部栏，顶部恒为宿主 iframe 之外的区域。
function measureChrome(): void {
  if (footerEl.value) chromeBottom.value = footerEl.value.offsetHeight
}

// PDF 才有「页」：页图、页内位图、按框裁切、框选截图都依赖它。
// 判断集中在这里，下面按 kind 分支时不再逐个写 format === 'pdf'。
const pdfPages = computed(() => props.format === 'pdf')

const state = computed(() => engine.value?.state)
const actions = computed(() => engine.value?.actions ?? [])
const runActions = computed(() => actions.value.filter(a => a.run))
const choiceActions = computed(() => actions.value.filter(a => a.options))
const showToc = computed(() => !!state.value && state.value.toc.length > 0)

type HostChrome = {
  available?: boolean
  setTitle: (title: string) => void
  hideTitle?: () => void
  showTitle?: () => void
  isTitleVisible?: () => boolean
  setTitleOverlay?: (enabled: boolean) => void
  onInset?: (handler: (top: number) => void) => () => void
  setActions: (actions: { id: string, label: string, icon?: string }[]) => void
  clearActions: () => void
  onAction: (handler: (id: string) => void) => () => void
  toggleFullscreen: () => void
}
function getChromeApi(): HostChrome | null {
  const chrome = (window as any).bf?.chrome
  return chrome?.available ? chrome as HostChrome : null
}
function buildChromeActions(): { id: string, label: string, icon?: string }[] {
  const list: { id: string, label: string, icon?: string }[] = [
    { id: 'back', label: t('common.back'), icon: 'back' },
  ]
  if (state.value) list.push({ id: 'bookmarks', label: t('reader.bookmarks'), icon: 'bookmark' })
  if (showToc.value) list.push({ id: 'toc', label: t('reader.toc'), icon: 'toc' })
  list.push({ id: 'fullscreen', label: t('reader.fullscreen'), icon: 'fullscreen' })
  list.push({ id: 'notes', label: t('reader.notes'), icon: 'notes' })
  if (state.value?.ready) list.push({ id: 'settings', label: t('reader.settings'), icon: 'settings' })
  return list
}
function syncChrome(): void {
  const api = getChromeApi()
  if (!api) return
  api.setTitle(`${props.title} · ${props.format.toUpperCase()}`)
  api.setActions(buildChromeActions())
}
function syncChromeTitle(): void {
  const api = getChromeApi()
  if (!api) return
  if (chromeHidden.value) api.hideTitle?.()
  else api.showTitle?.()
}
function onChromeAction(id: string): void {
  if (id === 'back') emit('back')
  else if (id === 'bookmarks') toggleBookmarks()
  else if (id === 'toc') tocOpen.value = !tocOpen.value
  else if (id === 'fullscreen') toggleFullscreen()
  else if (id === 'notes') toggleNotes()
  else if (id === 'settings') settingsOpen.value = !settingsOpen.value
}
watch(
  [() => state.value?.ready, showToc, () => bookmarksOpen.value, () => notesOpen.value],
  syncChrome,
  { immediate: true },
)
watch(chromeHidden, syncChromeTitle, { immediate: true })
watch(
  () => state.value?.ready,
  (ready) => {
    if (ready) maybeShowChromeHint()
  },
  { immediate: true },
)

const LS_TURN = computed(() => `brookfile.reader.${props.format}.turnMode`)
const LS_LAYOUT = computed(() => `brookfile.reader.${props.format}.layout`)

// 只有翻页模式在隐藏工具栏时需要收回底部预留，让分页区域铺满视口；
// 滚动模式保持正文留白不变，避免显隐工具栏改变文档高度导致位置跳动。
const collapseChrome = computed(() => state.value?.turnMode === 'paginated' && props.format !== 'pdf')

// 3 槽自动进度追踪器（initPersistence 中创建）。
let tracker: ProgressTracker | null = null

// 「最近位置」列表：误操作后的恢复点，按本机最近写入排序。
type RecentSlot = { slot: number; coord: string; label: string; updatedAtMs?: number }
const recentSlots = ref<RecentSlot[]>([])
const RECENT_SLOTS_KEY = 'brookfile.reader.recent.'
const CLIENT_ID_KEY = 'brookfile.reader.clientId'
let clientId = ''
let progressChannel: any = null
let channelReconnectTimer = 0
let channelReconnectAttempts = 0
let syncInFlight: Promise<void> | null = null
let lastSyncAt = 0
let destroyed = false
let recentSlotsLoaded = false

function getClientId(): string {
  if (clientId) return clientId
  try {
    const saved = localStorage.getItem(CLIENT_ID_KEY)
    if (saved) {
      clientId = saved
      return clientId
    }
  } catch {
  }
  clientId = typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
    ? crypto.randomUUID()
    : `c-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`
  try { localStorage.setItem(CLIENT_ID_KEY, clientId) } catch {
  }
  return clientId
}

function loadLocalSlots(): RecentSlot[] {
  try {
    const raw = localStorage.getItem(RECENT_SLOTS_KEY + props.bookId)
    if (!raw) return []
    const parsed = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed
      .filter((s) => s && typeof s.slot === 'number' && typeof s.coord === 'string' && s.coord)
      .map((s) => ({
        slot: s.slot,
        coord: s.coord,
        label: typeof s.label === 'string' && s.label ? s.label : s.coord,
        updatedAtMs: Number(s.updatedAtMs) || 0,
      }))
      .slice(0, 3)
  } catch {
    return []
  }
}

function persistLocalSlots(): void {
  try {
    localStorage.setItem(RECENT_SLOTS_KEY + props.bookId, JSON.stringify(recentSlots.value.slice(0, 3)))
  } catch {
  }
}

function upsertRecentSlot(entry: RecentSlot): void {
  recentSlots.value = [
    entry,
    ...recentSlots.value.filter((s) => s.slot !== entry.slot),
  ].slice(0, 3)
  persistLocalSlots()
}

function ensureLocalSlots(serverSlots?: ProgressSlot[]): void {
  if (recentSlotsLoaded) return
  recentSlotsLoaded = true
  const local = loadLocalSlots()
  if (local.length) {
    recentSlots.value = local
    return
  }
  recentSlots.value = (serverSlots || []).map((s) => ({
    slot: s.slot,
    coord: s.content_coord,
    label: s.summary ?? s.content_coord,
    updatedAtMs: s.updated_at_ms || 0,
  })).slice(0, 3)
  if (recentSlots.value.length) persistLocalSlots()
}

function clearChannelReconnect(): void {
  if (channelReconnectTimer) {
    window.clearTimeout(channelReconnectTimer)
    channelReconnectTimer = 0
  }
}

function closeProgressChannel(): void {
  clearChannelReconnect()
  const ch = progressChannel
  progressChannel = null
  if (!ch) return
  ch.onopen = null
  ch.onmessage = null
  ch.onclose = null
  try { ch.close() } catch {
  }
}

function scheduleChannelReconnect(): void {
  if (destroyed || channelReconnectTimer || document.visibilityState !== 'visible') return
  const delay = Math.min(30000, 1000 * Math.pow(2, Math.min(channelReconnectAttempts, 5)))
  channelReconnectAttempts += 1
  channelReconnectTimer = window.setTimeout(() => {
    channelReconnectTimer = 0
    connectProgressChannel()
  }, delay)
}

function connectProgressChannel(): void {
  if (destroyed || !tracker || document.visibilityState !== 'visible') return
  if (progressChannel) return
  const bf = (window as any).bf
  if (!bf || typeof bf.channel !== 'function') return
  let ch: any
  try {
    ch = bf.channel('ebooks')
  } catch {
    return
  }
  progressChannel = ch
  ch.onopen = () => {
    if (progressChannel !== ch || destroyed) return
    channelReconnectAttempts = 0
    if (Date.now() - lastSyncAt > 1500) void syncProgressFromServer()
  }
  ch.onmessage = (data: any) => {
    if (progressChannel !== ch || destroyed) return
    if (!data || data.type !== 'progress' || data.bookId !== props.bookId) return
    tracker?.handleRemoteProgress(data.progress, data.server_time_ms)
  }
  ch.onclose = () => {
    if (progressChannel !== ch) return
    progressChannel = null
    try { ch.close() } catch {
    }
    if (!destroyed && document.visibilityState === 'visible') scheduleChannelReconnect()
  }
}

function syncProgressFromServer(): Promise<void> {
  if (destroyed || !tracker || document.visibilityState !== 'visible') return Promise.resolve()
  if (syncInFlight) return syncInFlight
  lastSyncAt = Date.now()
  const task = (async () => {
    try {
      const prog = await ebookStore.getProgress(props.bookId)
      if (destroyed || document.visibilityState !== 'visible') return
      if (prog.success) {
        ensureLocalSlots(prog.slots)
        tracker?.handleSyncSnapshot(prog)
      }
    } catch {
    }
  })()
  syncInFlight = task.finally(() => {
    syncInFlight = null
  })
  return syncInFlight
}

function resumeReaderSync(): void {
  if (destroyed || document.visibilityState !== 'visible') return
  tracker?.resume()
  connectProgressChannel()
  void syncProgressFromServer()
}

function pauseReaderSync(): void {
  closeProgressChannel()
  tracker?.pause()
}

function onVisibilityChange(): void {
  if (document.visibilityState === 'visible') resumeReaderSync()
  else pauseReaderSync()
}

function onPageShow(): void {
  if (document.visibilityState === 'visible') resumeReaderSync()
}

function onPageHide(): void {
  pauseReaderSync()
}

function onOnline(): void {
  if (document.visibilityState === 'visible') resumeReaderSync()
}

function onFocus(): void {
  if (destroyed || document.visibilityState !== 'visible') return
  if (Date.now() - lastSyncAt > 1500) resumeReaderSync()
}

onMounted(async () => {
  const eng = createEngine(props.format, {
    source: props.source,
    chapters: props.chapters,
    encoding: props.encoding,
    onPositionChange: (jump) => tracker?.onPositionChange(jump),
    onToggleChrome: onEngineToggleChrome,
    onArrowKey: onReaderArrowKey,
    onImageClick: openViewer,
    addBookmark: async (contentCoord, label) => {
      const resp = await ebookStore.addBookmark(props.bookId, contentCoord, label)
      return resp.id
    },
    removeBookmark: (id) => ebookStore.removeBookmark(id),
  })
  engine.value = eng
  const chrome = getChromeApi()
  if (chrome) {
    chromeActionOff = chrome.onAction(onChromeAction)
    chrome.setTitleOverlay?.(true)
    chromeInsetOff = chrome.onInset?.((top) => { chromeTop.value = top }) ?? null
  }
  syncChrome()
  if (viewport.value) await eng.mount(viewport.value)
  applySavedPrefs()
  void initPersistence(eng)
  onResize()
  measureChrome()
  if (typeof ResizeObserver !== 'undefined') {
    chromeObserver = new ResizeObserver(measureChrome)
    if (footerEl.value) chromeObserver.observe(footerEl.value)
  }
  window.addEventListener('resize', onResize)
  window.addEventListener('pageshow', onPageShow)
  window.addEventListener('pagehide', onPageHide)
  window.addEventListener('online', onOnline)
  window.addEventListener('focus', onFocus)
  document.addEventListener('visibilitychange', onVisibilityChange)
  document.addEventListener('keydown', onKeydown)
  document.addEventListener('selectionchange', onSelChange)
})

function checkMobile(): void {
  isMobile.value = window.innerWidth <= 768
}

function onResize(): void {
  checkMobile()
  measureChrome()
}

// 加载书签列表与进度槽：书签填充到引擎内存列表，进度恢复到最新槽位。
async function initPersistence(eng: ReaderEngine): Promise<void> {
  if (!eng.state.ready || destroyed) return
  tracker = new ProgressTracker({
    clientId: getClientId(),
    getContentCoord: () => eng.getContentCoord(),
    applyRemote: (coord) => {
      eng.goToContentCoord(coord)
    },
    onRemoteApplied: (remote) => {
      if (!remote.coord) return
      upsertRecentSlot({
        slot: remote.slot || 1,
        coord: remote.coord,
        label: remote.summary || remote.coord,
        updatedAtMs: remote.updated_at_ms || 0,
      })
    },
    save: (payload) => {
      const text = payload.summary || eng.state.locationLabel || payload.coord
      upsertRecentSlot({ slot: payload.slot, coord: payload.coord, label: text, updatedAtMs: payload.updatedAtMs })
      return ebookStore.saveProgress(props.bookId, payload.slot, payload.coord, text, payload.updatedAtMs, payload.clientId)
    },
  })
  let loadedOk = false
  try {
    const [prog, bms] = await Promise.all([
      ebookStore.getProgress(props.bookId),
      ebookStore.listBookmarks(props.bookId),
    ])
    lastSyncAt = Date.now()
    if (!eng.state.ready || destroyed) {
      tracker?.dispose()
      tracker = null
      return
    }
    if (bms.success) {
      eng.state.bookmarks = bms.bookmarks.map((b) => ({
        id: b.id,
        label: b.summary ?? b.content_coord,
        location: b.content_coord,
      }))
    }
    if (prog.success) {
      loadedOk = true
      ensureLocalSlots(prog.slots)
      const coord = tracker.applyInitialProgress(prog)
      tracker.restore(coord)
    }
  } catch {
  }
  if (!destroyed && document.visibilityState === 'visible') {
    tracker?.resume()
    connectProgressChannel()
    if (!loadedOk) void syncProgressFromServer()
  }
}

function applySavedPrefs(): void {
  const eng = engine.value
  if (!eng) return
  const turn = localStorage.getItem(LS_TURN.value)
  const layout = localStorage.getItem(LS_LAYOUT.value)
  if (turn === 'scroll' || turn === 'paginated') eng.setPageTurnMode(turn)
  if (layout === 'single' || layout === 'double') eng.setPageLayout(layout)
}

function persistPagePrefs(fallbackTurn?: PageTurnMode, fallbackLayout?: PageLayout): void {
  const st = engine.value?.state
  const turn = st?.turnMode ?? fallbackTurn
  const layout = st?.layout ?? fallbackLayout
  if (turn) localStorage.setItem(LS_TURN.value, turn)
  if (layout) localStorage.setItem(LS_LAYOUT.value, layout)
}

function onTurn(mode: PageTurnMode): void {
  engine.value?.setPageTurnMode(mode)
  persistPagePrefs(mode)
}

function onLayout(layout: PageLayout): void {
  engine.value?.setPageLayout(layout)
  persistPagePrefs(undefined, layout)
}

onUnmounted(() => {
  destroyed = true
  closeProgressChannel()
  tracker?.flushNow()
  tracker?.dispose()
  tracker = null
  syncInFlight = null
  closeViewer()
  engine.value?.destroy()
  cancelBodyTwoFingerTap()
  if (suppressBodyClickResetTimer !== null) {
    window.clearTimeout(suppressBodyClickResetTimer)
    suppressBodyClickResetTimer = null
  }
  dismissChromeHint()
  chromeObserver?.disconnect()
  chromeObserver = null
  chromeActionOff?.()
  chromeActionOff = null
  chromeInsetOff?.()
  chromeInsetOff = null
  const chrome = getChromeApi()
  chrome?.setTitleOverlay?.(false)
  chrome?.showTitle?.()
  chrome?.clearActions()
  window.removeEventListener('resize', onResize)
  window.removeEventListener('pageshow', onPageShow)
  window.removeEventListener('pagehide', onPageHide)
  window.removeEventListener('online', onOnline)
  window.removeEventListener('focus', onFocus)
  document.removeEventListener('visibilitychange', onVisibilityChange)
  document.removeEventListener('keydown', onKeydown)
  document.removeEventListener('selectionchange', onSelChange)
})

// 翻页模式下左/右区域短按翻页；桌面端单击中间、触屏双指轻点切换工具栏显隐，
// 不再占用长按，避免与 EPUB/PDF 的原生长按选词冲突。滚动模式与 PDF 也只响应桌面端中间单击。
// 正在框选截图/选择引用文本、点到侧边面板或引用提示条、以及存在文本选中时不触发。
// 侧边面板与顶底栏同收同放：面板自身也吃 chrome-hidden，状态不动（组件保持挂载），
// 栏恢复时面板自动回来。窄屏下面板铺满整屏、阅读区不可达，所以这段只会在「没开面板」时被点到。
//
// 判定用 composedPath 而不是 e.target.closest()：点击面板里的条目会立刻改状态（打开笔记切编辑态、
// 点目录项收起目录），Vue 在「监听器执行完的微任务检查点」就把被点元素所在的子树 patch 掉了，
// 事件冒泡到这里时 target 已脱离文档树——closest 上溯不到面板，会被误判成「点了空白」。
// composedPath 在派发时就已固定，不受之后 DOM 变更影响。
const PANEL_SELECTOR = '.reader-toc, .reader-bookmarks, .reader-notes, .reference-bar'
// 翻页模式下左右翻页区各占 30%，中间 40% 留给显隐工具栏。
const PAGINATED_TAP_EDGE = 0.3
const TWO_FINGER_TAP_MS = 400
const TWO_FINGER_LIFT_SETTLE_MS = 90
const TWO_FINGER_MOVE_TOLERANCE = 12
const TOUCH_TAP_GUARD_MS = 700
function hitPanel(e: Event): boolean {
  return e.composedPath().some((node) => node instanceof Element && node.matches(PANEL_SELECTOR))
}
function dismissChromeHint(): void {
  if (chromeHintTimer !== null) {
    window.clearTimeout(chromeHintTimer)
    chromeHintTimer = null
  }
  chromeHintVisible.value = false
}
function maybeShowChromeHint(): void {
  if (chromeHintVisible.value || chromeHintTimer !== null) return
  try {
    if (localStorage.getItem(CHROME_HINT_KEY) === '1') return
    localStorage.setItem(CHROME_HINT_KEY, '1')
  } catch {
    // 隐私模式等 localStorage 不可用时仍展示一次，不阻塞阅读
  }
  isCoarsePointer.value =
    typeof window.matchMedia === 'function' && window.matchMedia('(pointer: coarse)').matches
  chromeHintVisible.value = true
  chromeHintTimer = window.setTimeout(() => {
    chromeHintVisible.value = false
    chromeHintTimer = null
  }, CHROME_HINT_MS)
}
let chromeToggleChain: Promise<void> = Promise.resolve()
function toggleChrome(): void {
  dismissChromeHint()
  const st = state.value
  // 滚动模式和 PDF 翻页模式下顶底栏都是纯覆盖层，视口尺寸与正文留白都不变，直接切显隐。
  if (st?.turnMode !== 'paginated' || props.format === 'pdf') {
    chromeHidden.value = !chromeHidden.value
    return
  }
  const apply = async (): Promise<void> => {
    const anchor = engine.value?.preparePaginatedLayout?.() ?? null
    chromeHidden.value = !chromeHidden.value
    await nextTick()
    await engine.value?.refreshPaginatedLayout?.(anchor)
  }
  chromeToggleChain = chromeToggleChain.then(apply).catch(() => {})
}
function inMiddleZone(clientX: number, clientY: number, el: HTMLElement | undefined): boolean {
  if (!el) return false
  const rect = el.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return false
  if (clientY < rect.top || clientY > rect.bottom) return false
  const x = clientX - rect.left
  return x >= rect.width * PAGINATED_TAP_EDGE && x <= rect.width * (1 - PAGINATED_TAP_EDGE)
}
let lastPointerType = ''
let lastTouchAt = 0
let suppressNextBodyClick = false
let suppressBodyClickResetTimer: number | null = null
function suppressNextBodyClickOnce(): void {
  suppressNextBodyClick = true
  if (suppressBodyClickResetTimer !== null) window.clearTimeout(suppressBodyClickResetTimer)
  suppressBodyClickResetTimer = window.setTimeout(() => {
    suppressNextBodyClick = false
    suppressBodyClickResetTimer = null
  }, 600)
}
function isTouchTap(e: MouseEvent): boolean {
  const tagged = (e as MouseEvent & { __bfInputType?: string }).__bfInputType
  if (tagged) return tagged === 'touch'
  return lastPointerType === 'touch' || Date.now() - lastTouchAt < TOUCH_TAP_GUARD_MS
}
function triggerChromeToggle(): void {
  if (typeof navigator !== 'undefined' && navigator.vibrate) navigator.vibrate(10)
  toggleChrome()
}
function onEngineToggleChrome(): void {
  if (captureActive.value || referencing.value) return
  triggerChromeToggle()
}
type BodyTwoFingerTap = {
  startedAt: number
  points: Map<number, { x: number; y: number }>
  distance: number
  valid: boolean
}
let bodyTwoFingerTap: BodyTwoFingerTap | null = null
let bodyTwoFingerFinishTimer: number | null = null
function touchDistance(a: Touch, b: Touch): number {
  return Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)
}
function cancelBodyTwoFingerTap(): void {
  if (bodyTwoFingerFinishTimer !== null) {
    window.clearTimeout(bodyTwoFingerFinishTimer)
    bodyTwoFingerFinishTimer = null
  }
  bodyTwoFingerTap = null
}
function finishBodyTwoFingerTap(): void {
  const tap = bodyTwoFingerTap
  cancelBodyTwoFingerTap()
  if (!tap || !tap.valid || Date.now() - tap.startedAt > TWO_FINGER_TAP_MS) return
  if (captureActive.value || referencing.value || selectionText()) return
  suppressNextBodyClickOnce()
  triggerChromeToggle()
}
function onBodyPointerDown(e: PointerEvent): void {
  lastPointerType = e.pointerType
  if (e.pointerType === 'touch') lastTouchAt = Date.now()
}
function onBodyTouchStart(e: TouchEvent): void {
  lastTouchAt = Date.now()
  if (bodyTwoFingerTap) {
    cancelBodyTwoFingerTap()
    return
  }
  if (e.touches.length === 2) {
    if (captureActive.value || referencing.value) return
    if (hitPanel(e)) return
    if (selectionText()) return
    const target = e.target as Element | null
    if (target?.closest?.('a, button, input, textarea, select, .el-input, .el-select, .el-button')) {
      return
    }
    const a = e.touches[0]!
    const b = e.touches[1]!
    bodyTwoFingerTap = {
      startedAt: Date.now(),
      points: new Map<number, { x: number; y: number }>([
        [a.identifier, { x: a.clientX, y: a.clientY }],
        [b.identifier, { x: b.clientX, y: b.clientY }],
      ]),
      distance: touchDistance(a, b),
      valid: true,
    }
  }
}
function onBodyTouchMove(e: TouchEvent): void {
  const tap = bodyTwoFingerTap
  if (!tap || !tap.valid) return
  if (e.touches.length > 2) {
    tap.valid = false
    return
  }
  for (const touch of Array.from(e.touches)) {
    const start = tap.points.get(touch.identifier)
    if (!start || Math.hypot(touch.clientX - start.x, touch.clientY - start.y) > TWO_FINGER_MOVE_TOLERANCE) {
      tap.valid = false
      return
    }
  }
  if (
    e.touches.length === 2 &&
    Math.abs(touchDistance(e.touches[0]!, e.touches[1]!) - tap.distance) > TWO_FINGER_MOVE_TOLERANCE
  ) {
    tap.valid = false
  }
}
function onBodyTouchEnd(e: TouchEvent): void {
  lastTouchAt = Date.now()
  const tap = bodyTwoFingerTap
  if (!tap) return
  if (e.touches.length === 0) {
    finishBodyTwoFingerTap()
    return
  }
  if (!tap.valid || bodyTwoFingerFinishTimer !== null) return
  // 两指抬起会有先后两个 touchend；若第二指迟迟没有抬起事件，短暂等待后按已抬起处理。
  if (Date.now() - tap.startedAt <= TWO_FINGER_TAP_MS) {
    bodyTwoFingerFinishTimer = window.setTimeout(() => {
      bodyTwoFingerFinishTimer = null
      finishBodyTwoFingerTap()
    }, TWO_FINGER_LIFT_SETTLE_MS)
  }
}
function onBodyTouchCancel(): void {
  cancelBodyTwoFingerTap()
}
function onBodyTap(e: MouseEvent): void {
  if (suppressNextBodyClick) {
    suppressNextBodyClick = false
    if (suppressBodyClickResetTimer !== null) {
      window.clearTimeout(suppressBodyClickResetTimer)
      suppressBodyClickResetTimer = null
    }
    return
  }
  if (captureActive.value || referencing.value) return
  if (hitPanel(e)) return
  if (selectionText()) return
  const st = state.value
  if (!st) return
  const body = e.currentTarget as HTMLElement
  const rect = body.getBoundingClientRect()
  if (rect.width <= 0) return
  const x = e.clientX - rect.left
  if (x < 0 || x > rect.width) return
  const touchTap = isTouchTap(e)
  if (st.turnMode === 'paginated' && props.format !== 'pdf') {
    if (x < rect.width * PAGINATED_TAP_EDGE) {
      if (st.canPrev) engine.value?.goPrev()
      return
    }
    if (x > rect.width * (1 - PAGINATED_TAP_EDGE)) {
      if (st.canNext) engine.value?.goNext()
      return
    }
  }
  if (!touchTap && inMiddleZone(e.clientX, e.clientY, body)) toggleChrome()
}
// 对整个文档全屏：全屏根为 <html>，Element Plus 挂载到 body 的浮层（下拉、气泡、消息）
// 才能落在全屏子树内；若只对 .reader-shell 全屏，这些浮层会被浏览器裁掉。
function toggleFullscreen(): void {
  const api = getChromeApi()
  if (api) {
    api.toggleFullscreen()
    return
  }
  if (!document.fullscreenElement) document.documentElement.requestFullscreen?.()
  else document.exitFullscreen?.()
}
function onTocClick(item: TocItem): void {
  engine.value?.goToToc(item)
  tocOpen.value = false
}
function onBookmarkToggle(): void {
  engine.value?.toggleBookmark()
}
function toggleBookmarks(): void {
  bookmarksOpen.value = !bookmarksOpen.value
  notesOpen.value = false
}
function toggleNotes(): void {
  notesOpen.value = !notesOpen.value
  bookmarksOpen.value = false
}

// —— 截图/引用 —— 由笔记面板触发
// PDF：覆盖阅读区拖拽框选，截取 pdf.js 画布对应区域返回 dataURL
// EPUB/TXT：进入文本选择模式，返回用户选中的引用文本
const captureActive = ref(false)
const captureEl = ref<HTMLElement>()
const captureRect = ref({ x: 0, y: 0, w: 0, h: 0, active: false })
const referencing = ref(false)
const hasSelection = ref(false)
let captureResolve: ((v: string | null) => void) | null = null
let captureStart: { x: number; y: number } | null = null

// EPUB 正文渲染在 epubjs 的 iframe 内，选择需从 iframe 文档读取
function iframeDoc(): Document | null {
  if (props.format !== 'epub') return null
  const iframe = viewport.value?.querySelector('iframe') as HTMLIFrameElement | null
  return iframe?.contentDocument ?? null
}

function selDoc(): Document | null {
  return iframeDoc() ?? document
}

function selectionText(): string {
  return selDoc()?.getSelection()?.toString().trim() ?? ''
}

// 取数期间面板让位：面板由 css class 隐藏（组件保持挂载，编辑态与会话都不丢），
// 取数结束后 class 自然摘掉，面板回到原位，无需另记「刚才开的是哪一个」。
function requestCapture(): Promise<string | null> {
  return new Promise<string | null>((resolve) => {
    captureResolve = resolve
    if (pdfPages.value) {
      captureActive.value = true
    } else {
      referencing.value = true
      iframeDoc()?.addEventListener('selectionchange', onSelChange)
    }
  })
}

// 笔记面板的位置标记：标签取界面底部同一句，coord 由引擎产出供回跳
function notePosition(): { label: string; coord: string | null } {
  return {
    label: state.value?.locationLabel ?? '',
    coord: engine.value?.getContentCoord() ?? null,
  }
}

function locateNote(coord: string): boolean {
  const ok = engine.value?.goToContentCoord(coord) ?? false
  if (ok) tracker?.onPositionChange(false)
  // 窄屏面板铺满整屏，跳了也看不见，成功就顺手放下（桌面端是侧栏，留着继续写）
  if (ok && isMobile.value) notesOpen.value = false
  return ok
}

function cancelCapture(): void {
  captureStart = null
  captureRect.value = { x: 0, y: 0, w: 0, h: 0, active: false }
  captureActive.value = false
  captureResolve?.(null)
}

function onCaptureDown(e: PointerEvent): void {
  if (e.pointerType === 'mouse' && e.button !== 0) return
  if (!captureEl.value) return
  const r = captureEl.value.getBoundingClientRect()
  captureStart = { x: e.clientX - r.left, y: e.clientY - r.top }
  captureRect.value = { x: captureStart.x, y: captureStart.y, w: 0, h: 0, active: true }
}

function onCaptureMove(e: PointerEvent): void {
  if (!captureStart || !captureEl.value) return
  const r = captureEl.value.getBoundingClientRect()
  const x = e.clientX - r.left
  const y = e.clientY - r.top
  captureRect.value = {
    x: Math.min(captureStart.x, x),
    y: Math.min(captureStart.y, y),
    w: Math.abs(x - captureStart.x),
    h: Math.abs(y - captureStart.y),
    active: true,
  }
}

async function onCaptureUp(): Promise<void> {
  if (!captureStart) return
  const rect = captureRect.value
  captureStart = null
  if (rect.w < 8 || rect.h < 8) {
    cancelCapture()
    return
  }
  const vp = viewport.value
  const ol = captureEl.value
  if (!vp || !ol) {
    cancelCapture()
    return
  }
  try {
    const dataUrl = capturePdfRegion(rect, vp, ol)
    if (!dataUrl) throw new Error('empty')
    captureActive.value = false
    captureRect.value = { x: 0, y: 0, w: 0, h: 0, active: false }
    captureResolve?.(dataUrl)
  } catch {
    captureResolve?.(null)
    captureActive.value = false
  }
  captureResolve = null
}

// 从 pdf.js 渲染的画布中抠取选区像素，避免整页 DOM 截图
function capturePdfRegion(
  rect: { x: number; y: number; w: number; h: number },
  vp: HTMLElement,
  ol: HTMLElement,
): string | null {
  const olRect = ol.getBoundingClientRect()
  const dpr = window.devicePixelRatio || 1
  const out = document.createElement('canvas')
  out.width = Math.max(1, Math.round(rect.w * dpr))
  out.height = Math.max(1, Math.round(rect.h * dpr))
  const ctx = out.getContext('2d')
  if (!ctx) return null
  ctx.fillStyle = '#fff'
  ctx.fillRect(0, 0, out.width, out.height)
  ctx.scale(dpr, dpr)

  let hit = false
  const canvases = Array.from(vp.querySelectorAll('canvas'))
  for (const c of canvases) {
    const cr = c.getBoundingClientRect()
    const cx = cr.left - olRect.left
    const cy = cr.top - olRect.top
    const iw = Math.min(rect.x + rect.w, cx + cr.width) - Math.max(rect.x, cx)
    const ih = Math.min(rect.y + rect.h, cy + cr.height) - Math.max(rect.y, cy)
    if (iw <= 0 || ih <= 0) continue
    hit = true
    const sxScale = c.width / cr.width
    const syScale = c.height / cr.height
    ctx.drawImage(
      c,
      (Math.max(rect.x, cx) - cx) * sxScale,
      (Math.max(rect.y, cy) - cy) * syScale,
      iw * sxScale,
      ih * syScale,
      Math.max(rect.x, cx) - rect.x,
      Math.max(rect.y, cy) - rect.y,
      iw,
      ih,
    )
  }
  return hit ? out.toDataURL('image/png') : null
}

function onSelChange(): void {
  if (!referencing.value) return
  hasSelection.value = selectionText().length > 0
}

function confirmReference(): void {
  const text = selectionText()
  if (!text) {
    cancelReference()
    return
  }
  selDoc()?.getSelection()?.removeAllRanges()
  referencing.value = false
  hasSelection.value = false
  captureResolve?.(text)
  captureResolve = null
}

function cancelReference(): void {
  selDoc()?.getSelection()?.removeAllRanges()
  referencing.value = false
  hasSelection.value = false
  captureResolve?.(null)
  captureResolve = null
}

const SCROLL_ARROW_STEP = 120
function scrollByArrow(direction: 'prev' | 'next'): void {
  const st = state.value
  if (!st?.ready || st.turnMode !== 'scroll') return
  if (captureActive.value || referencing.value || viewerOpen.value || settingsOpen.value) return
  const root = viewport.value
  if (!root) return
  const target = props.format === 'epub'
    ? root.querySelector<HTMLElement>('.epub-container') ?? root
    : root
  target.scrollBy({
    top: direction === 'prev' ? -SCROLL_ARROW_STEP : SCROLL_ARROW_STEP,
    behavior: 'smooth',
  })
}
function turnPageByArrow(direction: 'prev' | 'next'): void {
  const st = state.value
  if (!st?.ready || st.turnMode !== 'paginated') return
  if (captureActive.value || referencing.value || viewerOpen.value || settingsOpen.value) return
  if (direction === 'prev') engine.value?.goPrev()
  else engine.value?.goNext()
}
function onReaderArrowKey(direction: 'prev' | 'next'): void {
  if (state.value?.turnMode === 'paginated') turnPageByArrow(direction)
  else scrollByArrow(direction)
}
function onKeydown(e: KeyboardEvent): void {
  if (e.key === 'Escape') {
    if (captureActive.value) cancelCapture()
    else if (referencing.value) cancelReference()
    return
  }
  const target = e.target as HTMLElement | null
  const editable = target?.isContentEditable || (!!target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName))
  if ((e.key === 'h' || e.key === 'H') && !e.ctrlKey && !e.metaKey && !e.altKey && !e.isComposing) {
    if (editable) return
    if (captureActive.value || referencing.value) return
    e.preventDefault()
    triggerChromeToggle()
    return
  }
  if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.isComposing) return
  const st = state.value
  if (!st?.ready || editable) return
  const isUp = e.key === 'ArrowUp'
  const isDown = e.key === 'ArrowDown'
  const direction = e.key === 'ArrowLeft' || isUp
    ? 'prev'
    : e.key === 'ArrowRight' || isDown
      ? 'next'
      : null
  if (!direction) return
  if (hitPanel(e)) return
  if (captureActive.value || referencing.value || viewerOpen.value || settingsOpen.value) return
  if (st.turnMode === 'paginated') {
    e.preventDefault()
    turnPageByArrow(direction)
  } else if (isUp || isDown) {
    e.preventDefault()
    scrollByArrow(direction)
  }
}
function onBookmarkClick(item: ReaderBookmark): void {
  engine.value?.goToBookmark(item)
  bookmarksOpen.value = false
}
function onBookmarkRemove(item: ReaderBookmark): void {
  engine.value?.removeBookmark(item.id)
}
function onRecentClick(s: { slot: number; coord: string }): void {
  const ok = engine.value?.goToContentCoord(s.coord)
  if (ok) tracker?.onPositionChange(true)
  bookmarksOpen.value = false
}
function onJump(): void {
  const v = jumpInput.value.trim()
  if (!v) return
  const ok = engine.value?.goToLocation(v)
  if (!ok) ElMessage.warning({ __key: 'reader.invalidLocation' })
  jumpInput.value = ''
}
</script>

<template>
  <div
    class="reader-shell"
    :class="{ 'is-mobile': isMobile }"
    :style="{
      '--bf-chrome-top': (chromeHidden && collapseChrome ? 0 : chromeTop) + 'px',
      '--bf-chrome-bottom': (chromeHidden && collapseChrome ? 0 : chromeBottom) + 'px',
    }"
  >
    <el-popover
      v-if="state && state.ready"
      v-model:visible="settingsOpen"
      placement="bottom-end"
      :width="300"
      trigger="click"
      :teleported="false"
      popper-class="reader-settings-popover"
    >
      <template #reference>
        <span class="settings-anchor" />
      </template>
      <div class="settings-panel">
          <div class="settings-row">
            <span class="settings-label">{{ t('reader.modeLabel') }}</span>
            <el-button-group>
              <el-button size="small" :type="state.turnMode === 'scroll' ? 'primary' : ''" @click="onTurn('scroll')">{{ t('reader.scrollMode') }}</el-button>
              <el-button size="small" :type="state.turnMode === 'paginated' ? 'primary' : ''" @click="onTurn('paginated')">{{ t('reader.paginatedMode') }}</el-button>
            </el-button-group>
          </div>
          <div class="settings-row">
            <span class="settings-label">{{ t('reader.layoutLabel') }}</span>
            <el-button-group>
              <el-button size="small" :type="state.layout === 'single' ? 'primary' : ''" @click="onLayout('single')">{{ t('reader.singlePage') }}</el-button>
              <el-button size="small" :type="state.layout === 'double' ? 'primary' : ''" @click="onLayout('double')">{{ t('reader.doublePage') }}</el-button>
            </el-button-group>
          </div>
          <div v-if="runActions.length" class="settings-row">
            <span class="settings-label">{{ format === 'pdf' ? t('reader.zoomLabel') : t('reader.contentSizeLabel') }}</span>
            <el-button
              v-for="a in runActions"
              :key="a.key"
              text
              :title="t(a.title)"
              @click="a.run?.()"
            >
              <el-icon><component :is="a.icon" /></el-icon>
            </el-button>
          </div>
          <div v-for="a in choiceActions" :key="a.key" class="settings-row">
            <span class="settings-label">{{ t(a.title) }}</span>
            <div class="settings-options">
              <el-button
                v-for="o in a.options?.() ?? []"
                :key="o.key"
                size="small"
                :type="o.active ? 'primary' : ''"
                plain
                @click="a.select?.(o.key)"
              >
                <span v-if="o.color" class="theme-dot" :style="{ background: o.color }" />
                <span>{{ o.text ?? (o.label ? t(o.label) : '') }}</span>
              </el-button>
            </div>
          </div>
        </div>
      </el-popover>

    <div
      class="reader-body"
      @pointerdown="onBodyPointerDown"
      @touchstart.passive="onBodyTouchStart"
      @touchmove.passive="onBodyTouchMove"
      @touchend.passive="onBodyTouchEnd"
      @touchcancel.passive="onBodyTouchCancel"
      @click="onBodyTap"
    >
      <div v-if="showToc && tocOpen" class="reader-toc" :class="{ 'chrome-hidden': chromeHidden }">
        <div
          v-for="item in state?.toc ?? []"
          :key="item.id"
          class="toc-item"
          :style="{ paddingLeft: 8 + (item.level || 0) * 14 + 'px' }"
          @click="onTocClick(item)"
        >
          {{ item.label }}
        </div>
      </div>

      <div class="reader-viewport" ref="viewport">
        <div v-if="!state || state.loading" class="reader-center">
          <el-icon class="is-loading" :size="28"><Loading /></el-icon>
          <span class="center-text">{{ t('reader.loading') }}</span>
        </div>
        <div v-else-if="state.error" class="reader-center">
          <el-result icon="error" :title="t('reader.loadError')" :sub-title="state.error" />
        </div>
      </div>

      <div v-if="bookmarksOpen" class="reader-bookmarks" :class="{ 'chrome-hidden': chromeHidden }">
        <template v-if="recentSlots.length">
          <div class="panel-section-title">{{ t('reader.recentPositions') }}</div>
          <div
            v-for="s in recentSlots"
            :key="s.slot"
            class="bm-item recent-item"
            @click="onRecentClick(s)"
          >
            <span class="bm-label" :title="s.label">{{ s.label }}</span>
          </div>
        </template>
        <div class="panel-section-title">{{ t('reader.bookmarks') }}</div>
        <el-button
          v-if="state"
          class="bm-add"
          size="small"
          type="primary"
          plain
          :disabled="state.bookmarked"
          @click="onBookmarkToggle"
        >
          {{ t('reader.addBookmark') }}
        </el-button>
        <div v-if="!state?.bookmarks.length" class="bm-empty">{{ t('reader.noBookmarks') }}</div>
        <div
          v-for="b in state?.bookmarks ?? []"
          :key="b.id"
          class="bm-item bookmark-item"
          @click="onBookmarkClick(b)"
        >
          <span class="bm-label" :title="b.label">{{ b.label }}</span>
          <el-icon class="bm-del" @click.stop="onBookmarkRemove(b)"><Close /></el-icon>
        </div>
      </div>

      <div
        v-if="notesOpen"
        class="reader-notes"
        :class="{ 'reader-notes-hidden': referencing || captureActive, 'chrome-hidden': chromeHidden }"
      >
        <ReadingNotesPanel
          :book-id="bookId"
          :format="format"
          :capture="requestCapture"
          :get-position="notePosition"
          :locate="locateNote"
          @close="notesOpen = false"
        />
      </div>

      <div
        v-if="referencing"
        class="reference-bar"
        @mousedown.prevent
        @pointerdown.prevent
      >
        <span>{{ t('reader.aiRefHint') }}</span>
        <el-button
          size="small"
          type="primary"
          :disabled="!hasSelection"
          @click="confirmReference"
        >
          {{ t('reader.aiRefSend') }}
        </el-button>
        <el-button size="small" text @click="cancelReference">{{ t('common.cancel') }}</el-button>
      </div>

      <div
        v-if="captureActive"
        ref="captureEl"
        class="capture-overlay"
        @pointerdown="onCaptureDown"
        @pointermove="onCaptureMove"
        @pointerup="onCaptureUp"
        @contextmenu.prevent
      >
        <div class="capture-hint">
          <span>{{ t('reader.aiCaptureHint') }}</span>
          <el-button text size="small" @click.stop="cancelCapture">{{ t('common.cancel') }}</el-button>
        </div>
        <div
          v-if="captureRect.active"
          class="capture-box"
          :style="{
            left: captureRect.x + 'px',
            top: captureRect.y + 'px',
            width: captureRect.w + 'px',
            height: captureRect.h + 'px',
          }"
        />
      </div>
    </div>

    <div ref="footerEl" class="reader-footer" :class="{ 'chrome-hidden': chromeHidden, 'no-anim': collapseChrome }">
      <el-button text :disabled="!state || !state.canPrev" @click="engine?.goPrev()">
        <el-icon><ArrowLeft /></el-icon>
      </el-button>
      <span class="loc-label">{{ state?.locationLabel || '' }}</span>
      <el-input
        v-model="jumpInput"
        class="jump-input"
        size="small"
        :placeholder="t('reader.jump')"
        @keyup.enter="onJump"
      />
      <el-button text :disabled="!state || !state.canNext" @click="engine?.goNext()">
        <el-icon><ArrowRight /></el-icon>
      </el-button>
      <el-progress
        class="reader-progress"
        :percentage="Math.round((state?.progress || 0) * 100)"
        :show-text="false"
      />
    </div>

    <transition name="reader-hint">
      <div v-if="chromeHintVisible" class="reader-chrome-hint">{{ chromeHintText }}</div>
    </transition>

    <el-image-viewer
      v-if="viewerOpen"
      :url-list="viewerUrls"
      :initial-index="viewerIndex"
      :z-index="3000"
      hide-on-click-modal
      @close="closeViewer"
    />
  </div>
</template>

<style scoped>
.reader-shell {
  position: fixed;
  inset: 0;
  z-index: 2000;
  display: flex;
  flex-direction: column;
  background: var(--el-bg-color);
}
.settings-anchor {
  position: absolute;
  top: calc(var(--bf-chrome-top, 49px) + 8px);
  right: 12px;
  width: 1px;
  height: 1px;
  pointer-events: none;
}
.reader-toolbar {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  transition: opacity 0.18s ease, visibility 0.18s;
}
/* 隐藏只切可见性：元素仍在布局中，栏高与渲染区尺寸都不变 */
.chrome-hidden {
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
}
/* 侧边面板跟随顶底栏一起收放：同样只切可见性，组件保持挂载（会话与滚动位置都不丢） */
.reader-toc,
.reader-bookmarks,
.reader-notes {
  transition: opacity 0.18s ease, visibility 0.18s;
}
.reader-title {
  font-weight: 600;
  max-width: 40%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.spacer {
  flex: 1;
}
.settings-panel {
  display: flex;
  flex-direction: column;
}
.settings-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 2px;
}
.settings-label {
  flex-shrink: 0;
  min-width: 56px;
  font-size: 13px;
  color: var(--el-text-color-secondary);
}
.settings-options {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}
.theme-dot {
  width: 14px;
  height: 14px;
  border-radius: 4px;
  border: 1px solid var(--el-border-color-darker);
  margin-right: 4px;
  flex-shrink: 0;
}
.reader-toolbar .el-button + .el-button {
  margin-left: 0;
}
.format-tag {
  font-family: monospace;
}
.reader-body {
  flex: 1;
  min-height: 0;
  position: relative;
  overflow: hidden;
}
.reader-toc {
  position: absolute;
  top: var(--bf-chrome-top, 49px);
  bottom: var(--bf-chrome-bottom, 45px);
  left: 0;
  z-index: 5;
  width: 240px;
  border-right: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  overflow: auto;
  padding: 8px;
  box-shadow: 2px 0 8px rgba(0, 0, 0, 0.06);
}
.toc-item {
  padding: 6px 8px;
  cursor: pointer;
  border-radius: 4px;
  font-size: 13px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.toc-item:hover {
  background: var(--el-fill-color-light);
}
.reader-viewport {
  position: absolute;
  inset: 0;
  overflow: auto;
  padding: 12px;
  background: var(--el-fill-color-blank);
}
/* 正文首尾留白：与顶/底栏等高，属于滚动内容自身。
   正文因此可以滚到栏下方，隐藏栏时被它盖住的部分即显露出来。 */
.reader-viewport :deep(.pdf-content),
.reader-viewport :deep(.txt-content) {
  padding-top: var(--bf-chrome-top, 49px);
  padding-bottom: var(--bf-chrome-bottom, 45px);
}
/* EPUB 的滚动发生在 epubjs 自建的 .epub-container 上，滚动条属于它。
   若把 stage 按栏高内缩，滚动条两端会各空一节，所以 stage 铺满整屏，
   首尾留白与左右内边距改做在容器的 padding 上——与 PDF/TXT 一样属于滚动内容自身。 */
.reader-viewport :deep(.epub-stage) {
  position: absolute;
  inset: 0;
}
.reader-viewport :deep(.epub-container) {
  padding: var(--bf-chrome-top, 49px) 12px var(--bf-chrome-bottom, 45px);
}
.reader-center {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  min-height: 60vh;
  gap: 10px;
  color: var(--el-text-color-secondary);
}
.center-text {
  font-size: 13px;
}
.pdf-content {
  display: flex;
  flex-direction: column;
  align-items: center;
  width: 100%;
}
.pdf-spread {
  display: flex;
  flex-direction: row;
  flex-wrap: nowrap;
  justify-content: center;
  align-items: flex-start;
  gap: 16px;
  width: 100%;
}
.pdf-page {
  background: #fff;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.15);
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  flex-shrink: 0;
}
.reader-bookmarks {
  position: absolute;
  top: var(--bf-chrome-top, 49px);
  bottom: var(--bf-chrome-bottom, 45px);
  right: 0;
  z-index: 5;
  width: 240px;
  border-left: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  overflow: auto;
  padding: 8px;
  box-shadow: -2px 0 8px rgba(0, 0, 0, 0.06);
}
.reader-notes {
  position: absolute;
  top: var(--bf-chrome-top, 49px);
  bottom: var(--bf-chrome-bottom, 45px);
  right: 0;
  z-index: 5;
  width: 340px;
  border-left: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  overflow: hidden;
  box-shadow: -2px 0 8px rgba(0, 0, 0, 0.06);
}
.reader-notes-hidden {
  display: none;
}
/* 窄屏空间不够：面板横向铺满、纵向铺满「阅读区」，不再做部分悬浮遮挡，正文一点不露。
   顶底栏必须留在面板之外且可点——用户要靠顶栏按钮关掉面板回头对照正文，盖住栏就没出口了。
   故这里只补横向（纵向沿用桌面那套 --bf-chrome-top/bottom 内缩），
   z-index 压在顶底栏（20）之下，即使栏高变量在首次量取前还是兜底值，栏也不会被盖住。 */
.reader-shell.is-mobile .reader-notes {
  left: 0;
  right: 0;
  width: auto;
  z-index: 15;
  border-left: none;
  box-shadow: none;
}
.capture-overlay {
  position: absolute;
  top: var(--bf-chrome-top, 49px);
  bottom: var(--bf-chrome-bottom, 45px);
  left: 0;
  right: 0;
  z-index: 30;
  background: rgba(0, 0, 0, 0.05);
  cursor: crosshair;
  touch-action: none;
}
.reference-bar {
  position: absolute;
  top: calc(var(--bf-chrome-top, 49px) + 12px);
  left: 50%;
  transform: translateX(-50%);
  z-index: 30;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  box-shadow: 0 2px 12px rgba(0, 0, 0, 0.12);
  font-size: 13px;
  color: var(--el-text-color-secondary);
  white-space: nowrap;
}
.capture-hint {
  position: absolute;
  top: 12px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 4px 10px;
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 6px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.08);
}
.capture-box {
  position: absolute;
  border: 1.5px solid var(--el-color-primary);
  background: rgba(64, 158, 255, 0.12);
  pointer-events: none;
}
.panel-section-title {
  font-size: 12px;
  color: var(--el-text-color-secondary);
  padding: 4px 8px 6px;
}
.recent-item + .panel-section-title {
  margin-top: 8px;
}
.bm-add {
  width: 100%;
  margin-bottom: 8px;
}
.bm-item {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px;
  cursor: pointer;
  border-radius: 4px;
  font-size: 13px;
}
.bm-item:hover {
  background: var(--el-fill-color-light);
}
.bm-label {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bm-del {
  color: var(--el-text-color-secondary);
  flex-shrink: 0;
}
.bm-del:hover {
  color: var(--el-color-danger);
}
.bm-empty {
  color: var(--el-text-color-secondary);
  font-size: 13px;
  padding: 8px;
  text-align: center;
}
.reader-footer {
  position: absolute;
  bottom: 0;
  left: 0;
  right: 0;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  border-top: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  transition: opacity 0.18s ease, visibility 0.18s;
}
.reader-footer.no-anim {
  transition: none;
}
.reader-chrome-hint {
  position: absolute;
  left: 50%;
  bottom: calc(var(--bf-chrome-bottom, 45px) + 14px);
  transform: translateX(-50%);
  z-index: 25;
  max-width: calc(100% - 32px);
  padding: 7px 14px;
  border-radius: 999px;
  background: rgba(17, 24, 39, 0.82);
  color: #fff;
  font-size: 12px;
  line-height: 1.4;
  text-align: center;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  pointer-events: none;
  transition: opacity 0.25s ease, transform 0.25s ease;
}
.reader-hint-enter-from,
.reader-hint-leave-to {
  opacity: 0;
  transform: translate(-50%, 6px);
}
.jump-input {
  width: 90px;
}
.loc-label {
  min-width: 70px;
  text-align: center;
  font-size: 13px;
  color: var(--el-text-color-secondary);
}
.reader-progress {
  flex: 1;
}
</style>

<style>
.reader-settings-popover .el-button + .el-button {
  margin-left: 0;
}
</style>
