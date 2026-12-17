<template>
  <div class="tabbar">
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
          <span class="tab-close" :title="t('launcher.closeTab')" @click.stop="closeTab(tab.appId)">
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
import { Close, Delete, Document, Folder, HomeFilled, Setting } from '@element-plus/icons-vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import { appsState } from '@/api/ai'
import { useAppTabsStore, type AppTab } from '@/stores/appTabs'
import { useDesktopStore } from '@/stores/desktop'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const tabsStore = useAppTabsStore()
const desktopStore = useDesktopStore()
const stripEl = ref<HTMLElement>()

const isHome = computed(() => route.name === 'HomeLauncher')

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
  return Folder
}

function goHome(): void {
  if (route.name !== 'HomeLauncher') router.push('/home')
}

function selectTab(appId: string): void {
  tabsStore.activate(appId)
  if (route.name !== 'AppWorkspace') router.push('/apps')
}

function closeTab(appId: string): void {
  tabsStore.close(appId)
  if (!tabsStore.tabs.length) {
    if (route.name !== 'HomeLauncher') router.push('/home')
    return
  }
  if (route.name !== 'AppWorkspace' && tabsStore.activeId) router.push('/apps')
}

watch(() => tabsStore.activeId, async () => {
  await nextTick()
  const tabEl = stripEl.value?.querySelector('.tab.active') as HTMLElement | null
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
</style>