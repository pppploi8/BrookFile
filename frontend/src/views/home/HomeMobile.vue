<template>
  <div class="home-container mobile-layout" data-skin-surface="home" data-skin-platform="mobile" :class="{ dark: themeStore.isDark, ink: themeStore.isInk }">
    <div class="main-content">
      <header
        ref="headerEl"
        class="mobile-header"
        :class="{
          'embedded-runner': isRunnerEmbedded,
          'header-overlay': isRunnerEmbedded && runnerStore.titleOverlay,
          'chrome-hidden': isRunnerEmbedded && runnerStore.titleOverlay && !runnerStore.titleVisible,
        }"
      >
        <div class="mobile-header-content">
          <div class="mobile-left">
            <div class="mobile-action-btn home-button" :title="t('launcher.home')" @click="router.push('/home')">
              <el-icon :size="20"><HomeFilled /></el-icon>
            </div>
            <el-avatar :size="32" class="mobile-avatar" :src="avatarUrl" @click="showUserMenu = true">
              <template v-if="!avatarUrl">
                {{ userStore.user?.username?.charAt(0).toUpperCase() }}
              </template>
            </el-avatar>
          </div>

          <h2 class="mobile-title">{{ isRunnerEmbedded ? runnerTitle : currentCategoryLabel }}</h2>

          <div class="mobile-actions">
            <template v-if="isRunnerEmbedded">
              <div
                v-for="action in visibleRunnerActions"
                :key="action.id"
                class="mobile-action-btn"
                :title="action.label"
                @click="runRunnerAction(action.id)"
              >
                <el-icon :size="20" v-if="actionIcon(action.icon)"><component :is="actionIcon(action.icon)" /></el-icon>
                <el-icon :size="20" v-else><More /></el-icon>
              </div>
              <el-dropdown
                v-if="overflowRunnerActions.length"
                trigger="click"
                placement="bottom-end"
                @command="runRunnerAction"
              >
                <div class="mobile-action-btn" :title="t('home.more')">
                  <el-icon :size="20"><MoreFilled /></el-icon>
                </div>
                <template #dropdown>
                  <el-dropdown-menu class="runner-action-menu">
                    <el-dropdown-item
                      v-for="action in overflowRunnerActions"
                      :key="action.id"
                      :command="action.id"
                    >
                      <el-icon v-if="actionIcon(action.icon)"><component :is="actionIcon(action.icon)" /></el-icon>
                      <el-icon v-else><More /></el-icon>
                      <span>{{ action.label }}</span>
                    </el-dropdown-item>
                  </el-dropdown-menu>
                </template>
              </el-dropdown>
            </template>
            <NotificationBell />
            <el-dropdown trigger="click" @command="handleThemeCommand">
              <div class="mobile-action-btn" :title="t('home.theme')">
                <el-icon :size="20"><component :is="themeIcon" /></el-icon>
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
        </div>
      </header>

      <main class="content-area" :class="{ 'content-area-full': isRunnerEmbedded || route.name === 'AppWorkspace' || route.name === 'AppOpen' }">
        <div v-if="routeLoading || navState.pending" class="route-loading">
          <div class="route-loading-spinner"></div>
        </div>
        <router-view v-else />
      </main>
    </div>

    <el-drawer
      v-model="showUserMenu"
      direction="ltr"
      size="280px"
      :with-header="false"
      :body-style="{ padding: 0 }"
    >
      <div class="mobile-user-drawer">
        <div class="drawer-header">
          <el-avatar :size="56" class="drawer-avatar" :src="avatarUrl">
            <template v-if="!avatarUrl">
              {{ userStore.user?.username?.charAt(0).toUpperCase() }}
            </template>
          </el-avatar>
          <div class="drawer-user-info">
            <div class="drawer-username">{{ userStore.user?.username }}</div>
            <div class="drawer-system">{{ userStore.systemName }}</div>
          </div>
        </div>

        <div class="drawer-menu">
          <div class="drawer-menu-item" @click="handleDrawerCommand('aiManage')">
            <el-icon><MagicStick /></el-icon>
            <span>{{ t('aiOpen.manage') }}</span>
          </div>
          <div class="drawer-menu-item" @click="handleDrawerCommand('profile')">
            <el-icon><UserFilled /></el-icon>
            <span>{{ t('home.profileCenter') }}</span>
          </div>
          <div class="drawer-menu-item" v-if="userStore.user?.is_admin" @click="handleDrawerCommand('accountManagement')">
            <el-icon><User /></el-icon>
            <span>{{ t('home.accountManagement') }}</span>
          </div>
          <div class="drawer-menu-item" v-if="userStore.user?.is_admin" @click="handleDrawerCommand('appAdmin')">
            <el-icon><Grid /></el-icon>
            <span>{{ t('aiOpen.appAdmin') }}</span>
          </div>
          <div class="drawer-menu-item" @click="handleDrawerCommand('skinCenter')">
            <el-icon><Brush /></el-icon>
            <span>{{ t('home.skinCenter') }}</span>
          </div>
          <div class="drawer-menu-item" v-if="userStore.user?.is_admin" @click="handleDrawerCommand('settings')">
            <el-icon><Setting /></el-icon>
            <span>{{ t('home.settings') }}</span>
          </div>
          <div class="drawer-divider"></div>
          <div class="drawer-menu-item lang-item">
            <el-icon><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="18" height="18">
              <circle cx="12" cy="12" r="10"/>
              <path d="M2 12h20M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>
            </svg></el-icon>
            <span>{{ t('home.language') }}</span>
            <div class="lang-options">
              <span :class="{ active: locale === 'zh' }" @click="handleLangCommand('zh')">中文</span>
              <span :class="{ active: locale === 'en' }" @click="handleLangCommand('en')">EN</span>
            </div>
          </div>
          <div class="drawer-divider"></div>
          <div class="drawer-menu-item logout-item" @click="handleDrawerCommand('logout')">
            <el-icon><SwitchButton /></el-icon>
            <span>{{ t('home.logout') }}</span>
          </div>
        </div>
      </div>
    </el-drawer>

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
  SwitchButton,
  Sunny,
  Moon,
  Reading,
  User,
  UserFilled,
  More,
  MoreFilled,
  MagicStick,
  Grid,
  Brush,
  HomeFilled,
  Setting,
} from '@element-plus/icons-vue'
import { logout, fetchAvatar } from '@/api'
import { useUserStore } from '@/stores/user'
import { useThemeStore } from '@/stores/theme'
import type { Theme } from '@/stores/theme'
import { useAppRunnerStore, type RunnerAction } from '@/stores/appRunner'
import { useAppTabsStore } from '@/stores/appTabs'
import NotificationBell from '@/components/ai/NotificationBell.vue'
import AiAppRunner from '@/views/ai/AiAppRunner.vue'
import { listApps, appsState } from '@/api/ai'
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

const showUserMenu = ref(false)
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
const headerEl = ref<HTMLElement>()
const headerWidth = ref(window.innerWidth)
let headerObserver: ResizeObserver | null = null
const isRunnerEmbedded = computed(() => (route.name === 'AppWorkspace' && tabsStore.activeTab?.kind === 'app') || route.name === 'AiDevPreview' || route.name === 'AppOpen')

const RUNNER_REFRESH_ID = '__runner_refresh__'
const EMBED_HEADER_PADDING_X = 20
const EMBED_HEADER_GAP = 16
const EMBED_LEFT_WIDTH = 74
const EMBED_ACTION_SIZE = 34
const EMBED_ACTION_GAP = 6
const EMBED_UTILITY_WIDTH = 68

const runnerHeaderActions = computed<RunnerAction[]>(() => {
  if (!isRunnerEmbedded.value) return []
  return [
    { id: RUNNER_REFRESH_ID, label: t('aiOpen.runnerRefresh'), icon: 'refresh' },
    ...runnerStore.actions,
  ]
})

function actionsRowWidth(count: number, hasMore: boolean): number {
  const actionButtons = count + (hasMore ? 1 : 0)
  const children = actionButtons + 2
  return actionButtons * EMBED_ACTION_SIZE + EMBED_UTILITY_WIDTH + (children - 1) * EMBED_ACTION_GAP
}

const reservedTitleWidth = computed(() => Math.min(64, Math.max(36, headerWidth.value * 0.14)))
const actionsBudget = computed(() => Math.max(
  0,
  headerWidth.value - EMBED_HEADER_PADDING_X - EMBED_HEADER_GAP - EMBED_LEFT_WIDTH - reservedTitleWidth.value,
))

const visibleRunnerActions = computed<RunnerAction[]>(() => {
  const list = runnerHeaderActions.value
  if (!list.length) return []
  if (actionsRowWidth(list.length, false) <= actionsBudget.value) return list
  for (let count = list.length - 1; count >= 0; count--) {
    if (actionsRowWidth(count, true) <= actionsBudget.value) return list.slice(0, count)
  }
  return []
})

const overflowRunnerActions = computed<RunnerAction[]>(() =>
  runnerHeaderActions.value.slice(visibleRunnerActions.value.length),
)

function runRunnerAction(id: string): void {
  if (id === RUNNER_REFRESH_ID) runnerStore.refresh()
  else runnerStore.runAction(id)
}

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
  document.body.classList.remove('mobile-shell')
  if (avatarUrl.value) {
    URL.revokeObjectURL(avatarUrl.value)
  }
  if (routeLoadingTimer) { clearTimeout(routeLoadingTimer); routeLoadingTimer = null }
  if (headerObserver) { headerObserver.disconnect(); headerObserver = null }
  runnerStore.setTitleInset(0)
  beforeGuard()
})

function syncHeaderInset(): void {
  headerWidth.value = headerEl.value?.clientWidth || window.innerWidth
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
  if (route.meta.skinHome === true) return t('launcher.home')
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

const handleDrawerCommand = async (command: string) => {
  showUserMenu.value = false
  await handleCommand(command)
}

const loadAvatar = async () => {
  if (userStore.user?.id) {
    const blob = await fetchAvatar(userStore.user.id)
    userStore.setAvatar(blob)
  }
}

onMounted(() => {
  document.body.classList.add('mobile-shell')
  loadAvatar()
  listApps().catch(() => {})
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
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-primary);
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

.mobile-layout .main-content {
  padding-bottom: 0;
}

.mobile-header {
  flex-shrink: 0;
  background: var(--mobile-header-bg);
  backdrop-filter: blur(12px);
  border-bottom: 1px solid var(--border-light);
  position: sticky;
  top: 0;
  z-index: 10;
  transition: opacity 0.18s ease, visibility 0.18s;
}
.mobile-header.header-overlay {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  z-index: 20;
}
.mobile-header.chrome-hidden {
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
}

.mobile-header-content {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 12px 16px;
  min-height: 56px;
}

.mobile-header.embedded-runner {
  --bell-btn-size: 34px;
  --bell-btn-radius: 9px;
}
.mobile-header.embedded-runner .mobile-header-content {
  gap: 8px;
  padding: 10px;
}
.mobile-header.embedded-runner .mobile-left {
  gap: 8px;
}
.mobile-header.embedded-runner .mobile-actions {
  gap: 6px;
}
.mobile-header.embedded-runner .mobile-action-btn {
  width: 34px;
  height: 34px;
  border-radius: 9px;
}
.mobile-header.embedded-runner .mobile-title {
  padding: 0 4px;
  font-size: 16px;
}

.mobile-left {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
}

.mobile-avatar {
  background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 100%);
  font-weight: 600;
  font-size: 14px;
  cursor: pointer;
  flex-shrink: 0;
}

.mobile-title {
  font-size: 18px;
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
  text-align: center;
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 0 12px;
}

.mobile-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.mobile-action-btn {
  width: 36px;
  height: 36px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--action-btn-bg);
  border-radius: 10px;
  cursor: pointer;
  color: var(--text-secondary);
  transition: all 0.2s ease;
}

.mobile-action-btn:active {
  transform: scale(0.95);
}

.mobile-user-drawer {
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-primary);
}

.drawer-header {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 24px 20px;
  background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 100%);
  margin-bottom: 8px;
}

.drawer-avatar {
  background: rgba(255, 255, 255, 0.2);
  font-weight: 600;
  font-size: 22px;
  border: 2px solid rgba(255, 255, 255, 0.3);
}

.drawer-user-info {
  flex: 1;
}

.drawer-username {
  font-size: 18px;
  font-weight: 600;
  color: #ffffff;
  margin-bottom: 4px;
}

.drawer-system {
  font-size: 13px;
  color: rgba(255, 255, 255, 0.8);
}

.drawer-menu {
  padding: 8px;
}

.drawer-menu-item {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 14px 16px;
  border-radius: 12px;
  color: var(--text-secondary);
  cursor: pointer;
  transition: all 0.2s ease;
}

.drawer-menu-item:hover {
  background: var(--action-btn-bg);
  color: var(--text-primary);
}

.drawer-menu-item:active {
  background: var(--action-btn-hover);
}

.drawer-divider {
  height: 1px;
  background: var(--border-light);
  margin: 8px 16px;
}

.lang-item {
  justify-content: flex-start;
}

.lang-options {
  margin-left: auto;
  display: flex;
  gap: 8px;
}

.lang-options span {
  padding: 4px 12px;
  border-radius: 16px;
  font-size: 13px;
  background: var(--action-btn-bg);
  transition: all 0.2s ease;
}

.lang-options span.active {
  background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 100%);
  color: #ffffff;
}

.logout-item {
  color: #ef4444;
}

.logout-item:hover {
  background: rgba(239, 68, 68, 0.1);
}

.mobile-layout .content-area {
  padding: 0 8px;
}
.mobile-layout .content-area-full {
  padding: 0;
}
</style>

<style>
.el-drawer__body:has(.mobile-user-drawer) { padding: 0 !important; }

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

.runner-action-menu .el-dropdown-menu__item {
  display: flex;
  align-items: center;
  gap: 8px;
}
</style>