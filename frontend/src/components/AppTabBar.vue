<template>
  <div class="tabbar">
    <button class="tab-home" :class="{ active: isHome }" :title="t('launcher.home')" @click="goHome">
      <el-icon><HomeFilled /></el-icon>
      <span class="tab-home-label">{{ t('launcher.home') }}</span>
    </button>
    <div ref="stripEl" class="tab-strip">
      <div
        v-for="tab in tabsStore.tabs"
        :key="tab.appId"
        class="tab"
        :class="{ active: !isHome && tab.appId === tabsStore.activeId }"
        @click="selectTab(tab.appId)"
      >
        <AppIcon v-if="tab.kind === 'app' && appOf(tab.appId)" :app="appOf(tab.appId)!" :size="16" />
        <el-icon v-else-if="tab.kind === 'builtin'" class="tab-builtin-icon"><component :is="builtinIcon(tab)" /></el-icon>
        <span class="tab-label" :title="tabLabel(tab)">{{ tabLabel(tab) }}</span>
        <span class="tab-close" :title="t('launcher.closeTab')" @click.stop="closeTab(tab.appId)">
          <el-icon><Close /></el-icon>
        </span>
      </div>
    </div>
    <div v-if="tabsStore.tabs.length" class="tabbar-tools">
      <button class="tab-tool" :title="t('launcher.closeAll')" @click="closeAll">
        <el-icon><CircleClose /></el-icon>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { CircleClose, Close, Delete, Folder, Grid, HomeFilled, Setting } from '@element-plus/icons-vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import { appsState } from '@/api/ai'
import { useAppTabsStore, type AppTab } from '@/stores/appTabs'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const tabsStore = useAppTabsStore()
const stripEl = ref<HTMLElement>()

const isHome = computed(() => route.name === 'HomeLauncher')

const appOf = (appId: string) => appsState.find(item => item.id === appId)

function tabLabel(tab: AppTab): string {
  if (tab.kind === 'builtin' && tab.titleKey) return t(tab.titleKey)
  return tab.title
}

function builtinIcon(tab: AppTab) {
  if (tab.builtinKey === 'settings') return Setting
  if (tab.builtinKey === 'recycle') return Delete
  if (tab.builtinKey === 'manage') return Grid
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

function closeAll(): void {
  tabsStore.reset()
  if (route.name !== 'HomeLauncher') router.push('/home')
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
  gap: 4px;
  padding: 4px 8px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color-page);
  flex-shrink: 0;
}
.tab-home {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 30px;
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: 8px;
  background: transparent;
  color: var(--el-text-color-regular);
  font-size: 13px;
  cursor: pointer;
  flex-shrink: 0;
}
.tab-home:hover {
  background: var(--el-fill-color-light);
  color: var(--el-color-primary);
}
.tab-home.active {
  background: var(--el-bg-color);
  border-color: var(--el-border-color-lighter);
  color: var(--el-color-primary);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.04);
}
.tab-strip {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: 1;
  min-width: 0;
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
  height: 30px;
  padding: 0 6px 0 10px;
  border-radius: 8px;
  background: transparent;
  color: var(--el-text-color-regular);
  font-size: 13px;
  cursor: pointer;
  flex-shrink: 0;
  max-width: 220px;
  border: 1px solid transparent;
}
.tab:hover {
  background: var(--el-fill-color-light);
}
.tab.active {
  background: var(--el-bg-color);
  border-color: var(--el-border-color-lighter);
  color: var(--el-color-primary);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.04);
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
  width: 18px;
  height: 18px;
  border-radius: 4px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.tab-close:hover {
  background: var(--el-fill-color-dark);
  color: var(--el-text-color-primary);
}
.tabbar-tools {
  display: flex;
  align-items: center;
  flex-shrink: 0;
}
.tab-tool {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--el-text-color-secondary);
  cursor: pointer;
}
.tab-tool:hover {
  background: var(--el-fill-color-light);
  color: var(--el-color-primary);
}
</style>