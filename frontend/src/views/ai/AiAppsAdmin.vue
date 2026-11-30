<template>
  <div class="admin-page" :class="{ embedded }">
    <div class="admin-toolbar">
      <span class="toolbar-title">{{ t('aiOpen.appAdmin') }}</span>
      <div class="toolbar-actions">
        <input ref="importInput" type="file" accept="application/json" class="hidden-input" @change="importApps" />
        <el-button :icon="Upload" @click="importInput?.click()">{{ t('aiOpen.importApps') }}</el-button>
        <el-button :icon="Download" @click="exportApps()">{{ t('aiOpen.exportApps') }}</el-button>
      </div>
    </div>

    <template v-if="updates.length > 0">
      <div class="section-label">{{ t('aiOpen.updatePending') }} · {{ updates.length }}</div>
      <div class="pending-list">
        <div v-for="update in updates" :key="update.id" class="pending-item">
          <div class="pending-icon" :style="{ background: appOf(update.appId)?.accent || '#64748b' }">
            {{ appOf(update.appId)?.name.charAt(0) }}
          </div>
          <div class="pending-main">
            <div class="pending-title">{{ appOf(update.appId)?.name }}</div>
            <div class="pending-meta">{{ t('aiOpen.source') }}：{{ update.client }} · v{{ update.version }} · {{ update.time }}</div>
            <div class="pending-desc">{{ update.summary }}</div>
          </div>
          <div class="pending-actions">
            <el-button type="primary" @click="acceptUpdate(update)">{{ t('aiOpen.acceptUpdate') }}</el-button>
            <el-button @click="rejectUpdate(update)">{{ t('aiOpen.rejectUpdate') }}</el-button>
          </div>
        </div>
      </div>
    </template>

    <template v-if="pendingApps.length > 0">
      <div class="section-label">{{ t('aiOpen.pending') }} · {{ pendingApps.length }}</div>
      <div class="pending-list">
        <div v-for="app in pendingApps" :key="app.id" class="pending-item">
          <div class="pending-icon" :style="{ background: app.accent }">{{ app.name.charAt(0) }}</div>
          <div class="pending-main">
            <div class="pending-title">{{ app.name }}</div>
            <div class="pending-meta">
              {{ t('aiOpen.source') }}：{{ app.source }} ·
              {{ t('aiOpen.form') }}：{{ formLabel(app.form) }} ·
              {{ t('aiOpen.dirNeeds') }}：{{ app.dirNeeds.length === 0 ? t('aiOpen.dirNone') : t('aiOpen.dirCount', { count: app.dirNeeds.length }) }}
            </div>
            <div class="pending-desc">{{ app.description }}</div>
          </div>
          <div class="pending-actions">
            <el-button type="primary" @click="publish(app)">{{ t('aiOpen.confirmList') }}</el-button>
            <el-button @click="rejectPending(app)">{{ t('aiOpen.reject') }}</el-button>
          </div>
        </div>
      </div>
    </template>

    <div class="section-label">{{ t('aiOpen.active') }} · {{ activeApps.length }}</div>
    <div v-if="activeApps.length === 0" class="empty-text">{{ t('aiOpen.adminEmpty') }}</div>
    <div v-else class="admin-grid">
      <div v-for="app in activeApps" :key="app.id" class="app-card">
        <div class="card-top">
          <div class="card-icon" :style="{ background: app.accent }">{{ app.name.charAt(0) }}</div>
          <div class="card-name">{{ app.name }}</div>
        </div>
        <div class="card-desc">{{ app.description }}</div>
        <div class="card-tags">
          <span class="tag">v{{ app.version }}</span>
          <span class="tag" :class="{ builtin: app.origin === 'builtin' }">
            {{ app.origin === 'builtin' ? t('aiOpen.builtin') : t('aiOpen.custom') }}
          </span>
          <span class="tag">{{ formLabel(app.form) }}</span>
          <span class="tag">{{ app.renderMode === 'fullscreen' ? t('aiOpen.renderFull') : t('aiOpen.renderEmbedded') }}</span>
          <span class="tag">{{ app.dirNeeds.length === 0 ? t('aiOpen.dirNone') : t('aiOpen.dirCount', { count: app.dirNeeds.length }) }}</span>
        </div>
        <div class="card-actions">
          <el-button size="small" @click="exportApps(app)">{{ t('aiOpen.exportApp') }}</el-button>
          <el-button size="small" @click="unpublish(app)">{{ t('aiOpen.unlist') }}</el-button>
          <el-button v-if="app.origin !== 'builtin'" size="small" type="danger" plain @click="remove(app)">{{ t('aiOpen.removeApp') }}</el-button>
        </div>
      </div>
    </div>

    <template v-if="offlineApps.length > 0">
      <div class="section-label">{{ t('aiOpen.offline') }} · {{ offlineApps.length }}</div>
      <div class="admin-grid">
        <div v-for="app in offlineApps" :key="app.id" class="app-card offline">
          <div class="card-top">
            <div class="card-icon" :style="{ background: app.accent }">{{ app.name.charAt(0) }}</div>
            <div class="card-name">{{ app.name }}</div>
          </div>
          <div class="card-actions">
            <el-button size="small" type="primary" @click="publish(app)">{{ t('aiOpen.publishAgain') }}</el-button>
            <el-button v-if="app.origin !== 'builtin'" size="small" type="danger" plain @click="remove(app)">{{ t('aiOpen.removeApp') }}</el-button>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Download, Upload } from '@element-plus/icons-vue'
import { apps, appUpdates, type AiApp, type AppForm, type AppUpdate } from '@/mock/aiOpen'
import { useUserStore } from '@/stores/user'

defineProps<{ embedded?: boolean }>()

const { t } = useI18n()
const router = useRouter()
const userStore = useUserStore()
const appList = ref<AiApp[]>(apps)
const updates = ref<AppUpdate[]>([...appUpdates])
const importInput = ref<HTMLInputElement>()

const pendingApps = computed(() => appList.value.filter(a => a.status === 'pending'))
const activeApps = computed(() => appList.value.filter(a => a.status === 'active'))
const offlineApps = computed(() => appList.value.filter(a => a.status === 'offline'))

onMounted(() => {
  if (!userStore.user?.is_admin) router.replace('/ai-apps')
})

function appOf(id: string): AiApp | undefined {
  return appList.value.find(a => a.id === id)
}

function formLabel(form: AppForm): string {
  return form === 'static' ? t('aiOpen.formStatic') : t('aiOpen.formTunnel')
}

function publish(app: AiApp): void {
  app.status = 'active'
  ElMessage.success(t('aiOpen.confirmList'))
}

async function unpublish(app: AiApp): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.unlistConfirm', { name: app.name }), t('common.confirm'), { type: 'warning' })
    app.status = 'offline'
    ElMessage.success(t('aiOpen.unlist'))
  } catch {
    // 用户取消
  }
}

async function remove(app: AiApp): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.removeConfirm', { name: app.name }), t('common.confirm'), { type: 'warning' })
    const index = appList.value.findIndex(a => a.id === app.id)
    if (index >= 0) appList.value.splice(index, 1)
  } catch {
    // 用户取消
  }
}

function rejectPending(app: AiApp): void {
  const index = appList.value.findIndex(a => a.id === app.id)
  if (index >= 0) appList.value.splice(index, 1)
}

function acceptUpdate(update: AppUpdate): void {
  const app = appOf(update.appId)
  if (app) {
    app.description = update.summary
    app.version = update.version
  }
  updates.value = updates.value.filter(u => u.id !== update.id)
  ElMessage.success(t('aiOpen.acceptUpdate'))
}

function rejectUpdate(update: AppUpdate): void {
  updates.value = updates.value.filter(u => u.id !== update.id)
}

function exportApps(app?: AiApp): void {
  const payload = app ? [app] : appList.value
  const data = new TextEncoder().encode(JSON.stringify(payload, null, 2))
  const url = URL.createObjectURL(new Blob([data], { type: 'application/json' }))
  const a = document.createElement('a')
  a.href = url
  a.download = app ? `${app.name}.json` : 'ai-apps.json'
  a.click()
  URL.revokeObjectURL(url)
}

async function importApps(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  try {
    const parsed: unknown = JSON.parse(await file.text())
    const list = Array.isArray(parsed) ? parsed : [parsed]
    for (const item of list) {
      const app = item as AiApp
      if (!app?.id || !app.name) continue
      appList.value.push({ ...app, status: 'pending', version: app.version || '1.0.0' })
    }
    ElMessage.success(t('aiOpen.importDone'))
  } catch {
    ElMessage.error(t('aiOpen.importFailed'))
  }
  input.value = ''
}
</script>

<style scoped>
.admin-page {
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 20px 24px;
  box-sizing: border-box;
  overflow-y: auto;
}
.admin-page.embedded {
  height: auto;
  padding: 0;
  overflow: visible;
}
.admin-toolbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
}
.toolbar-title {
  font-size: 16px;
  font-weight: 600;
}
.toolbar-actions {
  display: flex;
}
.hidden-input {
  display: none;
}
.section-label {
  font-size: 14px;
  font-weight: 600;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.pending-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.pending-item {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 16px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
}
.pending-icon {
  width: 44px;
  height: 44px;
  border-radius: 10px;
  color: #fff;
  font-size: 20px;
  font-weight: 600;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.pending-main {
  flex: 1;
  min-width: 0;
}
.pending-title {
  font-size: 15px;
  font-weight: 600;
  margin-bottom: 6px;
}
.pending-meta {
  font-size: 12px;
  color: var(--el-text-color-secondary);
  margin-bottom: 4px;
}
.pending-desc {
  font-size: 13px;
  color: var(--el-text-color-regular);
}
.pending-actions {
  display: flex;
}
.admin-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 16px;
}
.app-card {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 16px;
}
.app-card.offline {
  opacity: 0.75;
}
.card-top {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
}
.card-icon {
  width: 40px;
  height: 40px;
  border-radius: 10px;
  color: #fff;
  font-size: 18px;
  font-weight: 600;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.card-name {
  font-size: 15px;
  font-weight: 600;
  flex: 1;
}
.card-desc {
  font-size: 13px;
  color: var(--el-text-color-regular);
  min-height: 36px;
}
.card-tags {
  display: flex;
  gap: 8px;
  margin: 12px 0;
  flex-wrap: wrap;
}
.tag {
  font-size: 12px;
  padding: 2px 8px;
  border-radius: 4px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
}
.tag.builtin {
  color: var(--el-color-primary);
}
.card-actions {
  display: flex;
  flex-wrap: wrap;
  border-top: 1px solid var(--el-border-color-lighter);
  padding-top: 12px;
}
.empty-text {
  font-size: 13px;
  color: var(--el-text-color-secondary);
  padding: 8px 0;
}
</style>
