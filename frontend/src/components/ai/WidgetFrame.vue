<template>
  <div class="widget-frame">
    <template v-if="widget">
      <iframe
        ref="frameRef"
        :key="frameKey"
        class="widget-iframe"
        :class="{ visible: loaded }"
        :src="frameSrc"
        :title="title"
        sandbox="allow-scripts allow-same-origin"
        allowtransparency="true"
        @load="onLoad"
      ></iframe>
      <div v-if="!loaded" class="widget-state">{{ t('launcher.widgetLoading') }}</div>
    </template>
    <div v-else class="widget-state unavailable">{{ t('launcher.widgetUnavailable') }}</div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { LauncherWidget } from '@/api/ai'
import { useThemeStore } from '@/stores/theme'
import { registerWidgetSource, unregisterWidgetSource } from '@/utils/widgetBridge'
import { useFrameSkin } from '@/utils/frameSkin'

const props = defineProps<{
  widget?: LauncherWidget
  title: string
  refreshKey?: number
}>()

const { t, locale } = useI18n()
const themeStore = useThemeStore()
const frameRef = ref<HTMLIFrameElement | null>(null)
const syncFrameSkin = useFrameSkin(frameRef)
let frameWindow: Window | null = null
const loaded = ref(false)

const frameSrc = computed(() => {
  if (!props.widget) return ''
  const separator = props.widget.entryUrl.includes('?') ? '&' : '?'
  return `${props.widget.entryUrl}${separator}lang=${encodeURIComponent(String(locale.value))}&theme=${encodeURIComponent(themeStore.theme)}`
})
const frameKey = computed(() => `${frameSrc.value}|${props.refreshKey || 0}`)

watch(frameKey, () => {
  loaded.value = false
})

function bindFrameWindow(): void {
  const next = frameRef.value?.contentWindow || null
  if (next === frameWindow) return
  if (frameWindow) unregisterWidgetSource(frameWindow)
  frameWindow = next
  if (frameWindow) registerWidgetSource(frameWindow)
}

function onLoad(): void {
  bindFrameWindow()
  syncFrameSkin()
  loaded.value = true
}

watch(frameRef, bindFrameWindow)

function requestRefresh(): void {
  frameRef.value?.contentWindow?.postMessage({ type: 'bf-widget-refresh' }, window.location.origin)
}

function onVisibilityChange(): void {
  if (document.visibilityState === 'visible') requestRefresh()
}

let blurredFromFrame = false

function onWindowBlur(): void {
  blurredFromFrame = document.activeElement instanceof HTMLIFrameElement
}

function onWindowFocus(): void {
  if (blurredFromFrame) {
    blurredFromFrame = false
    return
  }
  requestRefresh()
}

onMounted(() => {
  bindFrameWindow()
  window.addEventListener('focus', onWindowFocus)
  window.addEventListener('blur', onWindowBlur)
  document.addEventListener('visibilitychange', onVisibilityChange)
})

onBeforeUnmount(() => {
  if (frameWindow) {
    unregisterWidgetSource(frameWindow)
    frameWindow = null
  }
  window.removeEventListener('focus', onWindowFocus)
  window.removeEventListener('blur', onWindowBlur)
  document.removeEventListener('visibilitychange', onVisibilityChange)
})
</script>

<style scoped>
.widget-frame {
  position: relative;
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background: var(--widget-bg, var(--el-bg-color-overlay, #ffffff));
}
.widget-iframe {
  display: block;
  width: 100%;
  height: 100%;
  border: 0;
  opacity: 0;
  background: transparent;
  transition: opacity 0.15s ease;
}
.widget-iframe.visible {
  opacity: 1;
}
.widget-state {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 10px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.4;
  text-align: center;
  background: var(--el-bg-color-overlay);
}
.widget-state.unavailable {
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
}
</style>