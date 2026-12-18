<template>
  <div v-if="isMacDock" class="tabbar mac-tabbar" :class="{ 'is-skin-render': isSkinRender }">
    <div class="mac-dock">
      <button
        type="button"
        class="mac-dock-item"
        :class="{ active: isHome }"
        :title="t('launcher.home')"
        :aria-label="t('launcher.home')"
        @click="goHome"
      >
        <span class="mac-dock-icon mac-dock-home-icon">
          <el-icon :size="23"><HomeFilled /></el-icon>
        </span>
        <span class="mac-dock-dot" :class="{ visible: isHome }"></span>
      </button>
      <template v-if="tabsStore.tabs.length">
        <div class="mac-dock-sep"></div>
        <div ref="stripEl" class="mac-dock-apps">
          <div
            v-for="tab in tabsStore.tabs"
            :key="tab.appId"
            class="mac-dock-app-wrap"
            :class="{ active: !isHome && tab.appId === tabsStore.activeId }"
          >
            <button
              type="button"
              class="mac-dock-item"
              :title="tabLabel(tab)"
              :aria-label="tabLabel(tab)"
              @click="selectTab(tab.appId)"
            >
              <span class="mac-dock-icon">
                <AppIcon v-if="tab.kind === 'app' && appOf(tab.appId)" :app="appOf(tab.appId)!" :icon-url="tabCustomIcon(tab)" :size="28" />
                <AppIcon v-else-if="tab.kind === 'builtin' && tabCustomIcon(tab)" :app="{ name: tabLabel(tab) }" :icon-url="tabCustomIcon(tab)" :size="28" />
                <el-icon v-else-if="tab.kind === 'builtin'" class="mac-dock-builtin-icon"><component :is="builtinIcon(tab)" /></el-icon>
              </span>
              <span class="mac-dock-dot visible"></span>
            </button>
            <button
              v-if="!isSkinRender"
              type="button"
              class="mac-dock-close"
              :title="t('launcher.closeTab')"
              :aria-label="t('launcher.closeTab')"
              @click.stop="closeTab(tab.appId)"
            >
              <el-icon><Close /></el-icon>
            </button>
          </div>
        </div>
      </template>
      <div class="mac-dock-sep"></div>
      <div class="mac-dock-tray">
        <slot name="right" />
      </div>
    </div>
  </div>
  <div v-else class="tabbar" :class="{ 'is-skin-render': isSkinRender }">
    <div class="tabbar-left">
      <button class="tab-home" :class="{ active: isHome }" :title="t('launcher.home')" @click="goHome">
        <el-icon :size="18"><HomeFilled /></el-icon>
        <span class="tab-home-label">{{ t('launcher.home') }}</span>
      </button>
      <div v-if="tabsStore.tabs.length" class="tabbar-divider"></div>
      <div ref="stripEl" class="tab-strip">
        <div
          v-for="tab in tabsStore.tabs"
          :key="tab.appId"
          class="tab"
          :class="{ active: !isHome && tab.appId === tabsStore.activeId }"
          @click="selectTab(tab.appId)"
        >
          <AppIcon v-if="tab.kind === 'app' && appOf(tab.appId)" :app="appOf(tab.appId)!" :icon-url="tabCustomIcon(tab)" :size="16" />
          <AppIcon v-else-if="tab.kind === 'builtin' && tabCustomIcon(tab)" :app="{ name: tabLabel(tab) }" :icon-url="tabCustomIcon(tab)" :size="16" />
          <el-icon v-else-if="tab.kind === 'builtin'" class="tab-builtin-icon"><component :is="builtinIcon(tab)" /></el-icon>
          <span class="tab-label" :title="tabLabel(tab)">{{ tabLabel(tab) }}</span>
          <span v-if="!isSkinRender" class="tab-close" :title="t('launcher.closeTab')" @click.stop="closeTab(tab.appId)">
            <el-icon><Close /></el-icon>
          </span>
        </div>
      </div>
    </div>
    <div class="tabbar-right">
      <slot name="right" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Close, Delete, Document, Folder, Grid, HomeFilled, Setting } from '@element-plus/icons-vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import { appsState } from '@/api/ai'
import { useAppTabsStore, type AppTab } from '@/stores/appTabs'
import { useDesktopStore } from '@/stores/desktop'
import { isMobileClient } from '@/utils/viewport'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const tabsStore = useAppTabsStore()
const desktopStore = useDesktopStore()
const stripEl = ref<HTMLElement>()

const isHome = computed(() => route.name === 'HomeLauncher' || route.meta.skinHome === true)
const isSkinRender = computed(() => route.meta.skinRender === true)
const isMacDock = computed(() => desktopStore.appearance === 'mac' && !isMobileClient())

const appOf = (appId: string) => appsState.find(item => item.id === appId)

function tabLabel(tab: AppTab): string {
  if (tab.kind === 'builtin' && tab.titleKey) return t(tab.titleKey)
  return tab.title
}

function tabCustomIcon(tab: AppTab): string | undefined {
  let key = ''
  if (tab.kind === 'app') key = `app:${tab.appId}`
  else if (tab.kind === 'builtin' && tab.builtinKey) key = `sys:${tab.builtinKey}`
  if (!key) return undefined
  return desktopStore.iconFor(key) || undefined
}

function builtinIcon(tab: AppTab) {
  if (tab.builtinKey === 'files') return Document
  if (tab.builtinKey === 'settings') return Setting
  if (tab.builtinKey === 'recycle') return Delete
  if (tab.builtinKey === 'manage') return Setting
  if (tab.builtinKey === 'skin-components') return Grid
  if (tab.builtinKey === 'skin-settings') return Setting
  return Folder
}

const SKIN_PREVIEW_TAB_ROUTES: Record<string, string> = {
  'builtin:skin-components': '/skin-render/desktop/components',
  'builtin:skin-settings': '/skin-render/desktop/settings',
}

function goHome(): void {
  if (isSkinRender.value) {
    if (route.path !== '/skin-render/desktop') router.push({ path: '/skin-render/desktop', query: route.query })
    return
  }
  if (route.name !== 'HomeLauncher') router.push('/home')
}

function selectTab(appId: string): void {
  if (isSkinRender.value) {
    const path = SKIN_PREVIEW_TAB_ROUTES[appId]
    if (!path) return
    tabsStore.activate(appId)
    if (route.path !== path) router.push({ path, query: route.query })
    return
  }
  tabsStore.activate(appId)
  if (route.name !== 'AppWorkspace') router.push('/apps')
}

function closeTab(appId: string): void {
  if (isSkinRender.value) return
  tabsStore.close(appId)
  if (!tabsStore.tabs.length) {
    if (route.name !== 'HomeLauncher') router.push('/home')
    return
  }
  if (route.name !== 'AppWorkspace' && tabsStore.activeId) router.push('/apps')
}

watch(() => tabsStore.activeId, async () => {
  await nextTick()
  const tabEl = stripEl.value?.querySelector('.tab.active, .mac-dock-app-wrap.active') as HTMLElement | null
  tabEl?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
})
</script>

<style scoped>
.tabbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  height: 52px;
  padding: 0 12px;
  border-top: 1px solid var(--taskbar-border, var(--el-border-color-lighter));
  background: var(--taskbar-bg, var(--el-bg-color-page));
  flex-shrink: 0;
  position: relative;
  z-index: 50;
}
.tabbar-left {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1;
  min-width: 0;
  height: 100%;
}
.tabbar-right {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 100%;
  flex-shrink: 0;
}
.tabbar-divider {
  width: 1px;
  height: 22px;
  background: var(--taskbar-border, var(--el-border-color-lighter));
  flex-shrink: 0;
}
.tab-home {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 36px;
  padding: 0 12px;
  border: none;
  border-radius: 8px;
  background: transparent;
  color: var(--el-text-color-regular);
  font-size: 13px;
  cursor: pointer;
  flex-shrink: 0;
  transition: background 0.15s ease, color 0.15s ease;
}
.tab-home:hover {
  background: var(--taskbar-hover, var(--el-fill-color-light));
  color: var(--el-text-color-primary);
}
.tab-home.active {
  background: var(--taskbar-active, var(--el-bg-color));
  color: var(--el-color-primary);
  box-shadow: inset 0 -2px 0 var(--el-color-primary);
}
.tab-strip {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: 1;
  min-width: 0;
  height: 100%;
  overflow-x: auto;
  scrollbar-width: none;
}
.tab-strip::-webkit-scrollbar {
  display: none;
}
.tab {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 36px;
  padding: 0 8px 0 10px;
  border-radius: 8px;
  background: transparent;
  color: var(--el-text-color-regular);
  font-size: 13px;
  cursor: pointer;
  flex-shrink: 0;
  max-width: 220px;
  transition: background 0.15s ease;
}
.tab:hover {
  background: var(--taskbar-hover, var(--el-fill-color-light));
}
.tab.active {
  background: var(--taskbar-active, var(--el-bg-color));
  color: var(--el-color-primary);
  box-shadow: inset 0 -2px 0 var(--el-color-primary);
}
.tab-builtin-icon {
  font-size: 15px;
}
.tab-label {
  max-width: 160px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.tab-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 4px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.tab-close:hover {
  background: var(--taskbar-hover, var(--el-fill-color-dark));
  color: var(--el-text-color-primary);
}
.mac-tabbar {
  height: 76px;
  padding: 0 16px 10px;
  border-top: none;
  background: transparent;
  justify-content: center;
  align-items: flex-end;
  pointer-events: none;
}
.mac-dock {
  display: flex;
  align-items: center;
  gap: 4px;
  max-width: calc(100vw - 32px);
  height: 58px;
  padding: 6px 10px;
  border-radius: 18px;
  border: 1px solid rgba(255, 255, 255, 0.42);
  background: rgba(255, 255, 255, 0.5);
  backdrop-filter: blur(24px) saturate(1.4);
  box-shadow: 0 12px 32px rgba(15, 23, 42, 0.22), inset 0 1px 0 rgba(255, 255, 255, 0.55);
  pointer-events: auto;
  box-sizing: border-box;
}
.home-container.dark .mac-dock {
  border-color: rgba(255, 255, 255, 0.14);
  background: rgba(30, 32, 38, 0.62);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.4), inset 0 1px 0 rgba(255, 255, 255, 0.08);
}
.home-container.ink .mac-dock {
  border: 1px solid #000;
  background: #fff;
  box-shadow: 0 8px 20px rgba(0, 0, 0, 0.14);
}
.mac-dock-sep {
  width: 1px;
  height: 28px;
  margin: 0 4px;
  background: rgba(15, 23, 42, 0.14);
  flex-shrink: 0;
}
.home-container.dark .mac-dock-sep {
  background: rgba(255, 255, 255, 0.16);
}
.home-container.ink .mac-dock-sep {
  background: #000;
}
.mac-dock-apps {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
  padding: 2px 2px 0;
}
.mac-dock-apps::-webkit-scrollbar {
  display: none;
}
.mac-dock-app-wrap {
  position: relative;
  flex-shrink: 0;
}
.mac-dock-item {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: flex-end;
  gap: 3px;
  width: 46px;
  height: 44px;
  padding: 0;
  border: none;
  background: transparent;
  color: var(--el-text-color-regular);
  cursor: pointer;
}
.mac-dock-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 38px;
  height: 38px;
  border-radius: 11px;
  transition: transform 0.16s cubic-bezier(0.2, 0.8, 0.2, 1), background 0.15s ease;
}
.mac-dock-item:hover .mac-dock-icon {
  transform: translateY(-3px) scale(1.12);
}
.mac-dock-app-wrap.active .mac-dock-icon {
  background: rgba(255, 255, 255, 0.4);
  box-shadow: 0 2px 8px rgba(15, 23, 42, 0.14);
}
.home-container.dark .mac-dock-app-wrap.active .mac-dock-icon {
  background: rgba(255, 255, 255, 0.12);
  box-shadow: none;
}
.mac-dock-home-icon {
  background: rgba(255, 255, 255, 0.34);
  color: var(--el-color-primary);
}
.mac-dock-item.active .mac-dock-home-icon {
  background: rgba(255, 255, 255, 0.62);
}
.home-container.dark .mac-dock-home-icon {
  background: rgba(255, 255, 255, 0.1);
  color: #93c5fd;
}
.home-container.dark .mac-dock-item.active .mac-dock-home-icon {
  background: rgba(255, 255, 255, 0.18);
}
.home-container.ink .mac-dock-home-icon {
  background: #f0f0f0;
  color: #000;
}
.mac-dock-builtin-icon {
  font-size: 23px;
}
.mac-dock-dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: transparent;
  transition: background 0.15s ease;
}
.mac-dock-dot.visible {
  background: var(--el-color-primary);
}
.home-container.dark .mac-dock-dot.visible {
  background: #93c5fd;
}
.home-container.ink .mac-dock-dot.visible {
  background: #000;
}
.mac-dock-close {
  position: absolute;
  top: -2px;
  right: 2px;
  z-index: 2;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 15px;
  height: 15px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: rgba(15, 23, 42, 0.65);
  color: #fff;
  opacity: 0;
  cursor: pointer;
  transition: opacity 0.15s ease, background 0.15s ease;
}
.mac-dock-app-wrap:hover .mac-dock-close {
  opacity: 1;
}
.mac-dock-close:hover {
  background: #ef4444;
}
.mac-dock-tray {
  display: flex;
  align-items: center;
  height: 100%;
  flex-shrink: 0;
}
.tabbar.is-skin-render .tabbar-right,
.mac-tabbar.is-skin-render .mac-dock-tray {
  pointer-events: none;
}
</style>