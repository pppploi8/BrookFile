<template>
  <div class="workspace">
    <div class="panes">
      <div
        v-for="tab in tabsStore.tabs"
        :key="`pane-${tab.appId}`"
        class="pane"
        v-show="tab.appId === tabsStore.activeId"
      >
        <component
          :is="builtinViews[tab.builtinKey || '']"
          v-if="tab.kind === 'builtin' && builtinViews[tab.builtinKey || '']"
        />
        <AiAppRunner
          v-else
          :app-id="tab.appId"
          tab-mode
          :hidden="tab.appId !== tabsStore.activeId"
          @close="closeTab(tab.appId)"
        />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { defineAsyncComponent, onMounted, watch, type Component } from 'vue'
import { useRouter } from 'vue-router'
import AiAppRunner from '@/views/ai/AiAppRunner.vue'
import { appsState, listApps } from '@/api/ai'
import { useAppTabsStore } from '@/stores/appTabs'
import { useAppRunnerStore } from '@/stores/appRunner'
import { isMobileClient } from '@/utils/viewport'

const router = useRouter()
const tabsStore = useAppTabsStore()
const runnerStore = useAppRunnerStore()

const builtinViews: Record<string, Component> = {
  files: defineAsyncComponent(() => import('@/views/categories/Files.vue')),
  manage: defineAsyncComponent(() => import('@/views/ai/AiApps.vue')),
  settings: defineAsyncComponent(() => import('@/views/Settings.vue')),
  recycle: defineAsyncComponent(() => import('@/views/categories/RecycleBin.vue')),
}

function closeTab(appId: string): void {
  tabsStore.close(appId)
  if (!tabsStore.tabs.length) router.replace('/home')
}

watch(() => tabsStore.activeId, (id) => {
  if (!id) {
    runnerStore.deactivate()
    return
  }
  const tab = tabsStore.tabs.find(item => item.appId === id)
  const app = appsState.find(item => item.id === id)
  if (tab && tab.kind === 'app' && !tab.title && app) tab.title = app.name
}, { immediate: true })

watch(() => runnerStore.title, (title) => {
  if (tabsStore.activeId && title) tabsStore.setTitle(tabsStore.activeId, title)
})

onMounted(() => {
  if (!appsState.length) listApps().catch(() => {})
  if (isMobileClient()) {
    if (tabsStore.activeId) router.replace(`/apps/${tabsStore.activeId}`)
    else router.replace('/home')
    return
  }
  if (!tabsStore.tabs.length) router.replace('/home')
})
</script>

<style scoped>
.workspace {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  height: 100%;
  background: var(--el-bg-color);
}
.panes {
  position: relative;
  flex: 1;
  min-height: 0;
  background: var(--el-bg-color);
}
.pane {
  position: absolute;
  inset: 0;
  display: flex;
  overflow: hidden;
  background: var(--el-bg-color);
}
</style>