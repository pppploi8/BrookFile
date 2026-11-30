<template>
  <div class="runner" :class="{ 'runner-full': fullscreen, 'runner-embedded': !fullscreen }">
    <div class="runner-toolbar">
      <div class="toolbar-left">
        <el-button :icon="ArrowLeft" @click="goBack">{{ t('aiOpen.runnerBack') }}</el-button>
        <el-button :icon="Refresh" @click="refresh">{{ t('aiOpen.runnerRefresh') }}</el-button>
        <span class="toolbar-title">{{ app?.name }}</span>
      </div>
    </div>

    <div class="runner-body">
      <div v-if="!app" class="runner-state">{{ t('aiOpen.runnerRemoved') }}</div>
      <div v-else-if="app.dirNeeds.length > 0 && app.bindings.length < app.dirNeeds.length" class="runner-state">
        {{ t('aiOpen.runnerDirEmpty') }}
      </div>
      <div v-else-if="app.form === 'tunnel' && !app.channelOnline" class="runner-state">
        {{ t('aiOpen.runnerChannelOffline') }}
      </div>
      <div v-else class="runner-frame">
        <div class="frame-content">
          <div class="demo-title">{{ app.name }}</div>
          <div class="demo-text">{{ app.description }}</div>
          <div class="demo-grid">
            <div class="demo-cell" v-for="n in 6" :key="n">
              <div class="demo-bar" :style="{ width: `${40 + n * 8}%` }"></div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { ArrowLeft, Refresh } from '@element-plus/icons-vue'
import { apps } from '@/mock/aiOpen'

const props = defineProps<{ fullscreen?: boolean }>()
const route = useRoute()
const router = useRouter()
const { t } = useI18n()

const fullscreen = computed(() => props.fullscreen === true)
const app = computed(() => apps.find(a => a.id === route.params.id && a.status === 'active'))

function goBack(): void {
  router.push('/ai-apps')
}

function refresh(): void {
  ElMessage.success(t('aiOpen.runnerRefresh'))
}
</script>

<style scoped>
.runner {
  display: flex;
  flex-direction: column;
  background: var(--el-bg-color);
  overflow: hidden;
}
.runner-full {
  position: fixed;
  inset: 0;
  z-index: 1000;
}
.runner-embedded {
  height: 100%;
}
.runner-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 16px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  flex-shrink: 0;
}
.toolbar-left {
  display: flex;
  align-items: center;
}
.toolbar-right {
  display: flex;
  align-items: center;
}
.toolbar-title {
  font-size: 15px;
  font-weight: 600;
  margin-left: 12px;
}
.runner-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
}
.runner-state {
  margin: auto;
  color: var(--el-text-color-secondary);
  font-size: 14px;
  text-align: center;
}
.runner-frame {
  width: 100%;
  display: flex;
}
.frame-content {
  flex: 1;
  min-width: 0;
  padding: 32px;
}
.demo-title {
  font-size: 24px;
  font-weight: 600;
  margin-bottom: 8px;
}
.demo-text {
  font-size: 14px;
  color: var(--el-text-color-regular);
  margin-bottom: 24px;
}
.demo-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: 12px;
}
.demo-cell {
  height: 72px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  display: flex;
  align-items: center;
  padding: 0 16px;
}
.demo-bar {
  height: 8px;
  border-radius: 4px;
  background: var(--el-color-primary-light-5);
}
</style>
