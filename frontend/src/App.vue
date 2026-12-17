<template>
  <el-config-provider :locale="elementLocale">
    <div v-if="loading" class="app-loading">
      <span class="app-loading-spinner" aria-hidden="true"></span>
      <p v-if="loadFailed" class="app-loading-text">{{ t('app.loadFailed') }}</p>
    </div>
    <router-view v-else />
  </el-config-provider>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElConfigProvider } from 'element-plus'
import zhCn from 'element-plus/es/locale/lang/zh-cn'
import en from 'element-plus/es/locale/lang/en'
import { useI18n } from 'vue-i18n'
import { getSystemInfo } from '@/api'
import { useUserStore } from '@/stores/user'
import { useThemeStore } from '@/stores/theme'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const userStore = useUserStore()
const themeStore = useThemeStore()
const loading = ref(true)
const loadFailed = ref(false)
let retryTimer: ReturnType<typeof setInterval> | null = null

const elementLocale = computed(() => {
  return locale.value === 'zh' ? zhCn : en
})

watch(() => route.path, (newPath) => {
  const isMainApp = newPath !== '/login' && newPath !== '/init' && newPath !== '/'
  if (isMainApp) {
    themeStore.initTheme()
  } else {
    themeStore.resetToLight()
  }
}, { immediate: true })

function clearRetryTimer() {
  if (retryTimer !== null) {
    clearInterval(retryTimer)
    retryTimer = null
  }
}

async function loadSystemInfo() {
  const info = await getSystemInfo(true)
  userStore.setSystemInfo(info)
  clearRetryTimer()
  loadFailed.value = false

  if (!info.initialized) {
    loading.value = false
    router.push('/init')
  } else if (!info.logged_in) {
    loading.value = false
    if (route.meta.public) {
      return
    }
    router.push('/login')
  } else {
    if (route.path === '/login' || route.path === '/init') {
      await router.push('/')
    }
    themeStore.initTheme()
    loading.value = false
  }
}

onMounted(async () => {
  await router.isReady()
  try {
    await loadSystemInfo()
  } catch {
    loadFailed.value = true
    retryTimer = setInterval(async () => {
      try {
        await loadSystemInfo()
      } catch {
        // continue retrying
      }
    }, 5000)
  }
})

onUnmounted(() => {
  clearRetryTimer()
})
</script>

<style>
.app-loading {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 16px;
  width: 100%;
  height: 100vh;
  height: 100dvh;
  background: var(--el-bg-color-page);
  color: var(--el-text-color-regular);
}

.app-loading-spinner {
  width: 26px;
  height: 26px;
  border: 3px solid var(--el-border-color-lighter);
  border-top-color: var(--el-color-primary);
  border-radius: 50%;
  animation: app-loading-spin 0.8s linear infinite;
}

.app-loading-text {
  margin: 0;
  color: var(--el-text-color-secondary);
  font-size: 14px;
  line-height: 1.5;
}

@keyframes app-loading-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
