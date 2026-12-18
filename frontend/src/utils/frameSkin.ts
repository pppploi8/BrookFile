import { watch } from 'vue'
import type { SkinDetail } from '@/api/skins'
import { useSkinStore, type SkinHookContext } from '@/stores/skin'

type FrameSkinHook = {
  mount?: (root: HTMLElement, ctx: SkinHookContext & { surface?: 'frame' }) => void | (() => void)
  unmount?: (root: HTMLElement) => void
}

type FrameSkinWindow = Window & { BrookFileSkin?: FrameSkinHook }

interface FrameSkinState {
  key: string
  styleEl: HTMLLinkElement
  scriptEls: HTMLScriptElement[]
  cleanup: (() => void) | null
  mountedHook: FrameSkinHook | null
  mountedRoot: HTMLElement | null
  token: number
}

const frameStates = new WeakMap<Document, FrameSkinState>()
let frameSkinSeq = 0

function skinKey(detail: SkinDetail | null): string {
  if (!detail) return ''
  return [
    detail.id,
    detail.target,
    String(detail.revision),
    detail.style_url,
    detail.script_urls.join(','),
  ].join('|')
}

function disposeFrameSkin(doc: Document): void {
  const state = frameStates.get(doc)
  if (!state) return
  frameStates.delete(doc)
  if (state.cleanup) {
    try {
      state.cleanup()
    } catch (error) {
      console.warn('[skin] frame cleanup failed', error)
    }
  }
  if (state.mountedHook?.unmount && state.mountedRoot) {
    try {
      state.mountedHook.unmount(state.mountedRoot)
    } catch (error) {
      console.warn('[skin] frame unmount failed', error)
    }
  }
  doc.documentElement?.removeAttribute('data-skin')
  state.scriptEls.forEach(el => el.remove())
  state.styleEl.remove()
  const win = doc.defaultView as FrameSkinWindow | null
  if (win) {
    try {
      delete win.BrookFileSkin
    } catch {}
  }
}

function loadFrameScript(doc: Document, state: FrameSkinState, url: string): Promise<void> {
  return new Promise((resolve) => {
    const script = doc.createElement('script')
    script.src = url
    script.async = false
    script.dataset.bfFrameSkin = 'script'
    let settled = false
    const finish = (): void => {
      if (settled) return
      settled = true
      window.clearTimeout(timer)
      resolve()
    }
    script.onload = finish
    script.onerror = () => {
      console.warn('[skin] frame script load failed', url)
      finish()
    }
    const timer = window.setTimeout(finish, 5000)
    state.scriptEls.push(script)
    ;(doc.head || doc.documentElement).appendChild(script)
  })
}

async function mountFrameSkinScripts(
  doc: Document,
  state: FrameSkinState,
  detail: SkinDetail,
  token: number,
): Promise<void> {
  for (const url of detail.script_urls) {
    if (frameStates.get(doc) !== state || state.token !== token) return
    await loadFrameScript(doc, state, url)
  }
  if (frameStates.get(doc) !== state || state.token !== token) return
  const win = doc.defaultView as FrameSkinWindow | null
  const hook = win?.BrookFileSkin
  if (!hook || typeof hook.mount !== 'function' || !doc.body) return
  state.mountedHook = hook
  state.mountedRoot = doc.body
  try {
    const result = hook.mount(doc.body, {
      mode: 'app',
      surface: 'frame',
      skinId: detail.id,
      target: detail.target,
      baseUrl: detail.base_url,
      manifest: detail,
    })
    if (typeof result === 'function') state.cleanup = result
  } catch (error) {
    console.warn('[skin] frame mount failed', error)
  }
}

export function applySkinToFrameDocument(doc: Document | null, detail: SkinDetail | null): void {
  if (!doc || !doc.documentElement) return
  const key = skinKey(detail)
  const existing = frameStates.get(doc)
  if (existing && existing.key === key) return
  disposeFrameSkin(doc)
  if (!detail) return

  const token = ++frameSkinSeq
  doc.documentElement.dataset.skin = detail.id
  const link = doc.createElement('link')
  link.rel = 'stylesheet'
  link.href = detail.style_url
  link.dataset.bfFrameSkin = 'style'
  ;(doc.head || doc.documentElement).appendChild(link)

  const state: FrameSkinState = {
    key,
    styleEl: link,
    scriptEls: [],
    cleanup: null,
    mountedHook: null,
    mountedRoot: null,
    token,
  }
  frameStates.set(doc, state)
  if (detail.script_urls.length) {
    void mountFrameSkinScripts(doc, state, detail, token)
  }
}

export function applySkinToFrameElement(frame: HTMLIFrameElement | null | undefined, detail: SkinDetail | null): void {
  if (!frame) return
  try {
    const doc = frame.contentDocument
    if (!doc) return
    applySkinToFrameDocument(doc, detail)
  } catch {
    // 跨域 iframe 无法访问文档，跳过宿主皮肤注入
  }
}

export function useFrameSkin(frameRef: { readonly value: HTMLIFrameElement | null | undefined }) {
  const skinStore = useSkinStore()
  function syncFrameSkin(): void {
    applySkinToFrameElement(frameRef.value, skinStore.appliedDetail)
  }
  watch(() => skinStore.appliedDetail, syncFrameSkin, { flush: 'post' })
  return syncFrameSkin
}