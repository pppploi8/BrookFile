<template>
  <div ref="runnerEl" class="runner" :class="{ 'runner-full': fullscreen, 'runner-embedded': !fullscreen, 'runner-title-overlay': titleOverlay }">
    <div v-if="fullscreen || nativeFullscreen" ref="toolbarEl" class="runner-toolbar" :class="{ 'chrome-hidden': !titleVisible }">
      <div class="toolbar-left">
        <el-button :icon="HomeFilled" text :title="t('launcher.home')" @click="goHome">
          <span v-if="!isMobile" class="toolbar-label">{{ t('launcher.home') }}</span>
        </el-button>
        <el-button :icon="Refresh" text :title="t('aiOpen.runnerRefresh')" @click="refresh">
          <span v-if="!isMobile" class="toolbar-label">{{ t('aiOpen.runnerRefresh') }}</span>
        </el-button>
        <span class="toolbar-title" :title="displayTitle">{{ displayTitle }}</span>
      </div>
      <div v-if="frameActions.length" class="toolbar-right">
        <el-button
          v-for="action in frameActions"
          :key="action.id"
          text
          :title="action.label"
          @click="sendChromeAction(action.id)"
        >
          <el-icon v-if="actionIcon(action.icon)"><component :is="actionIcon(action.icon)" /></el-icon>
          <el-icon v-else-if="isMobile"><More /></el-icon>
          <span v-if="!isMobile" class="toolbar-label">{{ action.label }}</span>
        </el-button>
      </div>
    </div>

    <div class="runner-body">
      <div v-if="!resolved" class="runner-state runner-state-loading">
        <el-icon class="is-loading" :size="26"><Loading /></el-icon>
        <span>{{ t('aiOpen.runnerLoading') }}</span>
      </div>
      <div v-else-if="lookupFailed || !app" class="runner-state">{{ t('aiOpen.runnerRemoved') }}</div>
      <div v-else-if="!dirReady" class="runner-state">
        {{ t('aiOpen.runnerDirEmpty') }}
      </div>
      <div v-else-if="app.form === 'tunnel' && !app.channelOnline" class="runner-state">
        {{ t('aiOpen.runnerChannelOffline') }}
      </div>
      <div v-else-if="!info?.entryUrl" class="runner-state">{{ t('aiOpen.runnerRemoved') }}</div>
      <div v-else class="runner-frame">
        <div v-if="frameLoading" class="runner-loading">
          <el-icon class="is-loading" :size="32"><Loading /></el-icon>
          <span>{{ t('aiOpen.runnerLoading') }}</span>
          <span class="runner-loading-hint">{{ t('aiOpen.runnerLoadingHint') }}</span>
        </div>
        <iframe ref="frameEl" :key="frameKey" :src="frameSrc" class="runner-iframe" allow="clipboard-read; clipboard-write; fullscreen" allowfullscreen @load="onFrameLoad"></iframe>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch, type Component } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import {
  Back,
  HomeFilled,
  Refresh,
  FolderOpened,
  Star,
  Setting,
  FullScreen,
  Notebook,
  List,
  CollectionTag,
  Document,
  Plus,
  Edit,
  Delete,
  Lock,
  Key,
  Search,
  Loading,
  More,
} from '@element-plus/icons-vue'
import { appsState, getRunnerInfo, listApps, type RunnerInfo } from '@/api/ai'
import { useThemeStore } from '@/stores/theme'
import { useAppRunnerStore } from '@/stores/appRunner'
import { appDisplayName } from '@/utils/appI18n'
import { useFrameSkin } from '@/utils/frameSkin'

const props = defineProps<{ fullscreen?: boolean; appId?: string; overlay?: boolean; hidden?: boolean; tabMode?: boolean }>()
const emit = defineEmits<{ close: [] }>()
const route = useRoute()
const router = useRouter()
const { t, locale } = useI18n()

const fullscreen = computed(() => props.fullscreen === true)
const currentAppId = computed(() => props.appId || String(route.params.id ?? ''))
const info = ref<RunnerInfo | null>(null)
const resolved = ref(false)
const runnerEl = ref<HTMLElement>()
const frameKey = ref(0)
const frameEl = ref<HTMLIFrameElement>()
const syncFrameSkin = useFrameSkin(frameEl)
const frameLoading = ref(true)
const frameTitle = ref('')
const frameActions = ref<{ id: string; label: string; icon?: string }[]>([])
const closeGuard = ref(false)
const lookupFailed = ref(false)
const titleVisible = ref(true)
const titleOverlay = ref(false)
const nativeFullscreen = ref(false)
const toolbarEl = ref<HTMLElement>()
const toolbarHeight = ref(0)
let toolbarObserver: ResizeObserver | null = null
const isMobile = ref(window.innerWidth <= 768)
let closeRequestId = ''
let closeTimer: ReturnType<typeof setTimeout> | null = null
let closeRequestSeq = 0
let hiddenAt = 0
let checkingUpdate = false
let lastAutoCheckAt = 0
const chromeIconMap: Record<string, Component> = {
  back: Back,
  refresh: Refresh,
  folder: FolderOpened,
  star: Star,
  bookmark: CollectionTag,
  toc: List,
  fullscreen: FullScreen,
  notes: Notebook,
  settings: Setting,
  document: Document,
  plus: Plus,
  edit: Edit,
  delete: Delete,
  lock: Lock,
  key: Key,
  search: Search,
}
const actionIcon = (name?: string): Component | null => (name ? chromeIconMap[name] ?? null : null)
const app = computed(() => appsState.find(a => a.id === currentAppId.value))
const displayTitle = computed(() => frameTitle.value || (app.value ? appDisplayName(app.value) : ''))
const themeStore = useThemeStore()
const runnerStore = useAppRunnerStore()
const themeAtLoad = ref(themeStore.theme)
const frameSrc = computed(() => {
  const base = info.value?.entryUrl
  if (!base) return ''
  try {
    const url = new URL(base, window.location.origin)
    url.searchParams.set('theme', themeAtLoad.value)
    url.searchParams.set('locale', locale.value)
    return url.toString()
  } catch {
    return base
  }
})
const dirReady = computed(() => {
  const current = app.value
  if (!current || current.dirNeeds.length === 0) return true
  return current.dirNeeds
    .filter(need => need.required !== false)
    .every(need => current.bindings.some(binding => binding.dirKey === need.key && binding.path.trim().length > 0))
})

watch(displayTitle, (title) => {
  if (!fullscreen.value && !props.hidden) runnerStore.setTitle(title)
}, { immediate: true })

watch(frameActions, (actions) => {
  if (!fullscreen.value && !props.hidden) runnerStore.setActions(actions)
}, { deep: true, immediate: true })

watch(() => props.hidden, (hidden) => {
  if (fullscreen.value || hidden) return
  runnerStore.activate({ close: requestClose, refresh, action: sendChromeAction })
  runnerStore.setTitle(displayTitle.value)
  runnerStore.setActions(frameActions.value)
  runnerStore.setTitleVisible(titleVisible.value)
  runnerStore.setTitleOverlay(titleOverlay.value)
})

onMounted(async () => {
  checkMobile()
  window.addEventListener('resize', checkMobile)
  const id = currentAppId.value
  if (!id) {
    resolved.value = true
    return
  }
  if (!fullscreen.value && !props.hidden) {
    runnerStore.activate({ close: requestClose, refresh, action: sendChromeAction })
    runnerStore.setTitleOverlay(titleOverlay.value)
    runnerStore.setTitleVisible(titleVisible.value)
  }
  try {
    await loadRunnerInfo()
    if (!fullscreen.value && app.value?.renderMode === 'fullscreen') {
      if (props.tabMode) {
        emit('close')
        runnerStore.openFullscreen(id)
        return
      }
      runnerStore.openFullscreen(id)
      await router.replace('/apps')
      return
    }
  } catch {
    lookupFailed.value = true
  } finally {
    resolved.value = true
  }
  window.addEventListener('message', onFrameMessage)
  document.addEventListener('fullscreenchange', onFullscreenChange)
  document.addEventListener('visibilitychange', onVisibilityChange)
  document.addEventListener('resume', onPageResume)
  window.addEventListener('pageshow', onPageShow)
})

onUnmounted(() => {
  window.removeEventListener('resize', checkMobile)
  window.removeEventListener('message', onFrameMessage)
  document.removeEventListener('fullscreenchange', onFullscreenChange)
  document.removeEventListener('visibilitychange', onVisibilityChange)
  document.removeEventListener('resume', onPageResume)
  window.removeEventListener('pageshow', onPageShow)
  if (toolbarObserver) { toolbarObserver.disconnect(); toolbarObserver = null }
  clearCloseTimer()
  if (!fullscreen.value && !props.hidden) runnerStore.deactivate()
  if (document.fullscreenElement === runnerEl.value && document.exitFullscreen) {
    void document.exitFullscreen().catch(() => {})
  }
})

function checkMobile(): void {
  isMobile.value = window.innerWidth <= 768
}

function onFrameMessage(event: MessageEvent): void {
  if (event.origin !== window.location.origin) return
  if (!frameEl.value?.contentWindow || event.source !== frameEl.value.contentWindow) return
  const data = event.data as {
    type?: string
    title?: string
    actions?: { id?: string; label?: string; icon?: string }[]
    enabled?: boolean
    action?: string
    requestId?: string
    allow?: boolean
    visible?: boolean
  } | null
  if (!data) return
  if (data.type === 'bf:chrome-title') {
    frameTitle.value = String(data.title || '')
    return
  }
  if (data.type === 'bf:chrome-title-visible') {
    setTitleVisible(data.visible !== false)
    return
  }
  if (data.type === 'bf:chrome-title-overlay') {
    setTitleOverlay(data.enabled === true)
    return
  }
  if (data.type === 'bf:chrome-actions') {
    frameActions.value = (Array.isArray(data.actions) ? data.actions : [])
      .filter(action => action && action.id && action.label)
      .slice(0, 6)
      .map(action => ({ id: String(action.id), label: String(action.label), icon: action.icon ? String(action.icon) : undefined }))
    return
  }
  if (data.type === 'bf:chrome-close-guard') {
    closeGuard.value = data.enabled === true
    return
  }
  if (data.type === 'bf:chrome-fullscreen') {
    void handleFrameFullscreen(data.action)
    return
  }
  if (data.type === 'bf:chrome-close-response' && data.requestId === closeRequestId) {
    clearCloseTimer()
    closeRequestId = ''
    if (data.allow === true) exitToApps()
  }
}

async function loadRunnerInfo(): Promise<boolean> {
  const id = currentAppId.value
  if (!id) return false
  try {
    await listApps()
  } catch {}
  const next = await getRunnerInfo(id)
  const changed = !info.value
    || info.value.entryUrl !== next.entryUrl
    || info.value.version !== next.version
    || info.value.name !== next.name
    || info.value.renderMode !== next.renderMode
  info.value = next
  return changed
}

function rebuildFrame(): void {
  resetFrameState()
  frameKey.value += 1
}

async function checkForAppUpdate(force = false): Promise<void> {
  if (checkingUpdate) return
  const now = Date.now()
  if (!force && now - lastAutoCheckAt < 1500) return
  checkingUpdate = true
  lastAutoCheckAt = now
  try {
    if (await loadRunnerInfo()) rebuildFrame()
  } catch {
    // 网络不可用时保留当前页面，等下一次恢复事件再检查。
  } finally {
    checkingUpdate = false
  }
}

function onVisibilityChange(): void {
  if (props.hidden) return
  if (document.visibilityState === 'hidden') {
    hiddenAt = Date.now()
    return
  }
  if (!hiddenAt) return
  const hiddenFor = Date.now() - hiddenAt
  hiddenAt = 0
  if (hiddenFor > 800) void checkForAppUpdate(true)
}

function onPageShow(event: PageTransitionEvent): void {
  if (props.hidden) return
  if (event.persisted) void checkForAppUpdate(true)
}

function onPageResume(): void {
  if (props.hidden) return
  void checkForAppUpdate(true)
}

function sendChromeAction(id: string): void {
  frameEl.value?.contentWindow?.postMessage({ type: 'bf:chrome-action', id }, window.location.origin)
}

function setTitleVisible(visible: boolean): void {
  titleVisible.value = visible
  if (!fullscreen.value) runnerStore.setTitleVisible(visible)
}

function setTitleOverlay(enabled: boolean): void {
  titleOverlay.value = enabled === true
  if (!fullscreen.value && !props.hidden) runnerStore.setTitleOverlay(titleOverlay.value)
  void nextTick(sendInset)
}

function sendInset(): void {
  const top = titleOverlay.value
    ? (fullscreen.value || nativeFullscreen.value ? toolbarHeight.value : runnerStore.titleInset)
    : 0
  frameEl.value?.contentWindow?.postMessage({ type: 'bf:chrome-inset', top }, window.location.origin)
}

function observeToolbar(el: HTMLElement | undefined): void {
  if (toolbarObserver) { toolbarObserver.disconnect(); toolbarObserver = null }
  if (!el) { toolbarHeight.value = 0; return }
  toolbarHeight.value = el.offsetHeight
  if (typeof ResizeObserver !== 'undefined') {
    toolbarObserver = new ResizeObserver(() => { toolbarHeight.value = el.offsetHeight })
    toolbarObserver.observe(el)
  }
}

watch(toolbarEl, observeToolbar)
watch([titleOverlay, toolbarHeight, nativeFullscreen, () => runnerStore.titleInset], () => void nextTick(sendInset))

function onFrameLoad(): void {
  frameLoading.value = false
  frameTitle.value = ''
  frameActions.value = []
  closeGuard.value = false
  setTitleVisible(true)
  setTitleOverlay(false)
  syncFrameSkin()
  syncTheme()
  postFullscreenState()
  void nextTick(sendInset)
}

function syncTheme(): void {
  const iframe = frameEl.value
  if (iframe?.contentWindow) iframe.contentWindow.postMessage({ type: 'bf:theme', theme: themeStore.theme }, window.location.origin)
}

async function handleFrameFullscreen(action?: string): Promise<void> {
  const root = runnerEl.value
  if (!root) return
  try {
    if (action === 'exit') {
      if (document.fullscreenElement) await document.exitFullscreen()
    } else if (action === 'toggle') {
      if (document.fullscreenElement === root) await document.exitFullscreen()
      else if (!document.fullscreenElement) await root.requestFullscreen()
    } else if (action === 'enter') {
      if (!document.fullscreenElement) await root.requestFullscreen()
    }
  } catch {
    postFullscreenState()
  }
}

function onFullscreenChange(): void {
  nativeFullscreen.value = document.fullscreenElement === runnerEl.value
  postFullscreenState()
  void nextTick(sendInset)
}

function postFullscreenState(): void {
  frameEl.value?.contentWindow?.postMessage({
    type: 'bf:fullscreen-state',
    fullscreen: document.fullscreenElement === runnerEl.value,
  }, window.location.origin)
}

function requestClose(): void {
  if (!closeGuard.value) {
    exitToApps()
    return
  }
  clearCloseTimer()
  const requestId = `close_${Date.now()}_${++closeRequestSeq}`
  closeRequestId = requestId
  frameEl.value?.contentWindow?.postMessage({ type: 'bf:chrome-close-request', requestId }, window.location.origin)
  closeTimer = setTimeout(() => {
    clearCloseTimer()
    closeRequestId = ''
  }, 10000)
}

function clearCloseTimer(): void {
  if (closeTimer) {
    clearTimeout(closeTimer)
    closeTimer = null
  }
}

function exitToApps(): void {
  if (props.overlay || props.tabMode) {
    emit('close')
    return
  }
  const back = (window.history.state as { back?: string } | null)?.back
  if (back) router.back()
  else router.push('/apps')
}

function goHome(): void {
  if (fullscreen.value) {
    emit('close')
    if (router.currentRoute.value.path !== '/home') void router.push('/home')
    return
  }
  exitToApps()
}

watch(() => themeStore.theme, (theme) => {
  const iframe = frameEl.value
  if (iframe?.contentWindow) iframe.contentWindow.postMessage({ type: 'bf:theme', theme }, window.location.origin)
})

watch(locale, () => {
  resetFrameState()
  frameKey.value += 1
})

async function refresh(): Promise<void> {
  themeAtLoad.value = themeStore.theme
  resetFrameState()
  try {
    await loadRunnerInfo()
  } catch {}
  frameKey.value += 1
}

function resetFrameState(): void {
  clearCloseTimer()
  closeRequestId = ''
  closeGuard.value = false
  frameTitle.value = ''
  frameActions.value = []
  frameLoading.value = true
  setTitleVisible(true)
  setTitleOverlay(false)
}
</script>

<style scoped>
.runner {
  display: flex;
  flex-direction: column;
  background: var(--el-bg-color);
  overflow: hidden;
}
.runner-full {
  position: fixed;
  inset: 0;
  z-index: 1000;
}
.runner-embedded {
  width: 100%;
  height: 100%;
  min-height: 0;
  flex: 1;
  min-width: 0;
}
.runner:fullscreen {
  width: 100vw;
  height: 100vh;
}
.runner-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 16px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  flex-shrink: 0;
  transition: opacity 0.18s ease, visibility 0.18s;
}
.runner-title-overlay .runner-toolbar {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  z-index: 20;
  background: var(--el-bg-color);
}
.runner-toolbar.chrome-hidden {
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
}
.toolbar-left {
  display: flex;
  align-items: center;
  min-width: 0;
  flex: 1;
}
.toolbar-right {
  display: flex;
  align-items: center;
  gap: 0;
  flex-shrink: 0;
  margin-left: auto;
}
.toolbar-title {
  font-size: 15px;
  font-weight: 600;
  margin-left: 12px;
  max-width: 42vw;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
@media (max-width: 768px) {
  .runner-toolbar {
    gap: 4px;
    padding: 4px 6px;
  }
  .runner-toolbar :deep(.el-button) {
    width: 30px;
    height: 30px;
    min-width: 30px;
    padding: 0;
    margin-left: 0;
    border-radius: 6px;
  }
  .runner-toolbar :deep(.el-button + .el-button) {
    margin-left: 0;
  }
  .runner-toolbar :deep(.el-icon) {
    font-size: 18px;
    margin: 0;
  }
  .runner-toolbar :deep(.el-button > span:empty) {
    display: none;
  }
  .toolbar-left,
  .toolbar-right {
    gap: 0;
  }
  .toolbar-title {
    flex: 1;
    min-width: 0;
    margin-left: 6px;
    font-size: 13px;
    max-width: none;
  }
}
.runner-body {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  display: flex;
}
.runner-state {
  margin: auto;
  color: var(--el-text-color-secondary);
  font-size: 14px;
  text-align: center;
}
.runner-state-loading {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}
.runner-frame {
  width: 100%;
  height: 100%;
  min-height: 0;
  display: flex;
  position: relative;
}
.runner-loading {
  position: absolute;
  inset: 0;
  z-index: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  background: var(--el-bg-color);
  color: var(--el-text-color-regular);
  font-size: 14px;
}
.runner-loading-hint {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.runner-iframe {
  flex: 1;
  width: 100%;
  height: 100%;
  min-height: 0;
  display: block;
  border: none;
  background: var(--el-bg-color);
}
.frame-content {
  flex: 1;
  min-width: 0;
  padding: 32px;
}
.demo-title {
  font-size: 24px;
  font-weight: 600;
  margin-bottom: 8px;
}
.demo-text {
  font-size: 14px;
  color: var(--el-text-color-regular);
  margin-bottom: 24px;
}
.demo-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: 12px;
}
.demo-cell {
  height: 72px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  display: flex;
  align-items: center;
  padding: 0 16px;
}
.demo-bar {
  height: 8px;
  border-radius: 4px;
  background: var(--el-color-primary-light-5);
}
</style>
