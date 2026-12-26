import ePub, { type Book, type Location, type NavItem, type Rendition } from 'epubjs'
import { reactive, ref } from 'vue'
import { RangeReader } from '../rangeReader'
import { LazyZip } from '../lazyZip'
import { removeBookmarkSynced, toggleBookmarkSynced } from '../persistence'
import type {
  EngineOptions,
  PageLayout,
  PageTurnMode,
  ReaderAction,
  ReaderBookmark,
  ReaderEngine,
  ReaderState,
  TocItem,
} from '../types'

// EPUB 阅读器设置均以该前缀存入 localStorage。
const LS_PREFIX = 'brookfile.reader.epub.'
const LS_FONT_FAMILY = LS_PREFIX + 'fontFamily'
const LS_FONT_SIZE = LS_PREFIX + 'fontSize'
const LS_THEME = LS_PREFIX + 'theme'
const LS_LINE_SPACING = LS_PREFIX + 'lineSpacing'
const LS_READING_WIDTH = LS_PREFIX + 'readingWidth'

// 可选字体族（第一个为默认）。
const FONT_FAMILIES = [
  'system-ui, sans-serif',
  'Georgia, "Times New Roman", serif',
  '"Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC", sans-serif',
  'monospace',
]

// 预设主题（文字色 + 背景色），工具栏「阅读主题」下拉选择。
const THEMES = [
  { text: '#1f1f1f', bg: '#f7f7f4', label: 'reader.themeLight' },
  { text: '#5b4636', bg: '#f4ecd8', label: 'reader.themeSepia' },
  { text: '#c8c8c8', bg: '#1c1c1c', label: 'reader.themeDark' },
  { text: '#000000', bg: '#ffffff', label: 'reader.themeInk' },
]

// 字体设置下拉的可选字号（px）。
const FONT_SIZES = [14, 16, 18, 20, 22, 24, 28, 32]

const THEME_NAME = 'brookfile'

// 阅读区双指轻点：两指同时落下、位移与缩放不超阈值且快速抬起才判定为显隐工具栏。
const TWO_FINGER_TAP_MS = 400
const TWO_FINGER_LIFT_SETTLE_MS = 90
const TWO_FINGER_MOVE_TOLERANCE = 12
const TOUCH_TAP_GUARD_MS = 700

// EPUB 渲染引擎：基于 epubjs。
// 支持三种可用模式：single+scroll、single+paginated、double+paginated；
// double+scroll 不被 epubjs 支持，切到滚动时自动降级为单页。
// 进度以 CFI（Canonical Fragment Identifier）为内容坐标，位置标签显示「章节 X / 总数」或百分比。
export class EpubEngine implements ReaderEngine {
  readonly format = 'epub' as const
  readonly state: ReaderState = reactive({
    loading: true,
    ready: false,
    error: null,
    progress: 0,
    locationLabel: '',
    canPrev: false,
    canNext: false,
    toc: [],
    bookmarks: [],
    bookmarked: false,
    total: 0,
    turnMode: 'scroll',
    layout: 'single',
  })
  readonly actions: ReaderAction[]

  private opts: EngineOptions
  private book: Book | null = null
  private zip: LazyZip | null = null
  private rendition: Rendition | null = null
  private container: HTMLElement | null = null
  private stageEl: HTMLElement | null = null
  private blobUrls = new Map<string, string>()
  private pendingBlobs = new Map<string, Promise<string>>()

  private turnMode: PageTurnMode = 'scroll'
  private layout: PageLayout = 'single'

  // 当前阅读位置的 CFI，作为进度与内容坐标。
  private currentCfi: string | null = null
  private spineLength = 0

  // 模式切换需销毁并重建 rendition，用链式串行化避免并发重建。
  private recreateChain: Promise<void> = Promise.resolve()
  // 翻页串行化：跨章节换页时旧 iframe 会被销毁，避免连点造成多次重建。
  private turnChain: Promise<void> = Promise.resolve()

  private destroyed = false
  // 尺寸变化恢复位置时给锚点块加的临时分栏断点，避免重排后落到上一页
  private anchorBreakEls: HTMLElement[] = []

  // EPUB 内容渲染在 iframe 内，事件不会冒泡到外壳，在这里识别双指轻点后回调。
  private lastTouchAt = 0
  private twoFingerTap: {
    startedAt: number
    points: Map<number, { x: number; y: number }>
    distance: number
    valid: boolean
  } | null = null
  private twoFingerFinishTimer: number | null = null
  private suppressNextTap = false
  private suppressTapResetTimer: number | null = null

  // 阅读设置（构造时从 localStorage 载入）。
  private fontFamily = FONT_FAMILIES[0]!
  private fontSize = 18
  private themeIdx = 0
  // 主题序号本身不参与模板依赖，用它触发设置面板重算选中态。
  private themeVersion = ref(0)
  private lineSpacing = 1.8
  private readingWidth = 820

  constructor(opts: EngineOptions) {
    this.opts = opts
    this.loadSettings()
    this.actions = [
      { key: 'epub-font', icon: 'Operation', title: 'reader.fontSettings', options: () => FONT_SIZES.map((s) => ({ key: String(s), text: `${s} px`, active: s === this.fontSize })), select: (key) => this.setFontSize(Number(key)) },
      {
        key: 'epub-theme',
        icon: 'MagicStick',
        title: 'reader.themeToggle',
        options: () => {
          void this.themeVersion.value
          return THEMES.map((t, i) => ({
            key: String(i),
            label: t.label,
            color: t.bg,
            active: i === this.themeIdx,
          }))
        },
        select: (key) => this.setTheme(Number(key)),
      },
    ]
  }

  async mount(container: HTMLElement): Promise<void> {
    this.container = container
    this.container.style.padding = '0'
    try {
      this.zip = new LazyZip(new RangeReader(this.opts.source, 32))
      await this.zip.init()
      if (this.destroyed || !this.zip) return
      this.book = ePub('/__bf_virtual__', {
        replacements: 'none',
        requestMethod: (url: string, type?: string) => this.requestFromZip(url, type),
      } as any)
      await this.book.opened
      await this.book.ready
      if (this.destroyed || !this.book) return
      this.spineLength = this.book.packaging.spine.length
      this.state.total = this.spineLength
      this.buildToc()
      this.book.spine.hooks.content.register((doc: Document, section: { url: string }) => this.rewriteChapterResources(doc, section))
      this.createStage(container)
      const rendition = this.createRendition()
      if (!rendition) return
      await rendition.display()
      if (this.destroyed) return
      this.state.loading = false
      this.state.ready = true
    } catch (e: unknown) {
      this.state.loading = false
      this.state.error = e instanceof Error ? e.message : 'EPUB_LOAD_FAILED'
    }
  }

  // ---- 按需 ZIP / 资源读取 ----

  private static extOf(path: string): string {
    const m = /\.([a-zA-Z0-9]+)$/.exec(path.split('?')[0]!.split('#')[0]!)
    return m ? m[1]!.toLowerCase() : ''
  }

  private static mimeOf(ext: string): string {
    const mime: Record<string, string> = {
      png: 'image/png',
      jpg: 'image/jpeg',
      jpeg: 'image/jpeg',
      gif: 'image/gif',
      webp: 'image/webp',
      svg: 'image/svg+xml',
      css: 'text/css',
      xhtml: 'application/xhtml+xml',
      html: 'text/html',
      woff: 'font/woff',
      woff2: 'font/woff2',
      ttf: 'font/ttf',
      otf: 'font/otf',
    }
    return mime[ext] || 'application/octet-stream'
  }

  private normalizeZipPath(url: string): string {
    let s = String(url || '').split('#')[0]!.split('?')[0]!
    try {
      const u = new URL(s, window.location.href)
      s = u.pathname
    } catch {
      // 保留原始路径
    }
    try { s = decodeURIComponent(s) } catch { /* keep */ }
    s = s.replace(/^\/+/, '')
    const prefix = '__bf_virtual__/'
    if (s.startsWith(prefix)) s = s.slice(prefix.length)
    else if (s === '__bf_virtual__') s = ''
    return s
  }

  private zipEntryPath(url: string): string {
    const direct = this.normalizeZipPath(url)
    if (this.zip?.has(direct)) return direct
    const parts = direct.split('/')
    while (parts.length > 1) {
      parts.shift()
      const candidate = parts.join('/')
      if (this.zip?.has(candidate)) return candidate
    }
    return direct
  }

  private async requestFromZip(url: string, type?: string): Promise<any> {
    if (!this.zip) throw new Error('EPUB_NOT_READY')
    const path = this.zipEntryPath(url)
    const ext = EpubEngine.extOf(path)
    const t = type || ext
    const bytes = await this.zip.readEntry(path)
    if (t === 'blob') {
      const copy = new Uint8Array(bytes.byteLength)
      copy.set(bytes)
      return new Blob([copy.buffer as ArrayBuffer], { type: EpubEngine.mimeOf(ext) })
    }
    const text = new TextDecoder('utf-8').decode(bytes)
    if (t === 'json') return JSON.parse(text)
    if (t === 'xhtml') return new DOMParser().parseFromString(text, 'application/xhtml+xml')
    if (t === 'html' || t === 'htm') return new DOMParser().parseFromString(text, 'text/html')
    if (t === 'xml' || t === 'opf' || t === 'ncx') return new DOMParser().parseFromString(text, 'text/xml')
    return text
  }

  private resolveAsset(basePath: string, rel: string): string | null {
    const raw = String(rel || '').trim()
    if (!raw || /^(data:|https?:|blob:|mailto:|tel:|javascript:|#)/i.test(raw)) return null
    const clean = raw.split('#')[0]!.split('?')[0]!
    let parts: string[]
    if (clean.startsWith('/')) {
      parts = []
    } else {
      parts = basePath.split('/')
      parts.pop()
    }
    try {
      const decoded = decodeURIComponent(clean)
      for (const seg of decoded.split('/')) {
        if (!seg || seg === '.') continue
        if (seg === '..') parts.pop()
        else parts.push(seg)
      }
    } catch {
      return null
    }
    const result = parts.join('/')
    return result || null
  }

  private async rewriteCssText(cssPath: string, css: string): Promise<string> {
    const re = /\burl\(\s*(['"]?)([^'")]+)\1\s*\)/gi
    const matches = [...css.matchAll(re)]
    let out = css
    for (const m of matches) {
      const rel = m[2]!
      const assetPath = this.resolveAsset(cssPath, rel)
      if (!assetPath) continue
      try {
        const blobUrl = await this.assetBlobUrl(assetPath)
        out = out.split(m[0]!).join(`url("${blobUrl}")`)
      } catch {
        // 缺失资源保留原始引用
      }
    }
    return out
  }

  private assetBlobUrl(path: string): Promise<string> {
    const existing = this.blobUrls.get(path)
    if (existing) return Promise.resolve(existing)
    const pending = this.pendingBlobs.get(path)
    if (pending) return pending
    const task = (async () => {
      if (!this.zip) throw new Error('EPUB_NOT_READY')
      const bytes = await this.zip.readEntry(path)
      const ext = EpubEngine.extOf(path)
      let content: Uint8Array | string = bytes
      if (ext === 'css') {
        content = new TextEncoder().encode(await this.rewriteCssText(path, new TextDecoder('utf-8').decode(bytes)))
      }
      const url = URL.createObjectURL(new Blob([content as BlobPart], { type: EpubEngine.mimeOf(ext) }))
      this.blobUrls.set(path, url)
      return url
    })().finally(() => {
      this.pendingBlobs.delete(path)
    })
    this.pendingBlobs.set(path, task)
    return task
  }

  private async rewriteChapterResources(doc: Document, section: { url: string }): Promise<void> {
    const secPath = this.zipEntryPath(section.url)
    for (const link of [...doc.querySelectorAll('link[rel~="stylesheet"][href]')]) {
      const assetPath = this.resolveAsset(secPath, link.getAttribute('href') || '')
      if (!assetPath) continue
      try { link.setAttribute('href', await this.assetBlobUrl(assetPath)) } catch { /* ignore */ }
    }
    for (const img of [...doc.querySelectorAll('img[src]')]) {
      const assetPath = this.resolveAsset(secPath, img.getAttribute('src') || '')
      if (!assetPath) continue
      try { img.setAttribute('src', await this.assetBlobUrl(assetPath)) } catch { /* ignore */ }
    }
    for (const image of [...doc.querySelectorAll('image')]) {
      const href = image.getAttribute('href') || image.getAttributeNS('http://www.w3.org/1999/xlink', 'href') || ''
      const assetPath = this.resolveAsset(secPath, href)
      if (!assetPath) continue
      try {
        const blobUrl = await this.assetBlobUrl(assetPath)
        image.setAttributeNS('http://www.w3.org/1999/xlink', 'xlink:href', blobUrl)
        image.setAttribute('href', blobUrl)
      } catch { /* ignore */ }
    }
    for (const style of [...doc.querySelectorAll('style')]) {
      const text = style.textContent || ''
      if (!text.includes('url(')) continue
      try {
        const rewritten = await this.rewriteCssText(secPath, text)
        style.textContent = rewritten
      } catch { /* ignore */ }
    }
    if (!doc.querySelector('style[data-bf-image-zoom]')) {
      const cursorStyle = doc.createElement('style')
      cursorStyle.setAttribute('data-bf-image-zoom', '')
      cursorStyle.textContent = 'img, image { cursor: zoom-in; }'
      ;(doc.head || doc.documentElement)?.appendChild(cursorStyle)
    }
  }

  // ---- 渲染 ----

  private createStage(container: HTMLElement): void {
    this.stageEl = document.createElement('div')
    this.stageEl.className = 'epub-stage'
    // 尺寸与内缩全部由外壳样式（.reader-viewport > .epub-stage）决定
    container.appendChild(this.stageEl)
  }

  private renditionOptions(): { width: string; height: string; flow: string; spread: string } {
    const paginated = this.turnMode === 'paginated'
    return {
      width: '100%',
      height: '100%',
      flow: paginated ? 'paginated' : 'scrolled-doc',
      spread: paginated && this.layout === 'double' ? 'auto' : 'none',
    }
  }

  private createRendition(): Rendition | null {
    if (!this.book || !this.stageEl) return null
    const rendition = this.book.renderTo(this.stageEl, this.renditionOptions())
    rendition.hooks.content.register((contents: { document: Document }) => {
      const doc = contents.document
      if (doc.documentElement.hasAttribute('data-bf-arrow-keys')) return
      doc.documentElement.setAttribute('data-bf-arrow-keys', '')
      doc.addEventListener('keydown', this.onRenditionKeydown)
    })
    this.rendition = rendition
    this.applyThemes()
    this.bindRenditionEvents(rendition)
    return rendition
  }

  private bindRenditionEvents(rendition: Rendition): void {
    rendition.on('relocated', this.onRelocated)
    rendition.on('click', this.onRenditionTap)
    rendition.on('touchstart', this.onRenditionTouchStart)
    rendition.on('touchmove', this.onRenditionTouchMove)
    rendition.on('touchend', this.onRenditionTouchEnd)
    rendition.on('touchcancel', this.onRenditionTouchCancel)
  }

  private unbindRenditionEvents(rendition: Rendition): void {
    rendition.off('relocated', this.onRelocated)
    rendition.off('click', this.onRenditionTap)
    rendition.off('touchstart', this.onRenditionTouchStart)
    rendition.off('touchmove', this.onRenditionTouchMove)
    rendition.off('touchend', this.onRenditionTouchEnd)
    rendition.off('touchcancel', this.onRenditionTouchCancel)
    this.cancelRenditionTouch()
    if (this.suppressTapResetTimer !== null) {
      window.clearTimeout(this.suppressTapResetTimer)
      this.suppressTapResetTimer = null
    }
    this.suppressNextTap = false
  }

  private scheduleRecreate(): void {
    this.recreateChain = this.recreateChain.then(() => this.recreateRendition())
  }

  private async recreateRendition(): Promise<void> {
    if (!this.book || !this.stageEl) return
    const cfi = this.currentCfi
    this.clearLayoutAnchor()
    try {
      if (this.rendition) {
        this.unbindRenditionEvents(this.rendition)
        this.rendition.destroy()
        this.rendition = null
      }
      this.stageEl.innerHTML = ''
      const rendition = this.createRendition()
      if (!rendition) return
      await rendition.display(cfi ?? undefined)
      if (this.destroyed) return
    } catch (e: unknown) {
      this.state.error = e instanceof Error ? e.message : 'EPUB_RENDER_FAILED'
    }
  }

  setPageTurnMode(mode: PageTurnMode): void {
    if (mode === this.turnMode) return
    this.turnMode = mode
    this.state.turnMode = mode
    // double+scroll 不被 epubjs 支持：切到滚动时自动降级为单页
    if (mode === 'scroll' && this.layout === 'double') {
      this.layout = 'single'
      this.state.layout = 'single'
    }
    this.scheduleRecreate()
  }

  setPageLayout(layout: PageLayout): void {
    // double+scroll 不被 epubjs 支持：滚动模式下选双页时自动切到翻页模式
    const switchToPaginated = layout === 'double' && this.turnMode === 'scroll'
    if (layout === this.layout && !switchToPaginated) return
    if (switchToPaginated) {
      this.turnMode = 'paginated'
      this.state.turnMode = 'paginated'
    }
    this.layout = layout
    this.state.layout = layout
    this.scheduleRecreate()
  }

  clearLayoutAnchor(): void {
    const els = this.anchorBreakEls
    this.anchorBreakEls = []
    for (const el of els) {
      if (el.isConnected) el.style.removeProperty('break-before')
    }
  }

  private nodeCfi(rendition: Rendition, doc: Document, node: Node): string | null {
    const contentsList = rendition.getContents() as unknown as {
      document?: Document
      cfiFromNode?: (node: Node) => string
    }[]
    const match = contentsList.find((c) => c.document === doc)
    return match?.cfiFromNode?.(node) ?? null
  }

  private inRightColumn(el: HTMLElement, doc: Document): boolean {
    if (this.layout !== 'double' || !this.stageEl) return false
    const frame = doc.defaultView?.frameElement as HTMLElement | null
    if (!frame) return false
    const fr = frame.getBoundingClientRect()
    const sr = this.stageEl.getBoundingClientRect()
    const er = el.getBoundingClientRect()
    return fr.left + er.left - sr.left > this.stageEl.clientWidth / 2 - 4
  }

  private async displayAnchorBlock(
    rendition: Rendition,
    doc: Document,
    el: HTMLElement,
    initialCoord: string,
  ): Promise<void> {
    await rendition.display(initialCoord)
    if (this.destroyed || this.rendition !== rendition) return
    if (!this.inRightColumn(el, doc)) return
    const spacer = doc.createElement('div')
    spacer.style.cssText = 'break-before:column;height:1px;margin:0;padding:0;overflow:hidden'
    el.parentNode?.insertBefore(spacer, el)
    this.anchorBreakEls.push(spacer)
    const next = this.nodeCfi(rendition, doc, el)
    if (next) await rendition.display(next)
  }

  preparePaginatedLayout(): unknown {
    if (this.destroyed || this.turnMode !== 'paginated') return null
    const anchor = this.captureVisibleAnchor()
    if (anchor) return anchor
    const loc = this.rendition?.currentLocation() as unknown as { start?: { index?: number, cfi?: string } } | undefined
    return {
      sectionIndex: loc?.start?.index ?? 0,
      textIndex: -1,
      snippet: '',
      cfi: this.currentCfi || loc?.start?.cfi || null,
    }
  }

  async refreshPaginatedLayout(anchor?: unknown): Promise<void> {
    if (this.destroyed || this.turnMode !== 'paginated') return
    const rendition = this.rendition
    if (!rendition) return
    this.clearLayoutAnchor()
    const origDisplay = rendition.display
    let suppress = true
    const wrapped = function (this: Rendition, ...args: Parameters<Rendition['display']>) {
      if (suppress) return Promise.resolve()
      return origDisplay.apply(this, args)
    }
    rendition.display = wrapped as Rendition['display']
    try {
      ;(rendition as unknown as { resize: () => void }).resize()
    } finally {
      suppress = false
      rendition.display = origDisplay
    }
    if (!(rendition.getContents() as unknown as unknown[]).length) {
      const a = anchor && typeof anchor === 'object'
        ? anchor as { sectionIndex?: number, href?: string }
        : null
      const index = typeof a?.sectionIndex === 'number' ? a.sectionIndex : 0
      const section = this.book?.spine?.get(index) as unknown as { href?: string } | null
      const href = a?.href || section?.href
      if (href) await rendition.display(href)
    }
    let coord = this.resolveAnchor(anchor)
    if (!coord) coord = this.resolveAnchor({ cfi: this.currentCfi })
    if (!coord) {
      const loc = rendition.currentLocation() as unknown as { start?: { cfi?: string } } | undefined
      coord = loc?.start?.cfi ?? null
    }
    if (!coord) return
    await this.restorePaginatedCoord(coord)
  }

  private resolveAnchor(anchor: unknown): string | null {
    const rendition = this.rendition
    if (!rendition || !anchor || typeof anchor !== 'object') return null
    const a = anchor as { sectionIndex?: number, textIndex?: number, snippet?: string, cfi?: string | null }
    const contentsList = rendition.getContents() as unknown as {
      document?: Document
      sectionIndex?: number
      cfiFromRange?: (range: Range) => string
    }[]
    if (!contentsList.length) return a.cfi ?? null
    const pick = (list: typeof contentsList) => {
      if (typeof a.sectionIndex === 'number') {
        const same = list.find((c) => c.sectionIndex === a.sectionIndex)
        if (same) return same
      }
      return list[0]
    }
    const contents = pick(contentsList)
    const doc = contents?.document
    if (!doc || !doc.body || typeof contents.cfiFromRange !== 'function') return a.cfi ?? null
    const textIndex = typeof a.textIndex === 'number' ? a.textIndex : -1
    const snippet = a.snippet || ''
    let node: Text | null = null
    let offset = 0
    if (textIndex >= 0) {
      const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT)
      let pos = 0
      let n: Node | null
      while ((n = walker.nextNode())) {
        const t = n as Text
        const len = t.data.length
        if (textIndex < pos + len) {
          node = t
          offset = textIndex - pos
          break
        }
        pos += len
      }
    }
    if ((!node || (snippet && node.data.slice(offset, offset + snippet.length) !== snippet)) && snippet) {
      const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT)
      let n: Node | null
      while ((n = walker.nextNode())) {
        const t = n as Text
        const idx = t.data.indexOf(snippet)
        if (idx >= 0) {
          node = t
          offset = idx
          break
        }
      }
    }
    if (!node) return a.cfi ?? null
    const range = doc.createRange()
    range.setStart(node, offset)
    range.setEnd(node, offset)
    const cfi = contents.cfiFromRange(range)
    return cfi
  }

  // 当前可见页首在章节正文中的字符位置与片段，用于重排后重新定位。
  private captureVisibleAnchor(): { sectionIndex: number, textIndex: number, snippet: string } | null {
    const rendition = this.rendition
    if (!rendition || !this.stageEl) return null
    const contentsList = rendition.getContents() as unknown as {
      document?: Document
      sectionIndex?: number
    }[]
    const stageW = this.stageEl.clientWidth || window.innerWidth
    const colW = stageW / (this.layout === 'double' ? 2 : 1)
    for (const contents of contentsList) {
      const doc = contents.document
      const frame = doc?.defaultView?.frameElement as HTMLElement | null
      if (!doc || !doc.body || !frame) continue
      const fr = frame.getBoundingClientRect()
      const visLeft = Math.max(0, -fr.left)
      const visTop = Math.max(0, -fr.top)
      const visRight = visLeft + stageW
      const visBottom = visTop + fr.height
      const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT)
      const range = doc.createRange()
      let best: { node: Text, offset: number, top: number, left: number, textIndex: number } | null = null
      let textPos = 0
      let node: Node | null
      while ((node = walker.nextNode())) {
        const text = node as Text
        const data = text.data
        const startPos = textPos
        textPos += data.length
        if (!data.trim()) continue
        const last = data.length - 1
        range.setStart(text, last)
        range.setEnd(text, last + 1)
        const lastRect = range.getBoundingClientRect()
        if (lastRect.right <= visLeft) continue
        let lo = 0
        let hi = last
        let found = -1
        while (lo <= hi) {
          const mid = (lo + hi) >> 1
          range.setStart(text, mid)
          range.setEnd(text, mid + 1)
          const r = range.getBoundingClientRect()
          if (r.width === 0 && r.height === 0) { lo = mid + 1; continue }
          if (r.right > visLeft) { found = mid; hi = mid - 1 } else { lo = mid + 1 }
        }
        if (found < 0) continue
        range.setStart(text, found)
        range.setEnd(text, found + 1)
        const r = range.getBoundingClientRect()
        if (r.width === 0 || r.height === 0) continue
        if (r.right <= visLeft || r.left >= visRight || r.bottom <= visTop || r.top >= visBottom) continue
        const offX = r.left - visLeft
        if (offX < 0 || offX >= colW) continue
        if (!best || r.top < best.top - 2 || (Math.abs(r.top - best.top) <= 2 && r.left < best.left)) {
          best = { node: text, offset: found, top: r.top, left: r.left, textIndex: startPos + found }
        }
      }
      if (!best) continue
      return {
        sectionIndex: typeof contents.sectionIndex === 'number' ? contents.sectionIndex : 0,
        textIndex: best.textIndex,
        snippet: best.node.data.slice(best.offset, best.offset + 32),
      }
    }
    return null
  }

  private async restorePaginatedCoord(coord: string): Promise<void> {
    const rendition = this.rendition
    if (!rendition) return
    try {
      await rendition.display(coord)
      if (this.destroyed || this.rendition !== rendition || this.turnMode !== 'paginated') return
      const range = rendition.getRange(coord)
      const start = range?.startContainer
      const doc = start?.ownerDocument
      if (!start || !doc) return
      let el: HTMLElement | null = start.nodeType === Node.ELEMENT_NODE ? (start as HTMLElement) : start.parentElement
      while (el && el !== doc.body && el !== doc.documentElement) {
        const disp = doc.defaultView?.getComputedStyle(el).display ?? ''
        if (disp && !disp.startsWith('inline') && disp !== 'contents') break
        el = el.parentElement
      }
      if (!el || el === doc.body || el === doc.documentElement) return
      const figure = el.closest('figure')
      if (figure) {
        const fig = figure as HTMLElement
        this.anchorBreakEls.push(fig)
        fig.style.setProperty('break-before', 'column', 'important')
        await this.displayAnchorBlock(rendition, doc, fig, coord)
        return
      }
      let target = coord
      if (start.nodeType === Node.TEXT_NODE) {
        const text = start as Text
        const offset = range.startOffset
        if (offset > 0 && offset < text.data.length) {
          const suffix = doc.createRange()
          suffix.setStart(text, offset)
          suffix.setEnd(el, el.childNodes.length)
          const frag = suffix.extractContents()
          if (frag.textContent?.trim() || frag.querySelector('img,svg,canvas,video')) {
            const newBlock = el.cloneNode(false) as HTMLElement
            newBlock.removeAttribute('id')
            newBlock.style.removeProperty('break-before')
            newBlock.style.setProperty('break-before', 'column', 'important')
            const mt = parseFloat(doc.defaultView?.getComputedStyle(el).marginTop ?? '0') || 0
            if (mt > 0) newBlock.style.marginTop = '0'
            newBlock.style.textIndent = '0'
            newBlock.appendChild(frag)
            el.parentNode?.insertBefore(newBlock, el.nextSibling)
            if (!el.textContent?.trim() && !el.querySelector('img,svg,canvas,video')) el.remove()
            this.anchorBreakEls.push(newBlock)
            const target = this.nodeCfi(rendition, doc, newBlock) ?? coord
            await this.displayAnchorBlock(rendition, doc, newBlock, target)
            return
          }
        }
      }
      this.anchorBreakEls.push(el)
      el.style.setProperty('break-before', 'column', 'important')
      await this.displayAnchorBlock(rendition, doc, el, target)
    } catch {
      // 恢复失败时保留 epubjs 自身的重排定位
    }
  }

  // ---- 导航 ----

  private notifyPosition(jump: boolean): void {
    this.opts.onPositionChange?.(jump)
  }

  goPrev(): void {
    this.enqueueTurn('prev')
    this.notifyPosition(false)
  }

  goNext(): void {
    this.enqueueTurn('next')
    this.notifyPosition(false)
  }

  private enqueueTurn(direction: 'next' | 'prev'): void {
    this.turnChain = this.turnChain
      .then(() => this.turnPage(direction))
      .catch(() => {})
  }

  private async turnPage(direction: 'next' | 'prev'): Promise<void> {
    const rendition = this.rendition
    if (!rendition) return
    const loc = rendition.location
    // epubjs 在同章内翻页只是滚动分栏；跨 spine item 时会先 clear 旧 view，
    // 再创建新 iframe，加载期间整页会短暂空白。测试书每章一页，因此每次
    // 翻页都会跨章。用 View Transition 把旧页快照保留到新章节渲染完成。
    // 注意 loc.atEnd 只表示全书末尾，判断章节末尾要看当前节的分页信息。
    const crossingSection =
      this.turnMode === 'paginated' &&
      !!loc &&
      (direction === 'next'
        ? !!loc.end?.displayed &&
          loc.end.displayed.page >= loc.end.displayed.total
        : !!loc.start?.displayed && loc.start.displayed.page <= 1)
    const action = (): Promise<unknown> =>
      direction === 'next' ? rendition.next() : rendition.prev()
    if (!crossingSection) {
      await action()
      return
    }
    await this.runWithViewTransition(action)
  }

  private async runWithViewTransition(action: () => Promise<unknown>): Promise<void> {
    const startViewTransition = (
      document as Document & {
        startViewTransition?: (callback: () => Promise<void>) => { finished: Promise<void> }
      }
    ).startViewTransition
    let started = false
    const update = (): Promise<void> => {
      if (started) return Promise.resolve()
      started = true
      return new Promise<void>((resolve) => {
        let settled = false
        const finish = (): void => {
          if (settled) return
          settled = true
          window.clearTimeout(timer)
          this.rendition?.off('rendered', finish)
          resolve()
        }
        const timer = window.setTimeout(finish, 500)
        // 不能 await rendition.next()：View Transition 回调期间浏览器不派发
        // 动画帧，epubjs 的 next() 可能一直等帧而卡住。等 rendered 事件或
        // 兜底超时后再结束过渡，旧页快照会一直盖在空白阶段上。
        this.rendition?.on('rendered', finish)
        try {
          void action().catch(finish)
        } catch {
          finish()
        }
      })
    }
    if (typeof startViewTransition !== 'function') {
      await action()
      return
    }
    try {
      const transition = startViewTransition.call(document, update)
      await transition.finished
    } catch {
      // 浏览器跳过过渡（如页面隐藏）时仍要完成翻页。
      if (!started) await action()
    }
  }

  // 定位到 CFI 或百分比（如 "50%"、"0.5"、"50"），不发位置事件。
  private navigateToCoord(input: string): boolean {
    if (!this.rendition || !this.book) return false
    const s = input.trim()
    if (!s) return false
    if (s.toLowerCase().startsWith('epubcfi(')) {
      void this.rendition.display(s)
      return true
    }
    let pct: number
    if (s.endsWith('%')) {
      pct = parseFloat(s.slice(0, -1)) / 100
    } else {
      const n = parseFloat(s)
      if (isNaN(n)) return false
      pct = n <= 1 ? n : n / 100
    }
    if (isNaN(pct) || pct < 0 || pct > 1) return false
    const total = this.spineLength || this.book.packaging.spine.length
    if (total <= 0) return false
    const idx = Math.min(total - 1, Math.max(0, Math.floor(pct * total)))
    const section = this.book.spine.get(idx)
    if (!section) return false
    void this.rendition.display(section.href)
    return true
  }

  goToLocation(input: string): boolean {
    const ok = this.navigateToCoord(input)
    if (ok) this.notifyPosition(true)
    return ok
  }

  // 当前位置的 CFI 即内容坐标。
  getContentCoord(): string | null {
    return this.currentCfi
  }

  goToContentCoord(coord: string): boolean {
    return this.navigateToCoord(coord)
  }

  goToToc(item: TocItem): void {
    if (!this.rendition) return
    const target = String(item.location)
    if (!target) return
    void this.rendition.display(target)
    this.notifyPosition(true)
  }

  // ---- 书签 ----

  // 书签展示名：优先百分比，退化为章节序号。
  private bookmarkLabel(): string {
    const loc = this.rendition?.location
    if (loc) {
      const pct = typeof loc.start.percentage === 'number' ? loc.start.percentage : -1
      if (typeof pct === 'number' && pct >= 0) return `${Math.round(pct * 100)}%`
      return `${loc.start.index + 1}`
    }
    return '-'
  }

  toggleBookmark(): void {
    toggleBookmarkSynced({
      state: this.state,
      opts: this.opts,
      refresh: () => this.updateBookmarkedFlag(),
      coord: this.getContentCoord(),
      label: this.bookmarkLabel(),
      matches: (b, coord) => String(b.location) === coord,
    })
  }

  removeBookmark(id: string): void {
    removeBookmarkSynced(
      { state: this.state, opts: this.opts, refresh: () => this.updateBookmarkedFlag() },
      id,
    )
  }

  goToBookmark(item: ReaderBookmark): void {
    if (this.navigateToCoord(String(item.location))) this.notifyPosition(true)
  }

  private updateBookmarkedFlag(): void {
    this.state.bookmarked =
      !!this.currentCfi && this.state.bookmarks.some((b) => b.location === this.currentCfi)
  }

  private onRelocated = (location: Location): void => {
    this.applyLocation(location)
  }

  private suppressNextRenditionTap(): void {
    this.suppressNextTap = true
    if (this.suppressTapResetTimer !== null) window.clearTimeout(this.suppressTapResetTimer)
    this.suppressTapResetTimer = window.setTimeout(() => {
      this.suppressNextTap = false
      this.suppressTapResetTimer = null
    }, 600)
  }

  private cancelRenditionTouch(): void {
    if (this.twoFingerFinishTimer !== null) {
      window.clearTimeout(this.twoFingerFinishTimer)
      this.twoFingerFinishTimer = null
    }
    this.twoFingerTap = null
  }

  private finishRenditionTwoFingerTap(): void {
    const tap = this.twoFingerTap
    this.cancelRenditionTouch()
    if (!tap || !tap.valid || Date.now() - tap.startedAt > TWO_FINGER_TAP_MS) return
    this.suppressNextRenditionTap()
    this.opts.onToggleChrome?.()
  }

  private touchDistance(a: Touch, b: Touch): number {
    return Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)
  }

  private onRenditionTouchStart = (event: TouchEvent): void => {
    this.lastTouchAt = Date.now()
    if (this.twoFingerTap) {
      this.cancelRenditionTouch()
      return
    }
    if (event.touches.length !== 2) return
    if (this.destroyed || !this.opts.onToggleChrome) return
    const target = event.target as Element | null
    if (target?.closest?.('a, button, input, textarea, select')) return
    const doc = (event.target as Node | null)?.ownerDocument ?? null
    if (doc?.getSelection()?.toString().trim()) return
    const a = event.touches[0]!
    const b = event.touches[1]!
    this.twoFingerTap = {
      startedAt: Date.now(),
      points: new Map<number, { x: number; y: number }>([
        [a.identifier, { x: a.clientX, y: a.clientY }],
        [b.identifier, { x: b.clientX, y: b.clientY }],
      ]),
      distance: this.touchDistance(a, b),
      valid: true,
    }
  }

  private onRenditionTouchMove = (event: TouchEvent): void => {
    const tap = this.twoFingerTap
    if (!tap || !tap.valid) return
    if (event.touches.length > 2) {
      tap.valid = false
      return
    }
    for (const touch of Array.from(event.touches)) {
      const start = tap.points.get(touch.identifier)
      if (!start || Math.hypot(touch.clientX - start.x, touch.clientY - start.y) > TWO_FINGER_MOVE_TOLERANCE) {
        tap.valid = false
        return
      }
    }
    if (
      event.touches.length === 2 &&
      Math.abs(this.touchDistance(event.touches[0]!, event.touches[1]!) - tap.distance) > TWO_FINGER_MOVE_TOLERANCE
    ) {
      tap.valid = false
    }
  }

  private onRenditionTouchEnd = (event: TouchEvent): void => {
    this.lastTouchAt = Date.now()
    const tap = this.twoFingerTap
    if (!tap) return
    if (event.touches.length === 0) {
      this.finishRenditionTwoFingerTap()
      return
    }
    if (!tap.valid || this.twoFingerFinishTimer !== null) return
    if (Date.now() - tap.startedAt <= TWO_FINGER_TAP_MS) {
      this.twoFingerFinishTimer = window.setTimeout(() => {
        this.twoFingerFinishTimer = null
        this.finishRenditionTwoFingerTap()
      }, TWO_FINGER_LIFT_SETTLE_MS)
    }
  }

  private onRenditionTouchCancel = (): void => {
    this.cancelRenditionTouch()
  }

  private onRenditionKeydown = (event: KeyboardEvent): void => {
    if (event.ctrlKey || event.metaKey || event.altKey || event.isComposing) return
    const target = event.target as HTMLElement | null
    if (target?.isContentEditable) return
    if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return
    if (event.key === 'h' || event.key === 'H') {
      event.preventDefault()
      this.opts.onToggleChrome?.()
      return
    }
    if (event.shiftKey) return
    const prevKey = event.key === 'ArrowLeft' || event.key === 'ArrowUp'
    const nextKey = event.key === 'ArrowRight' || event.key === 'ArrowDown'
    if (this.turnMode === 'paginated') {
      if (prevKey) {
        event.preventDefault()
        this.opts.onArrowKey?.('prev')
      } else if (nextKey) {
        event.preventDefault()
        this.opts.onArrowKey?.('next')
      }
      return
    }
    if (this.turnMode === 'scroll') {
      if (event.key === 'ArrowUp') {
        event.preventDefault()
        this.opts.onArrowKey?.('prev')
      } else if (event.key === 'ArrowDown') {
        event.preventDefault()
        this.opts.onArrowKey?.('next')
      }
    }
  }

  private imageElementUrl(el: Element): string {
    if (el.localName === 'img') {
      const img = el as Element & { currentSrc?: string; src?: string }
      return img.currentSrc || img.src || el.getAttribute('src') || ''
    }
    if (el.localName === 'image') {
      return el.getAttribute('href') || el.getAttributeNS('http://www.w3.org/1999/xlink', 'href') || ''
    }
    return ''
  }

  private handleRenditionImage(target: Element): boolean {
    if (!this.opts.onImageClick) return false
    const image = target.closest?.('img, image')
    if (!image) return false
    const url = this.imageElementUrl(image)
    if (!url) return false
    const doc = image.ownerDocument
    if (!doc) return false
    const urls: string[] = []
    let index = 0
    for (const item of Array.from(doc.querySelectorAll('img, image'))) {
      const itemUrl = this.imageElementUrl(item)
      if (!itemUrl) continue
      const existing = urls.indexOf(itemUrl)
      if (item === image) index = existing >= 0 ? existing : urls.length
      if (existing < 0) urls.push(itemUrl)
    }
    if (!urls.length) return false
    this.opts.onImageClick?.(urls, Math.max(0, index))
    return true
  }

  private onRenditionTap = (event?: MouseEvent): void => {
    if (this.suppressNextTap) {
      this.suppressNextTap = false
      if (this.suppressTapResetTimer !== null) {
        window.clearTimeout(this.suppressTapResetTimer)
        this.suppressTapResetTimer = null
      }
      return
    }
    const target = event?.target as (Node & { closest?: (selector: string) => Element | null }) | null
    if (target?.closest && this.handleRenditionImage(target as unknown as Element)) {
      event?.preventDefault?.()
      event?.stopPropagation?.()
      return
    }
    if (target?.closest?.('a, button, input, textarea, select')) return
    if (target?.ownerDocument?.getSelection()?.toString().trim()) return
    const rect = this.container?.getBoundingClientRect()
    if (!rect) return
    // 翻页模式下 iframe 宽度等于整本书的滚动宽度，翻页后父容器会横向滚动；
    // 事件里的 clientX 是 iframe 内部坐标，需要加上 iframe 自身相对视口的位置才能归位。
    const frameEl = target?.ownerDocument?.defaultView?.frameElement as HTMLElement | null
    const frameRect = frameEl?.getBoundingClientRect()
    const hasCoords = typeof event?.clientX === 'number' && typeof event?.clientY === 'number'
    const clientX = frameRect && hasCoords ? frameRect.left + event!.clientX : rect.left + rect.width / 2
    const clientY = frameRect && hasCoords ? frameRect.top + event!.clientY : rect.top + rect.height / 2
    const sourceCap = (event as (MouseEvent & { sourceCapabilities?: { firesTouchEvents?: boolean } }) | undefined)
      ?.sourceCapabilities
    const fromTouch = sourceCap?.firesTouchEvents === true || Date.now() - this.lastTouchAt < TOUCH_TAP_GUARD_MS
    const click = new MouseEvent('click', { bubbles: true, clientX, clientY })
    Object.defineProperty(click, '__bfInputType', { value: fromTouch ? 'touch' : 'mouse' })
    this.container?.dispatchEvent(click)
  }

  private applyLocation(location: Location): void {
    const start = location.start
    this.currentCfi = start.cfi
    let pct = -1
    if (typeof start.percentage === 'number' && start.percentage > 0) {
      pct = start.percentage
    }
    if (pct >= 0) {
      this.state.progress = pct
      this.state.locationLabel = `${Math.round(pct * 100)}%`
    } else {
      const idx = start.index
      this.state.locationLabel = `${idx + 1} / ${this.spineLength}`
      this.state.progress = this.spineLength > 0 ? idx / this.spineLength : 0
    }
    this.state.canPrev = !location.atStart
    this.state.canNext = !location.atEnd
    this.updateBookmarkedFlag()
  }

  // ---- 目录 ----

  private buildToc(): void {
    if (!this.book) return
    const items: TocItem[] = []
    let counter = 0
    const walk = (navs: NavItem[], level: number): void => {
      for (const item of navs) {
        const n = counter++
        items.push({
          id: item.id || `toc-${n}`,
          label: (item.label || '').trim() || `Section ${n + 1}`,
          location: item.href,
          level,
        })
        const subs = item.subitems
        if (subs && subs.length) walk(subs, level + 1)
      }
    }
    walk(this.book.navigation.toc, 0)
    this.state.toc = items
  }

  // ---- 阅读设置 ----

  private loadSettings(): void {
    const ff = localStorage.getItem(LS_FONT_FAMILY)
    if (ff) this.fontFamily = ff
    const fs = parseInt(localStorage.getItem(LS_FONT_SIZE) ?? '', 10)
    if (!isNaN(fs)) this.fontSize = Math.min(36, Math.max(12, fs))
    const th = parseInt(localStorage.getItem(LS_THEME) ?? '', 10)
    if (!isNaN(th)) this.themeIdx = ((th % THEMES.length) + THEMES.length) % THEMES.length
    const ls = parseFloat(localStorage.getItem(LS_LINE_SPACING) ?? '')
    if (!isNaN(ls)) this.lineSpacing = Math.min(3, Math.max(1.2, ls))
    const rw = parseInt(localStorage.getItem(LS_READING_WIDTH) ?? '', 10)
    if (!isNaN(rw)) this.readingWidth = Math.min(1400, Math.max(480, rw))
  }

  private buildThemeStyles(): Record<string, Record<string, string>> {
    const theme = THEMES[this.themeIdx] ?? THEMES[0]!
    const font = `${this.fontFamily} !important`
    const size = `${this.fontSize}px !important`
    const lineH = `${this.lineSpacing} !important`
    const body: Record<string, string> = {
      'background-color': theme.bg,
      color: theme.text,
      'font-family': font,
      'font-size': size,
      'line-height': lineH,
    }
    // 仅滚动模式限制阅读宽度并居中；翻页模式由 epubjs 管理分栏布局
    if (this.turnMode === 'scroll') {
      // epubjs 布局会在 body 上写内联 width/16px 级 padding/margin:0，需用 !important 覆盖才能居中
      body['max-width'] = `${this.readingWidth}px !important`
      body['margin'] = '0 auto !important'
      body['padding'] = '8px 16px !important'
    }
    return {
      html: { 'background-color': theme.bg, color: theme.text },
      body,
      p: { 'font-family': font, 'font-size': size, 'line-height': lineH },
    }
  }

  private applyThemes(): void {
    if (!this.rendition) return
    this.rendition.themes.register(THEME_NAME, this.buildThemeStyles())
    this.rendition.themes.select(THEME_NAME)
    if (this.container) {
      const theme = THEMES[this.themeIdx] ?? THEMES[0]!
      this.container.style.background = theme.bg
    }
  }

  private setFontSize(v: number): void {
    this.fontSize = Math.min(36, Math.max(12, Math.round(v)))
    localStorage.setItem(LS_FONT_SIZE, String(this.fontSize))
    this.applyThemes()
  }

  private setTheme(idx: number): void {
    this.themeIdx = ((idx % THEMES.length) + THEMES.length) % THEMES.length
    this.themeVersion.value++
    localStorage.setItem(LS_THEME, String(this.themeIdx))
    this.applyThemes()
  }

  destroy(): void {
    this.destroyed = true
    this.clearLayoutAnchor()
    if (this.rendition) {
      this.unbindRenditionEvents(this.rendition)
      this.rendition.destroy()
      this.rendition = null
    }
    if (this.book) {
      this.book.destroy()
      this.book = null
    }
    if (this.zip) {
      this.zip.destroy()
      this.zip = null
    }
    this.pendingBlobs.clear()
    for (const url of this.blobUrls.values()) {
      try { URL.revokeObjectURL(url) } catch { /* ignore */ }
    }
    this.blobUrls.clear()
    if (this.stageEl?.parentNode) {
      this.stageEl.parentNode.removeChild(this.stageEl)
      this.stageEl = null
    }
    if (this.container) {
      this.container.style.background = ''
    }
  }
}
