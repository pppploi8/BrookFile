<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowLeft, ArrowRight, List, FullScreen, Loading, Setting, CollectionTag, Close, ChatDotRound, Notebook } from '@element-plus/icons-vue'
import { ElMessage } from '@/utils/message'
import { createEngine } from '@/reader/engines'
import { ProgressTracker } from '@/reader/persistence'
import AiAssistantPanel from './AiAssistantPanel.vue'
import ReadingNotesPanel from './ReadingNotesPanel.vue'
import type { BookFormat, PageLayout, PageTurnMode, ReaderBookmark, ReaderEngine, TocItem } from '@/reader/types'
import type { ChapterItem } from '@/api/ebook'
import { useEbookStore } from '@/stores/ebook'

const props = defineProps<{
  bookId: string
  title: string
  format: BookFormat
  getSource: () => Promise<ArrayBuffer>
  chapters?: ChapterItem[]
}>()
const emit = defineEmits<{ (e: 'back'): void }>()
const { t } = useI18n()

const ebookStore = useEbookStore()

const viewport = ref<HTMLElement>()
const engine = shallowRef<ReaderEngine>()

const tocOpen = ref(false)
const bookmarksOpen = ref(false)
const aiOpen = ref(false)
const notesOpen = ref(false)
const settingsOpen = ref(false)
const isMobile = ref(false)
const jumpInput = ref('')
// 点击阅读区空白处隐藏/恢复顶部标题栏与底部进度栏（任何模式下都生效）
const chromeHidden = ref(false)

// 顶部/底部栏是覆盖在阅读区之上的浮层：阅读区（.reader-viewport）恒满屏，
// 缩进的只是正文自身（首尾各留一段与栏等高的空白，随内容一起滚动）。
// 于是切换显隐既不改变渲染区尺寸（不触发重排），隐藏栏后又能看到原本压在栏下的正文。
const toolbarEl = ref<HTMLElement>()
const footerEl = ref<HTMLElement>()
const chromeTop = ref(49)
const chromeBottom = ref(45)
let chromeObserver: ResizeObserver | null = null

// 栏高随移动端换行变化，实时量取后写进 CSS 变量供正文留白与侧边面板使用。
function measureChrome(): void {
  if (toolbarEl.value) chromeTop.value = toolbarEl.value.offsetHeight
  if (footerEl.value) chromeBottom.value = footerEl.value.offsetHeight
}

const state = computed(() => engine.value?.state)
const actions = computed(() => engine.value?.actions ?? [])
const runActions = computed(() => actions.value.filter(a => a.run))
const choiceActions = computed(() => actions.value.filter(a => a.options))
const showToc = computed(() => !!state.value && state.value.toc.length > 0)

const LS_TURN = 'brookfile.reader.turnMode'
const LS_LAYOUT = 'brookfile.reader.layout'

// 3 槽自动进度追踪器（initPersistence 中创建）。
let tracker: ProgressTracker | null = null

// 「最近位置」列表：进度槽按最近写入排序，点击可跳回。
const recentSlots = ref<{ slot: number; coord: string; label: string }[]>([])

onMounted(async () => {
  const eng = createEngine(props.format, {
    getSource: props.getSource,
    chapters: props.chapters,
    onPositionChange: (jump) => tracker?.onPositionChange(jump),
    addBookmark: async (contentCoord, label) => {
      const resp = await ebookStore.addBookmark(props.bookId, contentCoord, label)
      return resp.id
    },
    removeBookmark: (id) => ebookStore.removeBookmark(id),
  })
  engine.value = eng
  if (viewport.value) await eng.mount(viewport.value)
  applySavedPrefs()
  void initPersistence(eng)
  onResize()
  measureChrome()
  if (typeof ResizeObserver !== 'undefined') {
    chromeObserver = new ResizeObserver(measureChrome)
    if (toolbarEl.value) chromeObserver.observe(toolbarEl.value)
    if (footerEl.value) chromeObserver.observe(footerEl.value)
  }
  window.addEventListener('resize', onResize)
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
  tracker = new ProgressTracker(
    () => eng.getContentCoord(),
    (slot, coord) => {
      recentSlots.value = [
        { slot, coord, label: eng.state.locationLabel || coord },
        ...recentSlots.value.filter((s) => s.slot !== slot),
      ]
      return ebookStore.saveProgress(props.bookId, slot, coord, eng.state.locationLabel || null)
    },
  )
  try {
    const [prog, bms] = await Promise.all([
      ebookStore.getProgress(props.bookId),
      ebookStore.listBookmarks(props.bookId),
    ])
    if (!eng.state.ready) return
    if (bms.success) {
      eng.state.bookmarks = bms.bookmarks.map((b) => ({
        id: b.id,
        label: b.summary ?? b.content_coord,
        location: b.content_coord,
      }))
    }
    if (prog.success) {
      recentSlots.value = [...prog.slots]
        .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
        .map((s) => ({ slot: s.slot, coord: s.content_coord, label: s.summary ?? s.content_coord }))
      const coord = tracker.applyLoadedSlots(prog.slots)
      if (coord) eng.goToContentCoord(coord)
    }
  } catch {
    // 加载/恢复失败不阻塞阅读，后续位置变化仍会正常保存
  }
}

function applySavedPrefs(): void {
  const eng = engine.value
  if (!eng) return
  const turn = localStorage.getItem(LS_TURN)
  const layout = localStorage.getItem(LS_LAYOUT)
  if (turn === 'scroll' || turn === 'paginated') eng.setPageTurnMode(turn)
  if (layout === 'single' || layout === 'double') eng.setPageLayout(layout)
}

function onTurn(mode: PageTurnMode): void {
  engine.value?.setPageTurnMode(mode)
  localStorage.setItem(LS_TURN, mode)
}

function onLayout(layout: PageLayout): void {
  engine.value?.setPageLayout(layout)
  localStorage.setItem(LS_LAYOUT, layout)
}

onUnmounted(() => {
  tracker?.dispose()
  tracker = null
  engine.value?.destroy()
  chromeObserver?.disconnect()
  chromeObserver = null
  window.removeEventListener('resize', onResize)
  document.removeEventListener('keydown', onKeydown)
  document.removeEventListener('selectionchange', onSelChange)
})

// 点击阅读区空白处切换工具栏显隐（任意模式，含非全屏）。
// 正在框选截图/选择引用文本、点到侧边面板或引用提示条、以及存在文本选中时不触发。
// 侧边面板与顶底栏同收同放：面板自身也吃 chrome-hidden，状态不动（组件保持挂载），
// 栏恢复时面板自动回来。窄屏下面板铺满整屏、阅读区不可达，所以这段只会在「没开面板」时被点到。
//
// 判定用 composedPath 而不是 e.target.closest()：点击面板里的条目会立刻改状态（打开笔记切编辑态、
// 点目录项收起目录），Vue 在「监听器执行完的微任务检查点」就把被点元素所在的子树 patch 掉了，
// 事件冒泡到这里时 target 已脱离文档树——closest 上溯不到面板，会被误判成「点了空白」。
// composedPath 在派发时就已固定，不受之后 DOM 变更影响。
const PANEL_SELECTOR = '.reader-toc, .reader-bookmarks, .reader-ai, .reader-notes, .reference-bar'
function hitPanel(e: MouseEvent): boolean {
  return e.composedPath().some((node) => node instanceof Element && node.matches(PANEL_SELECTOR))
}
function onBodyTap(e: MouseEvent): void {
  if (captureActive.value || referencing.value) return
  if (hitPanel(e)) return
  if (selectionText()) return
  chromeHidden.value = !chromeHidden.value
}
// 对整个文档全屏：全屏根为 <html>，Element Plus 挂载到 body 的浮层（下拉、气泡、消息）
// 才能落在全屏子树内；若只对 .reader-shell 全屏，这些浮层会被浏览器裁掉。
function toggleFullscreen(): void {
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
  aiOpen.value = false
  notesOpen.value = false
}
function toggleAi(): void {
  aiOpen.value = !aiOpen.value
  bookmarksOpen.value = false
  notesOpen.value = false
}
function toggleNotes(): void {
  notesOpen.value = !notesOpen.value
  bookmarksOpen.value = false
  aiOpen.value = false
}

// —— 截图/AI 引用 —— 由 AI 侧边栏触发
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
    if (props.format === 'pdf') {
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
  // 窄屏面板铺满整屏，跳了也看不见，成功就顺手放下（桌面端是侧栏，留着继续写）
  if (ok && isMobile.value) notesOpen.value = false
  return ok
}

// AI 页面查询：按 kind 分发（不做用户交互，全部离屏处理）。
// reading_position：回传界面底部显示的同一句位置标签 + 0–1 阅读比例，返回 JSON {label, progress}
// pdf_page：渲染 PDF 页为截图，page 缺省时取当前阅读页，返回 JSON {page, total, image}
async function providePageQuery(kind: string, params: Record<string, unknown>): Promise<string | null> {
  const bizId = typeof params.biz_id === 'string' ? params.biz_id : null
  if (bizId && bizId !== props.bookId) return null

  if (kind === 'reading_position') {
    const label = state.value?.locationLabel ?? ''
    if (!label) return null
    return JSON.stringify({ label, progress: state.value?.progress ?? 0 })
  }

  if (kind === 'pdf_page') {
    if (props.format !== 'pdf') return null
    let page = typeof params.page === 'number' ? Math.floor(params.page) : 0
    if (page < 1) {
      const coord = engine.value?.getContentCoord()
      page = coord ? parseInt(coord.split(':')[0] ?? '', 10) : 0
    }
    if (page < 1) return null
    const image = await engine.value?.renderPageImage?.(page)
    if (!image) return null
    return JSON.stringify({ page, total: state.value?.total ?? 0, image })
  }
  return null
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

function onKeydown(e: KeyboardEvent): void {
  if (e.key === 'Escape') {
    if (captureActive.value) cancelCapture()
    else if (referencing.value) cancelReference()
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
      '--bf-chrome-top': chromeTop + 'px',
      '--bf-chrome-bottom': chromeBottom + 'px',
    }"
  >
    <div ref="toolbarEl" class="reader-toolbar" :class="{ 'chrome-hidden': chromeHidden }">
      <el-button text :icon="ArrowLeft" @click="emit('back')" />
      <span class="reader-title" :title="title">{{ title }}</span>
      <el-tag size="small" effect="plain" class="format-tag">{{ format.toUpperCase() }}</el-tag>
      <div class="spacer" />
      <el-button v-if="state" text :title="t('reader.bookmarks')" @click="toggleBookmarks">
        <el-icon><CollectionTag /></el-icon>
      </el-button>
      <el-button v-if="showToc" text :title="t('reader.toc')" @click="tocOpen = !tocOpen">
        <el-icon><List /></el-icon>
      </el-button>
      <el-button text :title="t('reader.fullscreen')" @click="toggleFullscreen">
        <el-icon><FullScreen /></el-icon>
      </el-button>
      <el-button text :title="t('reader.notes')" @click="toggleNotes">
        <el-icon><Notebook /></el-icon>
      </el-button>
      <el-button text :title="t('reader.aiAssistant')" @click="toggleAi">
        <el-icon><ChatDotRound /></el-icon>
      </el-button>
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
          <el-button text :title="t('reader.settings')">
            <el-icon><Setting /></el-icon>
          </el-button>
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
    </div>

    <div class="reader-body" @click="onBodyTap">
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
        v-if="aiOpen"
        class="reader-ai"
        :class="{ 'reader-ai-hidden': referencing || captureActive, 'chrome-hidden': chromeHidden }"
      >
        <AiAssistantPanel
          :format="format"
          :book-id="bookId"
          :capture="requestCapture"
          :page-query="providePageQuery"
          :closable="isMobile"
          @close="aiOpen = false"
        />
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

    <div ref="footerEl" class="reader-footer" :class="{ 'chrome-hidden': chromeHidden }">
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
.reader-ai,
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
.reader-ai {
  position: absolute;
  top: var(--bf-chrome-top, 49px);
  bottom: var(--bf-chrome-bottom, 45px);
  right: 0;
  z-index: 5;
  width: 320px;
  border-left: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  overflow: auto;
  box-shadow: -2px 0 8px rgba(0, 0, 0, 0.06);
}
.reader-ai-hidden {
  display: none;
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
.reader-shell.is-mobile .reader-ai,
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
