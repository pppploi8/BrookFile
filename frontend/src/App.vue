<template>
  <el-config-provider :locale="elementLocale">
    <div v-if="loading" class="app-loading">
      <span class="app-loading-spinner" aria-hidden="true"></span>
      <p v-if="loadFailed" class="app-loading-text">{{ t('app.loadFailed') }}</p>
    </div>
    <router-view v-else />
  </el-config-provider>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElConfigProvider } from 'element-plus'
import zhCn from 'element-plus/es/locale/lang/zh-cn'
import en from 'element-plus/es/locale/lang/en'
import { useI18n } from 'vue-i18n'
import { getSystemInfo } from '@/api'
import { getSkinDetail, type SkinDetail } from '@/api/skins'
import type { DesktopAppearance } from '@/api/ai'
import { useUserStore } from '@/stores/user'
import { useThemeStore, type Theme } from '@/stores/theme'
import { useSkinStore } from '@/stores/skin'
import { useDesktopStore } from '@/stores/desktop'
import { useAppTabsStore, type AppTab } from '@/stores/appTabs'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const userStore = useUserStore()
const themeStore = useThemeStore()
const skinStore = useSkinStore()
const desktopStore = useDesktopStore()
const loading = ref(true)
const loadFailed = ref(false)
let retryTimer: ReturnType<typeof setInterval> | null = null

const elementLocale = computed(() => {
  return locale.value === 'zh' ? zhCn : en
})

const isSkinRenderPath = (path: string) => path.startsWith('/skin-render/')
const queryString = (value: unknown) => (typeof value === 'string' ? value : '')
const renderThemeFromQuery = (): Theme => {
  const value = queryString(route.query.__skin_theme)
  return value === 'light' || value === 'ink' ? value : 'dark'
}
const renderDockFromQuery = (): DesktopAppearance => (queryString(route.query.__skin_dock) === 'mac' ? 'mac' : 'windows')

const SKIN_PREVIEW_TABS: AppTab[] = [
  {
    appId: 'builtin:skin-components',
    title: '',
    kind: 'builtin',
    builtinKey: 'skin-components',
    titleKey: 'skin.previewComponents',
  },
  {
    appId: 'builtin:skin-settings',
    title: '',
    kind: 'builtin',
    builtinKey: 'skin-settings',
    titleKey: 'skin.previewSettings',
  },
]

function seedSkinRenderTabs(): void {
  const tabsStore = useAppTabsStore()
  if (!route.path.startsWith('/skin-render/desktop')) {
    tabsStore.tabs.splice(0, tabsStore.tabs.length)
    tabsStore.activeId = ''
    return
  }
  tabsStore.tabs.splice(0, tabsStore.tabs.length, ...SKIN_PREVIEW_TABS.map(tab => ({ ...tab })))
  if (route.path.endsWith('/components')) tabsStore.activeId = 'builtin:skin-components'
  else if (route.path.endsWith('/settings')) tabsStore.activeId = 'builtin:skin-settings'
  else tabsStore.activeId = ''
}

async function loadSkinRenderDetail(): Promise<SkinDetail | null> {
  const skinId = queryString(route.query.__skin_id)
  if (!skinId) return null
  try {
    return await getSkinDetail(skinId, queryString(route.query.__skin_target))
  } catch {
    return null
  }
}

watch(() => route.path, (newPath, oldPath) => {
  const isPreview = newPath.startsWith('/skins/preview/')
  const isRender = isSkinRenderPath(newPath)
  const isMainApp = newPath !== '/login' && newPath !== '/init' && newPath !== '/' && !isPreview && !isRender
  if (isMainApp) {
    desktopStore.setPreviewAppearance(null)
    themeStore.initTheme()
    if (userStore.loggedIn) {
      void skinStore.applyActiveSkin(Boolean(oldPath?.startsWith('/skins/preview/')))
    }
  } else if (isRender) {
    desktopStore.setPreviewAppearance(renderDockFromQuery())
  } else {
    themeStore.resetToLight()
    desktopStore.setPreviewAppearance(null)
    void skinStore.clearSkin()
  }
}, { immediate: true })

watch(() => route.query.__skin_dock, () => {
  if (isSkinRenderPath(route.path)) {
    desktopStore.setPreviewAppearance(renderDockFromQuery())
  }
})

function clearRetryTimer() {
  if (retryTimer !== null) {
    clearInterval(retryTimer)
    retryTimer = null
  }
}

async function loadSystemInfo() {
  const info = await getSystemInfo(true)
  userStore.setSystemInfo(info)
  clearRetryTimer()
  loadFailed.value = false

  if (!info.initialized) {
    if (route.path !== '/init') {
      await router.replace('/init')
    }
    loading.value = false
  } else if (!info.logged_in) {
    if (route.meta.public) {
      loading.value = false
      return
    }
    if (route.path !== '/login') {
      await router.replace({ path: '/login', query: { redirect: route.fullPath } })
    }
    loading.value = false
  } else {
    if (route.path === '/login' || route.path === '/init') {
      await router.replace('/')
    }
    if (isSkinRenderPath(route.path)) {
      themeStore.previewTheme(renderThemeFromQuery())
      seedSkinRenderTabs()
      const previewDetail = await loadSkinRenderDetail()
      loading.value = false
      await nextTick()
      if (previewDetail) {
        await skinStore.previewSkin(previewDetail, document.body)
      } else {
        await skinStore.clearSkin()
      }
      return
    }
    themeStore.initTheme()
    if (route.path.startsWith('/skins/preview/')) {
      await skinStore.clearSkin()
    } else {
      await skinStore.applyActiveSkin()
    }
    loading.value = false
  }
}

onMounted(async () => {
  await router.isReady()
  try {
    await loadSystemInfo()
  } catch {
    loadFailed.value = true
    retryTimer = setInterval(async () => {
      try {
        await loadSystemInfo()
      } catch {
        // continue retrying
      }
    }, 5000)
  }
})

onUnmounted(() => {
  clearRetryTimer()
})
</script>

<style>
.app-loading {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 16px;
  width: 100%;
  height: 100vh;
  height: 100dvh;
  background: var(--el-bg-color-page);
  color: var(--el-text-color-regular);
}

.app-loading-spinner {
  width: 26px;
  height: 26px;
  border: 3px solid var(--el-border-color-lighter);
  border-top-color: var(--el-color-primary);
  border-radius: 50%;
  animation: app-loading-spin 0.8s linear infinite;
}

.app-loading-text {
  margin: 0;
  color: var(--el-text-color-secondary);
  font-size: 14px;
  line-height: 1.5;
}

@keyframes app-loading-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
