<template>
  <div class="home-container" :class="{ dark: themeStore.isDark, ink: themeStore.isInk }">
    <div class="main-content">
      <header class="header" v-if="!isRunnerEmbedded || runnerStore.titleVisible">
        <div class="header-left">
          <div class="brand">
            <BrandLogo :src="userStore.systemLogoUrl" :size="28" />
            <span class="brand-name">{{ userStore.systemName }}</span>
          </div>
          <template v-if="route.name !== 'HomeLauncher'">
            <div class="brand-divider"></div>
            <div v-if="isRunnerEmbedded" class="embedded-title">
              <h2 class="page-title runner-page-title" :title="runnerTitle">{{ runnerTitle }}</h2>
              <el-button :icon="Refresh" text @click="runnerStore.refresh()">{{ t('aiOpen.runnerRefresh') }}</el-button>
            </div>
            <h2 v-else class="page-title">{{ currentCategoryLabel }}</h2>
          </template>
        </div>

        <div class="header-right">
          <div v-if="isRunnerEmbedded && runnerStore.actions.length" class="runner-header-actions">
            <el-button
              v-for="action in runnerStore.actions"
              :key="action.id"
              text
              @click="runnerStore.runAction(action.id)"
            >
              <el-icon v-if="actionIcon(action.icon)"><component :is="actionIcon(action.icon)" /></el-icon>
              <span>{{ action.label }}</span>
            </el-button>
          </div>
          <div class="header-actions">
            <NotificationBell />
            <el-dropdown trigger="click" @command="handleLangCommand">
              <div class="action-btn lang-btn">
                <svg class="action-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <circle cx="12" cy="12" r="10"/>
                  <path d="M2 12h20M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
                </svg>
              </div>
              <template #dropdown>
                <el-dropdown-menu>
                  <el-dropdown-item :command="'zh'" :class="{ active: locale === 'zh' }">中文</el-dropdown-item>
                  <el-dropdown-item :command="'en'" :class="{ active: locale === 'en' }">English</el-dropdown-item>
                </el-dropdown-menu>
              </template>
            </el-dropdown>

            <el-dropdown trigger="click" @command="handleThemeCommand">
              <div class="action-btn theme-btn" :title="t('home.theme')">
                <el-icon><component :is="themeIcon" /></el-icon>
              </div>
              <template #dropdown>
                <el-dropdown-menu class="theme-dropdown">
                  <el-dropdown-item
                    v-for="option in themeOptions"
                    :key="option.value"
                    :command="option.value"
                    :class="{ active: themeStore.theme === option.value }"
                  >
                    <el-icon><component :is="option.icon" /></el-icon>
                    <span>{{ option.label }}</span>
                  </el-dropdown-item>
                </el-dropdown-menu>
              </template>
            </el-dropdown>
          </div>

          <el-dropdown trigger="click" @command="handleCommand">
            <div class="user-menu">
              <el-avatar :size="36" class="header-avatar" :src="avatarUrl">
                <template v-if="!avatarUrl">
                  {{ userStore.user?.username?.charAt(0).toUpperCase() }}
                </template>
              </el-avatar>
              <span class="header-username">{{ userStore.user?.username }}</span>
              <el-icon class="dropdown-arrow"><ArrowDown /></el-icon>
            </div>
            <template #dropdown>
              <el-dropdown-menu class="custom-dropdown">
                <el-dropdown-item command="aiManage">
                  <el-icon><MagicStick /></el-icon>
                  <span>{{ t('aiOpen.manage') }}</span>
                </el-dropdown-item>
                <el-dropdown-item command="profile">
                  <el-icon><UserFilled /></el-icon>
                  <span>{{ t('home.profileCenter') }}</span>
                </el-dropdown-item>
                <el-dropdown-item command="accountManagement" v-if="userStore.user?.is_admin">
                  <el-icon><User /></el-icon>
                  <span>{{ t('home.accountManagement') }}</span>
                </el-dropdown-item>
                <el-dropdown-item command="appAdmin" v-if="userStore.user?.is_admin">
                  <el-icon><Grid /></el-icon>
                  <span>{{ t('aiOpen.appAdmin') }}</span>
                </el-dropdown-item>
                <el-dropdown-item command="settings" v-if="userStore.user?.is_admin">
                  <el-icon><Setting /></el-icon>
                  <span>{{ t('home.settings') }}</span>
                </el-dropdown-item>
                <el-dropdown-item command="logout" divided>
                  <el-icon><SwitchButton /></el-icon>
                  <span>{{ t('home.logout') }}</span>
                </el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
        </div>
      </header>

      <AppTabBar />

      <main class="content-area" :class="{ 'content-area-full': isRunnerEmbedded || route.name === 'AppWorkspace' || route.name === 'AppOpen' }">
        <div v-if="routeLoading || navState.pending" class="route-loading">
          <div class="route-loading-spinner"></div>
        </div>
        <router-view v-else />
      </main>
    </div>

    <AiAppRunner
      v-if="runnerStore.fullscreenAppId"
      :app-id="runnerStore.fullscreenAppId"
      fullscreen
      overlay
      @close="runnerStore.closeFullscreen()"
    />
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, watch, nextTick } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessageBox } from 'element-plus'
import {
  ArrowDown,
  Setting,
  SwitchButton,
  Sunny,
  Moon,
  Reading,
  User,
  UserFilled,
  MagicStick,
  Grid,
  Refresh,
} from '@element-plus/icons-vue'
import { logout, fetchAvatar } from '@/api'
import { useUserStore } from '@/stores/user'
import { useThemeStore } from '@/stores/theme'
import type { Theme } from '@/stores/theme'
import { useAppRunnerStore } from '@/stores/appRunner'
import { useAppTabsStore, builtinTabByPath } from '@/stores/appTabs'
import BrandLogo from '@/components/BrandLogo.vue'
import AppTabBar from '@/components/AppTabBar.vue'
import NotificationBell from '@/components/ai/NotificationBell.vue'
import AiAppRunner from '@/views/ai/AiAppRunner.vue'
import { listApps, appsState, getLauncherLayout, type AiApp } from '@/api/ai'
import { appDisplayName } from '@/utils/appI18n'
import { navState } from '@/utils/navState'
import { getChromeActionIcon } from '@/utils/chromeActions'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const userStore = useUserStore()
const themeStore = useThemeStore()
const runnerStore = useAppRunnerStore()
const tabsStore = useAppTabsStore()
const actionIcon = getChromeActionIcon

const themeOptions = computed(() => [
  { value: 'light' as const, label: t('home.themeLight'), icon: Sunny },
  { value: 'dark' as const, label: t('home.themeDark'), icon: Moon },
  { value: 'ink' as const, label: t('home.themeInk'), icon: Reading },
])
const themeIcon = computed(() => {
  if (themeStore.theme === 'dark') return Moon
  if (themeStore.theme === 'ink') return Reading
  return Sunny
})

const routeLoading = ref(false)
const pendingPath = ref<string | null>(null)

let routeLoadingTimer: ReturnType<typeof setTimeout> | null = null

const beforeGuard = router.beforeEach((to, from) => {
  if (to.path !== from.path && to.path.startsWith('/')) {
    pendingPath.value = to.path
    routeLoading.value = true
    if (routeLoadingTimer) clearTimeout(routeLoadingTimer)
    routeLoadingTimer = setTimeout(() => {
      routeLoading.value = false
    }, 10000)
  }
})
router.afterEach(() => {
  pendingPath.value = null
  if (routeLoadingTimer) { clearTimeout(routeLoadingTimer); routeLoadingTimer = null }
  nextTick(() => { routeLoading.value = false })
})

const avatarUrl = ref<string | undefined>(undefined)

watch(() => userStore.avatarBlob, (newBlob) => {
  if (avatarUrl.value) {
    URL.revokeObjectURL(avatarUrl.value)
    avatarUrl.value = undefined
  }
  if (newBlob) {
    avatarUrl.value = URL.createObjectURL(newBlob)
  }
}, { immediate: true })

onUnmounted(() => {
  if (avatarUrl.value) {
    URL.revokeObjectURL(avatarUrl.value)
  }
  if (routeLoadingTimer) { clearTimeout(routeLoadingTimer); routeLoadingTimer = null }
  beforeGuard()
})

const isRunnerEmbedded = computed(() => (route.name === 'AppWorkspace' && tabsStore.activeTab?.kind === 'app') || route.name === 'AiDevPreview')

const runnerTitle = computed(() => {
  const current = appsState.find(item => item.id === (tabsStore.activeId || String(route.params.id || '')))
  const active = tabsStore.activeTab
  const tabTitle = active
    ? (active.kind === 'builtin' && active.titleKey ? t(active.titleKey) : active.title)
    : ''
  const name = runnerStore.title || tabTitle || current?.name || ''
  return name || t('aiOpen.apps')
})

const currentCategoryLabel = computed(() => {
  const currentPath = pendingPath.value || route.path
  const active = tabsStore.activeTab
  if (route.name === 'AppWorkspace' && active?.kind === 'builtin') {
    return active.titleKey ? t(active.titleKey) : active.title
  }
  if (currentPath === '/home') {
    return t('launcher.home')
  }
  if (currentPath === '/apps') {
    return t('aiOpen.apps')
  }
  if (currentPath === '/apps/manage') {
    return t('launcher.manageApps')
  }
  if (currentPath === '/account-management') {
    return t('home.accountManagement')
  }
  if (currentPath === '/profile') {
    return t('home.profileCenter')
  }
  if (currentPath === '/settings') {
    return t('home.settings')
  }
  if (currentPath.startsWith('/notifications')) {
    return t('aiOpen.notifications')
  }
  if (currentPath.startsWith('/ai/guide')) {
    return t('aiOpen.guide')
  }
  if (currentPath.startsWith('/ai/connections')) {
    return t('aiOpen.connections')
  }
  if (currentPath.startsWith('/apps/admin')) {
    return t('aiOpen.appAdmin')
  }
  if (currentPath.startsWith('/apps/')) {
    const appId = currentPath.split('/')[2] || ''
    const app = appsState.find(item => item.id === appId)
    return app ? appDisplayName(app) : ''
  }
  if (currentPath.startsWith('/ai/manage')) {
    return t('aiOpen.manage')
  }
  if (currentPath === '/recycle-bin') {
    return t('home.categories.recycleBin')
  }
  if (currentPath.startsWith('/files')) {
    return t('home.categories.files')
  }
  if (currentPath.startsWith('/shares')) {
    return t('share.title')
  }
  return ''
})

const handleLangCommand = (command: string) => {
  locale.value = command
  localStorage.setItem('locale', command)
}

const handleThemeCommand = (command: string) => {
  themeStore.setTheme(command as Theme)
}

const handleCommand = async (command: string) => {
  if (command === 'logout') {
    try {
      await ElMessageBox.confirm(
        t('home.logout') + '?',
        t('common.confirm'),
        {
          type: 'warning',
        }
      )
      await logout()
      userStore.logout()
      router.push('/login')
    } catch {
    }
  } else if (command === 'settings') {
    router.push('/settings')
  } else if (command === 'accountManagement') {
    router.push('/account-management')
  } else if (command === 'profile') {
    router.push('/profile')
  } else if (command === 'aiManage') {
    router.push('/ai/manage')
  } else if (command === 'appAdmin') {
    router.push('/apps/admin')
  }
}

const loadAvatar = async () => {
  if (userStore.user?.id) {
    const blob = await fetchAvatar(userStore.user.id)
    userStore.setAvatar(blob)
  }
}

let defaultAppHandled = false
let appsLoading: Promise<void> | null = null

function loadAppsOnce(): Promise<void> {
  if (appsState.length) return Promise.resolve()
  if (!appsLoading) {
    appsLoading = listApps().then(() => {}).catch(() => {}).finally(() => {
      appsLoading = null
    })
  }
  return appsLoading
}

function sysPathOf(key: string): string | null {
  switch (key) {
    case 'sys:files':
      return '/files'
    case 'sys:shares':
      return userStore.user?.has_shares ? '/shares' : null
    case 'sys:recycle':
      return userStore.user?.recycle_bin_enabled ? '/recycle-bin' : null
    case 'sys:manage':
      return '/apps/manage'
    default:
      return null
  }
}

function firstLauncherTarget(
  layout: string,
  eligible: Map<string, AiApp>,
): { app: AiApp } | { path: string } | undefined {
  if (!layout) return undefined
  try {
    const data = JSON.parse(layout) as { items?: Record<string, unknown>[] }
    if (!Array.isArray(data.items)) return undefined
    const keys: string[] = []
    for (const raw of data.items) {
      if (raw.type === 'item' && typeof raw.key === 'string') {
        keys.push(raw.key)
        continue
      }
      if (raw.type === 'folder' && Array.isArray(raw.items)) {
        for (const key of raw.items) {
          if (typeof key === 'string') keys.push(key)
        }
      }
    }
    for (const key of keys) {
      if (key.startsWith('app:')) {
        const app = eligible.get(key.slice(4))
        if (app) return { app }
        continue
      }
      const path = sysPathOf(key)
      if (path) return { path }
    }
  } catch {}
  return undefined
}

async function openDefaultAppIfNeeded(): Promise<void> {
  if (defaultAppHandled || route.name !== 'HomeLauncher') return
  defaultAppHandled = true
  if (tabsStore.tabs.length) return
  const [layout] = await Promise.all([getLauncherLayout().catch(() => ''), loadAppsOnce()])
  const eligible = new Map(
    appsState
      .filter(app => app.status === 'active' && app.enabled)
      .map(app => [app.id, app]),
  )
  const target = firstLauncherTarget(layout, eligible) || { path: '/files' }
  if ('path' in target) {
    await router.replace(target.path)
    return
  }
  const first = target.app
  if (first.renderMode === 'fullscreen') {
    runnerStore.openFullscreen(first.id)
    return
  }
  tabsStore.open(first.id, appDisplayName(first))
  await router.replace('/apps')
}

watch(() => route.name, () => {
  void openDefaultAppIfNeeded()
})

watch(
  () => [route.path, userStore.loggedIn] as const,
  ([path, loggedIn]) => {
    if (!loggedIn) return
    const builtin = builtinTabByPath(path)
    if (!builtin) return
    tabsStore.openBuiltin(builtin.key, builtin.titleKey)
    router.replace('/apps')
  },
  { immediate: true },
)

onMounted(() => {
  loadAvatar()
  void loadAppsOnce()
  void openDefaultAppIfNeeded()
})
</script>

<style scoped>
.home-container {
  --bg-primary: #ffffff;
  --bg-secondary: #f5f7fa;
  --bg-tertiary: #fafafa;
  --text-primary: #1f2937;
  --text-secondary: #6b7280;
  --text-muted: #9ca3af;
  --border-color: #d1d5db;
  --border-light: rgba(0, 0, 0, 0.06);
  --sidebar-bg: linear-gradient(180deg, #ffffff 0%, #fafafa 100%);
  --sidebar-glow: rgba(14, 165, 233, 0.08);
  --nav-item-color: #6b7280;
  --nav-item-hover: #374151;
  --nav-item-active: #0284c7;
  --header-bg: rgba(255, 255, 255, 0.9);
  --dropdown-bg: #ffffff;
  --action-btn-bg: #f3f4f6;
  --action-btn-hover: #e5e7eb;
  --card-bg: rgba(255, 255, 255, 0.03);
  --card-border: rgba(0, 0, 0, 0.05);
  --scrollbar-thumb: rgba(0, 0, 0, 0.15);
  --icon-color: #6b7280;
  --mobile-nav-bg: rgba(255, 255, 255, 0.95);
  --mobile-header-bg: rgba(255, 255, 255, 0.98);
}

.home-container.dark {
  --bg-primary: #0f0f12;
  --bg-secondary: #141418;
  --bg-tertiary: #1a1a1f;
  --text-primary: #fafafa;
  --text-secondary: #a1a1aa;
  --text-muted: #71717a;
  --border-color: rgba(255, 255, 255, 0.06);
  --border-light: rgba(255, 255, 255, 0.06);
  --sidebar-bg: linear-gradient(180deg, #1a1a1f 0%, #141418 100%);
  --sidebar-glow: rgba(14, 165, 233, 0.15);
  --nav-item-color: #a1a1aa;
  --nav-item-hover: #e4e4e7;
  --nav-item-active: #38bdf8;
  --header-bg: rgba(20, 20, 24, 0.8);
  --dropdown-bg: #1a1a1f;
  --action-btn-bg: rgba(255, 255, 255, 0.05);
  --action-btn-hover: rgba(255, 255, 255, 0.1);
  --card-bg: rgba(255, 255, 255, 0.03);
  --card-border: rgba(255, 255, 255, 0.05);
  --scrollbar-thumb: rgba(255, 255, 255, 0.1);
  --icon-color: #a1a1aa;
  --mobile-nav-bg: rgba(15, 15, 18, 0.95);
  --mobile-header-bg: rgba(15, 15, 18, 0.98);
}

.home-container {
  display: flex;
  width: 100vw;
  height: 100vh;
  height: 100dvh;
  overflow: hidden;
  background: var(--bg-primary);
}

.main-content {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-primary);
}

.header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 20px 32px;
  background: var(--header-bg);
  backdrop-filter: blur(12px);
  border-bottom: 1px solid var(--border-light);
  position: sticky;
  top: 0;
  z-index: 10;
}

.header-left {
  display: flex;
  align-items: center;
  min-width: 0;
  flex: 1;
  gap: 8px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.brand-name {
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
  letter-spacing: -0.4px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.brand-divider {
  width: 1px;
  height: 20px;
  margin: 0 14px;
  background: var(--border-light);
}

.embedded-title {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.runner-page-title {
  max-width: 40vw;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.runner-header-actions {
  display: flex;
  align-items: center;
  gap: 0;
}

.page-title {
  font-size: 24px;
  font-weight: 700;
  color: var(--text-primary);
  margin: 0;
  letter-spacing: -0.5px;
}

.header-right {
  display: flex;
  align-items: center;
  gap: 16px;
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.action-btn {
  width: 40px;
  height: 40px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--action-btn-bg);
  border-radius: 10px;
  cursor: pointer;
  transition: all 0.2s ease;
  color: var(--text-secondary);
}

.action-btn:hover {
  background: var(--action-btn-hover);
  color: var(--text-primary);
}

.action-icon {
  width: 20px;
  height: 20px;
  color: var(--icon-color);
}

.user-menu {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 16px 8px 8px;
  background: var(--action-btn-bg);
  border-radius: 40px;
  cursor: pointer;
  transition: all 0.25s ease;
  border: 1px solid var(--border-light);
}

.user-menu:hover {
  background: var(--action-btn-hover);
}

.header-avatar {
  background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 100%);
  font-weight: 600;
}

.header-username {
  color: var(--text-primary);
  font-size: 14px;
  font-weight: 500;
}

.dropdown-arrow {
  color: var(--text-muted);
  margin-left: 4px;
}

.content-area {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  padding: 0 12px;
  display: flex;
  flex-direction: column;
}
.content-area-full {
  padding: 0;
}

.content-area::-webkit-scrollbar {
  width: 8px;
}

.content-area::-webkit-scrollbar-track {
  background: transparent;
}

.content-area::-webkit-scrollbar-thumb {
  background: var(--scrollbar-thumb);
  border-radius: 4px;
}

.content-area::-webkit-scrollbar-thumb:hover {
  background: var(--text-muted);
}

.route-loading {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
}

.route-loading-spinner {
  width: 32px;
  height: 32px;
  border: 3px solid var(--border-light);
  border-top-color: var(--nav-item-active);
  border-radius: 50%;
  animation: route-spin 0.8s linear infinite;
}

@keyframes route-spin {
  to { transform: rotate(360deg); }
}
</style>

<style>
.theme-dropdown .el-dropdown-menu__item {
  display: flex;
  align-items: center;
  gap: 8px;
}

.theme-dropdown {
  min-width: 160px;
}

.theme-dropdown .el-dropdown-menu__item.active {
  font-weight: 700;
}

.custom-dropdown {
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 8px;
  box-shadow: 0 8px 32px rgba(0, 0, 0, 0.15);
}

.custom-dropdown .el-dropdown-menu__item {
  color: var(--el-text-color-secondary);
  border-radius: 8px;
  padding: 10px 16px;
  display: flex;
  align-items: center;
  gap: 10px;
  transition: all 0.2s ease;
}
</style>