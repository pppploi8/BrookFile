import { defineStore } from 'pinia'
import { ref } from 'vue'
import { getSkinState, type SkinDetail } from '@/api/skins'

export interface SkinHookContext {
  mode: 'app' | 'preview'
  surface?: 'frame'
  skinId: string
  target: 'active' | 'pending'
  baseUrl: string
  manifest: SkinDetail
}

interface SkinHook {
  mount?: (root: HTMLElement, ctx: SkinHookContext) => void | (() => void)
  unmount?: (root: HTMLElement) => void
}

type SkinWindow = Window & { BrookFileSkin?: SkinHook }

let loadedRoot: HTMLElement | null = null
let loadedHook: SkinHook | null = null
let loadedHookCleanup: (() => void) | null = null
let loadedMode: 'app' | 'preview' | null = null
let loadedDetail: SkinDetail | null = null
let injectSeq = 0
let applyChain: Promise<void> = Promise.resolve()
const appliedDetail = ref<SkinDetail | null>(null)

async function loadScript(url: string): Promise<void> {
  return new Promise((resolve) => {
    const script = document.createElement('script')
    script.src = url
    script.async = false
    script.dataset.bfSkinAsset = 'script'
    script.onload = () => resolve()
    script.onerror = () => {
      console.warn('[skin] script load failed', url)
      resolve()
    }
    document.head.appendChild(script)
  })
}

function cleanupInjected(): void {
  injectSeq += 1
  if (loadedHookCleanup) {
    try {
      loadedHookCleanup()
    } catch (error) {
      console.warn('[skin] cleanup failed', error)
    }
    loadedHookCleanup = null
  }
  if (loadedHook && loadedRoot) {
    try {
      loadedHook.unmount?.(loadedRoot)
    } catch (error) {
      console.warn('[skin] unmount failed', error)
    }
  }
  loadedHook = null
  loadedRoot = null
  const win = window as SkinWindow
  delete win.BrookFileSkin
  document.querySelectorAll('[data-bf-skin-asset]').forEach(el => el.remove())
  loadedMode = null
  loadedDetail = null
  appliedDetail.value = null
}

async function injectSkin(detail: SkinDetail, root: HTMLElement, mode: 'app' | 'preview'): Promise<void> {
  cleanupInjected()
  const seq = injectSeq
  const html = document.documentElement
  html.dataset.skin = detail.id
  if (mode === 'preview') {
    html.dataset.bfSkinPreview = 'true'
  } else {
    delete html.dataset.bfSkinPreview
  }
  const style = document.createElement('link')
  style.rel = 'stylesheet'
  style.href = detail.style_url
  style.dataset.bfSkinAsset = 'style'
  document.head.appendChild(style)
  appliedDetail.value = detail
  if (detail.script_urls.length) {
    const win = window as SkinWindow
    delete win.BrookFileSkin
    for (const url of detail.script_urls) {
      await loadScript(url)
      if (seq !== injectSeq) return
    }
  }
  if (seq !== injectSeq) return
  const hook = (window as SkinWindow).BrookFileSkin
  if (hook && typeof hook.mount === 'function') {
    loadedHook = hook
    loadedRoot = root
    const result = hook.mount(root, {
      mode,
      skinId: detail.id,
      target: detail.target,
      baseUrl: detail.base_url,
      manifest: detail,
    })
    if (typeof result === 'function') {
      loadedHookCleanup = result
    }
  }
  loadedMode = mode
  loadedDetail = detail
  appliedDetail.value = detail
}

export const useSkinStore = defineStore('skin', () => {
  const activeSkinId = ref<string | null>(null)
  const activeDetail = ref<SkinDetail | null>(null)
  const loading = ref(false)
  const initialized = ref(false)

  async function clearSkin(): Promise<void> {
    cleanupInjected()
    delete document.documentElement.dataset.skin
    delete document.documentElement.dataset.bfSkinPreview
    activeSkinId.value = null
    activeDetail.value = null
  }

  function applyActiveSkin(force = false): Promise<void> {
    if (!force && loadedMode === 'preview') return Promise.resolve()
    if (
      !force
      && initialized.value
      && loadedMode === 'app'
      && loadedDetail
      && loadedDetail.id === activeSkinId.value
    ) {
      return Promise.resolve()
    }
    const run = async () => {
      loading.value = true
      try {
        const state = await getSkinState()
        activeSkinId.value = state.active
        activeDetail.value = state.skin
        if (state.skin) {
          await injectSkin(state.skin, document.body, 'app')
        } else {
          cleanupInjected()
          delete document.documentElement.dataset.skin
          delete document.documentElement.dataset.bfSkinPreview
        }
        initialized.value = true
      } catch (error) {
        console.warn('[skin] load active skin failed', error)
      } finally {
        loading.value = false
      }
    }
    applyChain = applyChain.then(run, run)
    return applyChain
  }

  async function previewSkin(detail: SkinDetail, root: HTMLElement): Promise<void> {
    await injectSkin(detail, root, 'preview')
  }

  function restoreActiveFromState(): void {
    if (activeDetail.value && activeSkinId.value === activeDetail.value.id) {
      injectSkin(activeDetail.value, document.body, 'app').catch(error => {
        console.warn('[skin] restore active skin failed', error)
      })
    } else {
      applyActiveSkin(true).catch(() => {})
    }
  }

  return {
    activeSkinId,
    activeDetail,
    appliedDetail,
    loading,
    initialized,
    clearSkin,
    applyActiveSkin,
    previewSkin,
    restoreActiveFromState,
  }
})