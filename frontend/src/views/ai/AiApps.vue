<template>
  <div class="apps-page">
    <div v-if="items.length === 0" class="apps-empty">
      <el-empty :description="t('aiOpen.appsEmpty')">
        <el-button type="primary" @click="router.push('/ai/guide')">{{ t('aiOpen.guide') }}</el-button>
      </el-empty>
    </div>
    <div v-else class="apps-grid">
      <div
        v-for="(item, index) in items"
        :key="item.app.id"
        class="app-card"
        :class="{
          off: !item.pref.enabled,
          dragging: dragIndex === index,
          'drop-target': dragIndex !== null && dragIndex !== index && overIndex === index,
        }"
        @click="openApp(item)"
        @dragover="onDragOver(index, $event)"
        @dragleave="onDragLeave(index)"
        @drop.prevent="onDrop(index)"
      >
        <div class="card-top">
          <div class="card-icon" :style="{ background: item.app.accent }">{{ item.app.name.charAt(0) }}</div>
          <div class="card-name">{{ item.app.name }}</div>
          <span
            class="drag-handle"
            draggable="true"
            :title="t('aiOpen.dragSort')"
            @click.stop
            @dragstart.stop="onDragStart(index, $event)"
            @dragend.stop="onDragEnd"
          >
            <el-icon><Rank /></el-icon>
          </span>
          <el-switch v-model="item.pref.enabled" size="small" @click.stop />
        </div>
        <div class="card-desc">{{ item.app.description }}</div>
        <div class="card-tags">
          <span class="tag" :class="{ builtin: item.app.origin === 'builtin' }">
            {{ item.app.origin === 'builtin' ? t('aiOpen.builtin') : t('aiOpen.custom') }}
          </span>
          <span class="tag">{{ formLabel(item.app.form) }}</span>
          <span class="tag">{{ item.app.renderMode === 'fullscreen' ? t('aiOpen.renderFull') : t('aiOpen.renderEmbedded') }}</span>
          <span v-if="item.app.form === 'tunnel'" class="tag" :class="item.app.channelOnline ? 'online' : 'offline'">
            {{ item.app.channelOnline ? t('aiOpen.channelOnline') : t('aiOpen.channelOffline') }}
          </span>
          <span class="tag" :class="dirClass(item.app)">{{ dirLabel(item.app) }}</span>
        </div>
        <div class="card-foot">
          <el-button text size="small" @click.stop="openLogs(item.app)">
            <span v-if="lastLevel(item.app)" class="log-dot" :class="lastLevel(item.app)"></span>
            {{ logLabel(item.app) }}
          </el-button>
          <el-button v-if="item.app.dirNeeds.length > 0" text size="small" @click.stop="openDrawer(item.app)">
            {{ t('aiOpen.setDataDir') }}
          </el-button>
        </div>
      </div>
    </div>

    <el-drawer v-model="drawerVisible" :title="t('aiOpen.setDataDir')" size="440px">
      <AppDataBindingDrawer
        v-if="drawerApp"
        ref="bindingRef"
        :app="drawerApp"
        @saved="onBindingsSaved"
        @can-save-change="canSave = $event"
      />
      <template #footer>
        <div class="drawer-footer">
          <el-button @click="drawerVisible = false">{{ t('common.cancel') }}</el-button>
          <el-button type="primary" :disabled="!canSave" @click="saveBindings">{{ t('common.submit') }}</el-button>
        </div>
      </template>
    </el-drawer>

    <AppLogsDrawer v-model="logsVisible" :app="logsApp" />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { Rank } from '@element-plus/icons-vue'
import { apps, userAppPrefs, type AiApp, type AppForm, type UserAppPref } from '@/mock/aiOpen'
import { lastLogOf, type LogLevel } from '@/mock/aiLogs'
import AppDataBindingDrawer from '@/components/ai/AppDataBindingDrawer.vue'
import AppLogsDrawer from '@/components/ai/AppLogsDrawer.vue'

const { t } = useI18n()
const router = useRouter()
const appList = ref<AiApp[]>(apps)
const prefs = ref<UserAppPref[]>(userAppPrefs)
const drawerVisible = ref(false)
const drawerApp = ref<AiApp | null>(null)
const bindingRef = ref<{ save: () => void } | null>(null)
const canSave = ref(false)
const logsVisible = ref(false)
const logsApp = ref<AiApp | null>(null)
const dragIndex = ref<number | null>(null)
const overIndex = ref<number | null>(null)

const items = computed(() => appList.value
  .filter(a => a.status === 'active')
  .map(app => ({
    app,
    pref: prefs.value.find(p => p.appId === app.id) ?? { appId: app.id, enabled: true, order: 999 },
  }))
  .sort((a, b) => a.pref.order - b.pref.order))

onMounted(() => {
  for (const app of appList.value) {
    if (app.status === 'active' && !prefs.value.some(p => p.appId === app.id)) {
      prefs.value.push({ appId: app.id, enabled: true, order: prefs.value.length })
    }
  }
})

function formLabel(form: AppForm): string {
  return form === 'static' ? t('aiOpen.formStatic') : t('aiOpen.formTunnel')
}

function dirLabel(app: AiApp): string {
  if (app.dirNeeds.length === 0) return t('aiOpen.dirNone')
  return app.bindings.length === app.dirNeeds.length ? t('aiOpen.dirSet') : t('aiOpen.dirPending')
}

function dirClass(app: AiApp): string {
  if (app.dirNeeds.length === 0) return ''
  return app.bindings.length === app.dirNeeds.length ? 'online' : 'warn'
}

function lastLevel(app: AiApp): LogLevel | '' {
  return lastLogOf(app.name)?.level ?? ''
}

function logLabel(app: AiApp): string {
  const level = lastLevel(app)
  if (!level) return t('aiOpen.logs')
  const map: Record<LogLevel, string> = {
    info: t('aiOpen.logsLevelInfo'),
    warn: t('aiOpen.logsLevelWarn'),
    error: t('aiOpen.logsLevelError'),
  }
  return `${t('aiOpen.logs')} · ${map[level]}`
}

function onDragStart(index: number, e: DragEvent): void {
  dragIndex.value = index
  if (e.dataTransfer) {
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', String(index))
  }
}

function onDragOver(index: number, e: DragEvent): void {
  if (dragIndex.value === null) return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  overIndex.value = index
}

function onDragLeave(index: number): void {
  if (overIndex.value === index) overIndex.value = null
}

function onDrop(index: number): void {
  if (dragIndex.value !== null) reorder(dragIndex.value, index)
  onDragEnd()
}

function onDragEnd(): void {
  dragIndex.value = null
  overIndex.value = null
}

function reorder(from: number, to: number): void {
  const ordered = items.value.map(i => i.pref)
  if (from === to || from < 0 || to < 0 || from >= ordered.length || to >= ordered.length) return
  const [moved] = ordered.splice(from, 1)
  if (!moved) return
  ordered.splice(to, 0, moved)
  ordered.forEach((pref, i) => { pref.order = i })
}

function openLogs(app: AiApp): void {
  logsApp.value = app
  logsVisible.value = true
}

function openDrawer(app: AiApp): void {
  drawerApp.value = app
  drawerVisible.value = true
}

function openApp(item: { app: AiApp; pref: UserAppPref }): void {
  if (!item.pref.enabled) {
    ElMessage.warning(t('aiOpen.enableFirst'))
    return
  }
  if (item.app.dirNeeds.length > 0 && item.app.bindings.length < item.app.dirNeeds.length) {
    openDrawer(item.app)
    return
  }
  if (item.app.form === 'tunnel' && !item.app.channelOnline) {
    ElMessage.warning(t('aiOpen.runnerChannelOffline'))
  }
  router.push(item.app.renderMode === 'fullscreen' ? `/ai/app/${item.app.id}` : `/ai-apps/${item.app.id}`)
}

function saveBindings(): void {
  bindingRef.value?.save()
}

function onBindingsSaved(bindings: AiApp['bindings']): void {
  if (drawerApp.value) drawerApp.value.bindings = bindings
  drawerVisible.value = false
  ElMessage.success(t('common.submit'))
}
</script>

<style scoped>
.apps-page {
  height: 100%;
  padding: 20px 24px;
  box-sizing: border-box;
  overflow-y: auto;
}
.apps-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 16px;
}
.app-card {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 16px;
  cursor: pointer;
  transition: box-shadow 0.2s ease, opacity 0.2s ease, border-color 0.2s ease;
}
.app-card:hover {
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.08);
}
.app-card.off {
  opacity: 0.55;
}
.app-card.dragging {
  opacity: 0.4;
}
.app-card.drop-target {
  border-color: var(--el-color-primary);
  box-shadow: 0 0 0 2px var(--el-color-primary-light-7);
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
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.drag-handle {
  display: inline-flex;
  align-items: center;
  color: var(--el-text-color-placeholder);
  cursor: grab;
  padding: 2px;
}
.drag-handle:hover {
  color: var(--el-text-color-secondary);
}
.drag-handle:active {
  cursor: grabbing;
}
.card-desc {
  font-size: 13px;
  line-height: 20px;
  height: 40px;
  color: var(--el-text-color-regular);
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  word-break: break-word;
}
.card-tags {
  display: block;
  height: 22px;
  line-height: 22px;
  margin: 12px 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  flex-shrink: 0;
}
.tag {
  display: inline-block;
  vertical-align: middle;
  line-height: 18px;
  font-size: 12px;
  padding: 2px 8px;
  margin-right: 8px;
  border-radius: 4px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
}
.tag.online { color: #10b981; }
.tag.offline { color: #ef4444; }
.tag.warn { color: #f59e0b; }
.tag.builtin { color: var(--el-color-primary); }
.card-foot {
  margin-top: auto;
  height: 24px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-top: 1px solid var(--el-border-color-lighter);
  padding-top: 10px;
  flex-shrink: 0;
}
.log-dot {
  display: inline-block;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  margin-right: 6px;
  background: var(--el-text-color-placeholder);
}
.log-dot.info { background: var(--el-color-info); }
.log-dot.warn { background: var(--el-color-warning); }
.log-dot.error { background: var(--el-color-error); }
.apps-empty {
  padding: 24px 0;
}
.drawer-footer {
  text-align: right;
}
</style>
