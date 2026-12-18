<template>
  <div class="dev-runner" :class="{ 'dev-full': fullscreen }">
    <div v-if="fullscreen" class="dev-toolbar">
      <el-button :icon="Close" text @click="close">{{ t('aiOpen.runnerClose') }}</el-button>
      <el-button :icon="Refresh" text @click="refresh">{{ t('aiOpen.runnerRefresh') }}</el-button>
      <span class="dev-toolbar-title" :title="displayTitle">{{ displayTitle }}</span>
    </div>
    <div class="dev-body">
      <iframe
        ref="frameEl"
        :key="frameKey"
        :src="frameSrc"
        class="dev-iframe"
        allow="clipboard-read; clipboard-write; fullscreen"
        @load="onFrameLoad"
      ></iframe>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Close, Refresh } from '@element-plus/icons-vue'
import { listAdminApps } from '@/api/ai'
import { useAppRunnerStore } from '@/stores/appRunner'
import { useThemeStore } from '@/stores/theme'
import { useFrameSkin } from '@/utils/frameSkin'

const props = defineProps<{ fullscreen?: boolean }>()
const route = useRoute()
const router = useRouter()
const { t, locale } = useI18n()
const themeStore = useThemeStore()
const runnerStore = useAppRunnerStore()
const fullscreen = computed(() => props.fullscreen === true)
const frameKey = ref(0)
const frameEl = ref<HTMLIFrameElement>()
const syncFrameSkin = useFrameSkin(frameEl)
const appId = computed(() => String(route.params.id ?? ''))
const appName = ref('')
const themeAtLoad = ref(themeStore.theme)
const displayTitle = computed(() => appName.value || t('aiOpen.apps'))
const frameSrc = computed(() => {
  if (!appId.value) return ''
  const query = new URLSearchParams({ theme: themeAtLoad.value, locale: locale.value })
  return `/api/dev-apps/${encodeURIComponent(appId.value)}/site/?${query.toString()}`
})

function syncTheme(): void {
  const iframe = frameEl.value
  if (iframe?.contentWindow) iframe.contentWindow.postMessage({ type: 'bf:theme', theme: themeStore.theme }, window.location.origin)
}

function onFrameLoad(): void {
  const frameWindow = frameEl.value?.contentWindow as (Window & { BF_APP?: { name?: string } }) | null
  const name = frameWindow?.BF_APP?.name
  if (name && name.trim()) appName.value = name.trim()
  syncFrameSkin()
  syncTheme()
}

async function loadAppName(): Promise<void> {
  const id = appId.value
  appName.value = ''
  if (!id) return
  try {
    const apps = await listAdminApps()
    const item = apps.find(app => app.id === id)
    if (!item) return
    appName.value = item.devName || item.name
    const mode = item.devRenderMode || item.renderMode
    if (!fullscreen.value && mode === 'fullscreen') {
      await router.replace({ name: 'AiDevPreviewFullscreen', params: { id } })
    } else if (fullscreen.value && mode !== 'fullscreen') {
      await router.replace({ name: 'AiDevPreview', params: { id } })
    }
  } catch {
  }
}

watch(appName, (name) => {
  if (!fullscreen.value) runnerStore.setTitle(name)
}, { immediate: true })

watch(() => themeStore.theme, (theme) => {
  const iframe = frameEl.value
  if (iframe?.contentWindow) iframe.contentWindow.postMessage({ type: 'bf:theme', theme }, window.location.origin)
})

watch(appId, loadAppName)

onMounted(() => {
  if (!fullscreen.value) {
    runnerStore.activate({ close, refresh, action: () => {} })
  }
  void loadAppName()
})

onUnmounted(() => {
  if (!fullscreen.value) runnerStore.deactivate()
})

function refresh(): void {
  themeAtLoad.value = themeStore.theme
  frameKey.value += 1
}

function close(): void {
  router.push('/apps/admin')
}
</script>

<style scoped>
.dev-runner {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--el-bg-color);
}
.dev-full {
  position: fixed;
  inset: 0;
  z-index: 1000;
}
.dev-toolbar {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 8px 16px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  flex-shrink: 0;
}
.dev-toolbar-title {
  font-size: 15px;
  font-weight: 600;
  margin-left: 8px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dev-body {
  flex: 1;
  min-height: 0;
}
.dev-iframe {
  width: 100%;
  height: 100%;
  border: 0;
  display: block;
}
</style>
