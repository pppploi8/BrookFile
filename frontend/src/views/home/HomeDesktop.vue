<template>
  <div
    class="home-container"
    data-skin-surface="home"
    data-skin-platform="desktop"
    :class="{
      dark: themeStore.isDark,
      ink: themeStore.isInk,
      'is-home': isHome,
      'skin-render': isSkinRender,
      'has-desktop-bg': isHome && !!desktopStore.backgroundImage,
      'style-mac': desktopStore.appearance === 'mac',
    }"
    :style="homeStyle"
  >
    <div class="main-content">
      <header
        ref="headerEl"
        class="header"
        :class="{
          'header-overlay': isRunnerEmbedded && runnerStore.titleOverlay,
          'chrome-hidden': isRunnerEmbedded && runnerStore.titleOverlay && !runnerStore.titleVisible,
        }"
        v-if="!isHome && (!isRunnerEmbedded || runnerStore.titleOverlay || runnerStore.titleVisible)"
      >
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

        <div class="header-right" v-if="isRunnerEmbedded && runnerStore.actions.length">
          <div class="runner-header-actions">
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
        </div>
      </header>

      <main class="content-area" :class="{ 'content-area-full': isRunnerEmbedded || route.name === 'AppWorkspace' || route.name === 'AppOpen' || route.meta.skinContentFull === true }">
        <div v-if="launcherMounted" v-show="isHome" class="launcher-persist">
          <Launcher />
        </div>
        <div v-if="workspaceMounted" v-show="route.name === 'AppWorkspace'" class="workspace-persist">
          <AppWorkspace />
        </div>
        <template v-if="!isHome && route.name !== 'AppWorkspace'">
          <div v-if="routeLoading || navState.pending" class="route-loading">
            <div class="route-loading-spinner"></div>
          </div>
          <router-view v-else />
        </template>
      </main>
    </div>

    <AppTabBar>
      <template #right>
        <div class="taskbar-tray">
          <NotificationBell />
          <el-dropdown trigger="click" placement="top" @command="handleLangCommand">
            <div class="action-btn lang-btn" :title="t('home.language')">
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

          <el-dropdown trigger="click" placement="top" @command="handleThemeCommand">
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

          <el-dropdown trigger="click" placement="top-end" @command="handleCommand">
            <div class="user-menu">
              <el-avatar :size="28" class="header-avatar" :src="avatarUrl">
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
                <el-dropdown-item command="skinCenter">
                  <el-icon><Brush /></el-icon>
                  <span>{{ t('home.skinCenter') }}</span>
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

          <div class="tray-divider"></div>
          <div class="tray-clock" :title="currentDateTime">
            <span class="tray-time">{{ currentTime }}</span>
            <span class="tray-date">{{ currentDate }}</span>
          </div>
        </div>
      </template>
    </AppTabBar>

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
  Brush,
  Refresh,
} from '@element-plus/icons-vue'
import { logout, fetchAvatar } from '@/api'
import { useUserStore } from '@/stores/user'
import { useThemeStore } from '@/stores/theme'
import type { Theme } from '@/stores/theme'
import { useDesktopStore } from '@/stores/desktop'
import { useAppRunnerStore } from '@/stores/appRunner'
import { useAppTabsStore, builtinTabByPath } from '@/stores/appTabs'
import BrandLogo from '@/components/BrandLogo.vue'
import AppTabBar from '@/components/AppTabBar.vue'
import NotificationBell from '@/components/ai/NotificationBell.vue'
import AiAppRunner from '@/views/ai/AiAppRunner.vue'
import AppWorkspace from '@/views/ai/AppWorkspace.vue'
import Launcher from '@/views/Launcher.vue'
import { appsState } from '@/api/ai'
import { appDisplayName } from '@/utils/appI18n'
import { navState } from '@/utils/navState'
import { getChromeActionIcon } from '@/utils/chromeActions'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const userStore = useUserStore()
const themeStore = useThemeStore()
const desktopStore = useDesktopStore()
const runnerStore = useAppRunnerStore()
const tabsStore = useAppTabsStore()
const actionIcon = getChromeActionIcon
const isHome = computed(() => route.name === 'HomeLauncher' || route.meta.skinHome === true)
const isSkinRender = computed(() => route.meta.skinRender === true)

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
const launcherMounted = ref(isHome.value)
const workspaceMounted = ref(route.name === 'AppWorkspace')

watch(() => route.name, (name) => {
  if (name === 'HomeLauncher' || route.meta.skinHome === true) launcherMounted.value = true
  if (name === 'AppWorkspace') workspaceMounted.value = true
})

const now = ref(new Date())
let clockTimer: ReturnType<typeof setInterval> | null = null
const pad2 = (value: number) => String(value).padStart(2, '0')
const currentTime = computed(() => `${pad2(now.value.getHours())}:${pad2(now.value.getMinutes())}`)
const currentDate = computed(() => `${now.value.getFullYear()}/${now.value.getMonth() + 1}/${now.value.getDate()}`)
const currentDateTime = computed(() => now.value.toLocaleString(locale.value === 'en' ? 'en-US' : 'zh-CN'))
const homeStyle = computed(() => {
  if (!isHome.value || !desktopStore.backgroundImage) return undefined
  return { backgroundImage: `url(${desktopStore.backgroundImage})` }
})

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
const headerEl = ref<HTMLElement>()
let headerObserver: ResizeObserver | null = null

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
  if (clockTimer) { clearInterval(clockTimer); clockTimer = null }
  if (headerObserver) { headerObserver.disconnect(); headerObserver = null }
  runnerStore.setTitleInset(0)
  beforeGuard()
})

const isRunnerEmbedded = computed(() => (route.name === 'AppWorkspace' && tabsStore.activeTab?.kind === 'app') || route.name === 'AiDevPreview')

function syncHeaderInset(): void {
  if (isRunnerEmbedded.value && runnerStore.titleOverlay && headerEl.value) {
    runnerStore.setTitleInset(headerEl.value.offsetHeight)
  } else {
    runnerStore.setTitleInset(0)
  }
}
watch(headerEl, (el, old) => {
  if (old) headerObserver?.unobserve(old)
  if (el) {
    headerObserver ??= new ResizeObserver(syncHeaderInset)
    headerObserver.observe(el)
  }
  void nextTick(syncHeaderInset)
})
watch(() => runnerStore.titleOverlay, () => void nextTick(syncHeaderInset))
watch(isRunnerEmbedded, () => void nextTick(syncHeaderInset))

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
  const pageTitle = route.meta.skinPageTitle
  if (typeof pageTitle === 'string' && pageTitle) return t(pageTitle)
  if (isHome.value) return t('launcher.home')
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
  if (currentPath === '/skins') {
    return t('home.skinCenter')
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
  } else if (command === 'skinCenter') {
    router.push('/skins')
  }
}

const loadAvatar = async () => {
  if (userStore.user?.id) {
    const blob = await fetchAvatar(userStore.user.id)
    userStore.setAvatar(blob)
  }
}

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
  clockTimer = setInterval(() => {
    now.value = new Date()
  }, 1000)
  loadAvatar()
  void desktopStore.loadBackground()
  void desktopStore.loadSettings()
  void desktopStore.loadIcons()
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
  --desktop-bg: radial-gradient(circle at 18% 18%, #e6f1ff 0%, transparent 42%), linear-gradient(135deg, #a9c4e2 0%, #d0e0f0 100%);
  --taskbar-bg: #f2f4f7;
  --taskbar-border: rgba(0, 0, 0, 0.08);
  --taskbar-hover: rgba(0, 0, 0, 0.06);
  --taskbar-active: #ffffff;
  --cell-hover-bg: color-mix(in srgb, var(--el-color-primary) 14%, transparent);
  --cell-hover-ring: color-mix(in srgb, var(--el-color-primary) 35%, transparent);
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
  --desktop-bg: radial-gradient(circle at 18% 18%, #334963 0%, transparent 45%), linear-gradient(135deg, #243449 0%, #1a2738 100%);
  --taskbar-bg: #171a20;
  --taskbar-border: rgba(255, 255, 255, 0.08);
  --taskbar-hover: rgba(255, 255, 255, 0.08);
  --taskbar-active: #262b34;
  --cell-hover-bg: color-mix(in srgb, #93c5fd 24%, transparent);
  --cell-hover-ring: color-mix(in srgb, #93c5fd 45%, transparent);
}

.home-container.ink {
  --desktop-bg: #ffffff;
  --taskbar-bg: #ffffff;
  --taskbar-border: #000000;
  --taskbar-hover: #f0f0f0;
  --taskbar-active: #ffffff;
  --cell-hover-bg: #e6e6e6;
  --cell-hover-ring: transparent;
}

.home-container {
  display: flex;
  flex-direction: column;
  width: 100vw;
  height: 100vh;
  height: 100dvh;
  overflow: hidden;
  background: var(--bg-primary);
}

.home-container.is-home {
  background: var(--desktop-bg);
  background-size: cover;
  background-position: center;
  background-repeat: no-repeat;
}

.main-content {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-primary);
}

.home-container.is-home .main-content {
  background: transparent;
}

.header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 20px;
  background: var(--header-bg);
  backdrop-filter: blur(12px);
  border-bottom: 1px solid var(--border-light);
  position: sticky;
  top: 0;
  z-index: 10;
  transition: opacity 0.18s ease, visibility 0.18s;
}
.header-overlay {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  z-index: 20;
}
.header.chrome-hidden {
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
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

.action-btn {
  width: 32px;
  height: 32px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  border-radius: 8px;
  cursor: pointer;
  transition: background 0.15s ease, color 0.15s ease;
  color: var(--text-secondary);
}

.action-btn:hover {
  background: var(--taskbar-hover);
  color: var(--text-primary);
}

.action-icon {
  width: 18px;
  height: 18px;
  color: var(--icon-color);
}

.user-menu {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 34px;
  padding: 0 8px 0 2px;
  background: transparent;
  border-radius: 18px;
  cursor: pointer;
  transition: background 0.15s ease;
  border: 1px solid transparent;
}

.user-menu:hover {
  background: var(--taskbar-hover);
}

.header-avatar {
  background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 100%);
  font-weight: 600;
  font-size: 12px;
}

.header-username {
  color: var(--text-primary);
  font-size: 13px;
  font-weight: 500;
  max-width: 110px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dropdown-arrow {
  color: var(--text-muted);
  font-size: 12px;
}

.taskbar-tray {
  --action-btn-bg: transparent;
  --action-btn-hover: var(--taskbar-hover);
  --bell-btn-size: 32px;
  --bell-btn-radius: 8px;
  --bell-btn-bg: transparent;
  --bell-panel-top: auto;
  --bell-panel-bottom: 58px;
  display: flex;
  align-items: center;
  gap: 4px;
  height: 100%;
}

.home-container.style-mac .taskbar-tray {
  --bell-panel-bottom: 76px;
  height: 44px;
  gap: 2px;
}
.home-container.style-mac .taskbar-tray .header-username,
.home-container.style-mac .taskbar-tray .dropdown-arrow {
  display: none;
}
.home-container.style-mac .taskbar-tray .user-menu {
  height: 32px;
  padding: 0 2px;
}
.home-container.style-mac .taskbar-tray .tray-divider {
  height: 22px;
  margin: 0 4px;
}
.home-container.style-mac .taskbar-tray .tray-clock {
  height: 40px;
  min-width: 58px;
  padding: 0 4px;
}
.home-container.style-mac .taskbar-tray .tray-date {
  font-size: 10px;
}

.tray-divider {
  width: 1px;
  height: 24px;
  margin: 0 6px;
  background: var(--taskbar-border);
}

.tray-clock {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  justify-content: center;
  min-width: 70px;
  height: 100%;
  padding: 0 4px;
  color: var(--text-primary);
  line-height: 1.25;
  font-variant-numeric: tabular-nums;
  user-select: none;
}

.tray-time {
  font-size: 13px;
  font-weight: 600;
}

.tray-date {
  font-size: 11px;
  color: var(--text-secondary);
}

.content-area {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  padding: 0 12px;
  display: flex;
  flex-direction: column;
}
.launcher-persist {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
}
.launcher-persist > :deep(.launcher) {
  flex: 1;
  min-height: 0;
}
.workspace-persist {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
}
.workspace-persist > :deep(.workspace) {
  flex: 1;
  min-height: 0;
}
.home-container.is-home .content-area {
  padding: 0;
  background: transparent;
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

.home-container.skin-render .header,
.home-container.skin-render .launcher-persist,
.home-container.skin-render .taskbar-tray {
  pointer-events: none;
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