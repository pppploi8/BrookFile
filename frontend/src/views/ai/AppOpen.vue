<template>
  <AppSingle v-if="mobile" :key="appId" />
  <div v-else class="app-open"></div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import AppSingle from '@/views/ai/AppSingle.vue'
import { appsState, listApps } from '@/api/ai'
import { useAppTabsStore } from '@/stores/appTabs'
import { useAppRunnerStore } from '@/stores/appRunner'
import { isMobileClient } from '@/utils/viewport'

const route = useRoute()
const router = useRouter()
const tabsStore = useAppTabsStore()
const runnerStore = useAppRunnerStore()

const appId = computed(() => String(route.params.id || ''))
const mobile = ref(isMobileClient())

onMounted(async () => {
  const id = appId.value
  if (!id) {
    await router.replace('/apps/manage')
    return
  }
  if (!appsState.length) {
    try {
      await listApps()
    } catch {}
  }
  if (mobile.value) return
  const app = appsState.find(item => item.id === id)
  if (!app) {
    await router.replace('/apps/manage')
    return
  }
  if (app.renderMode === 'fullscreen') {
    runnerStore.openFullscreen(app.id)
    await router.replace('/home')
    return
  }
  tabsStore.open(app.id, app.name)
  await router.replace('/apps')
})
</script>

<style scoped>
.app-open {
  display: flex;
  flex: 1;
  min-height: 0;
}
</style>