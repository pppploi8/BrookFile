<template>
  <div class="apps-page">
    <div v-if="items.length === 0" class="apps-empty">
      <el-empty :description="t('aiOpen.appsEmpty')" />
    </div>
    <TransitionGroup
      v-else
      name="app-grid"
      tag="div"
      class="apps-grid"
      @dragover.prevent
      @drop.prevent="onDrop"
      @dragend="onDragEnd"
    >
      <div
        v-for="item in gridItems"
        :key="item.app.id"
        class="app-card"
        :class="{
          off: !item.pref.enabled,
          dragging: dragId === item.app.id,
        }"
        @click="openApp(item)"
        @dragover="onDragOver(item.app.id, $event)"
      >
        <div class="card-top">
          <AppIcon :app="item.app" :size="38" />
          <div class="card-name">{{ appDisplayName(item.app) }}</div>
          <span
            class="drag-handle"
            draggable="true"
            :title="t('aiOpen.dragSort')"
            @click.stop
            @dragstart.stop="onDragStart(item.app.id, $event)"
          >
            <el-icon><Rank /></el-icon>
          </span>
          <el-tooltip
            :disabled="item.pref.enabled || settingsReady(item.app)"
            :content="t('aiOpen.runnerDirEmpty')"
            placement="top"
          >
            <span class="switch-wrap" @click.stop>
              <el-switch
                :model-value="item.pref.enabled"
                size="small"
                :disabled="!item.pref.enabled && !settingsReady(item.app)"
                @change="onToggle(item)"
              />
            </span>
          </el-tooltip>
        </div>
        <div class="card-desc">{{ appDescription(item.app) }}</div>
        <div class="card-tags">
          <span class="tag" :class="{ builtin: item.app.origin === 'builtin' }">
            {{ item.app.origin === 'builtin' ? t('aiOpen.builtin') : t('aiOpen.custom') }}
          </span>
          <span class="tag">{{ item.app.renderMode === 'fullscreen' ? t('aiOpen.renderFull') : t('aiOpen.renderEmbedded') }}</span>
          <span v-if="item.app.form === 'tunnel'" class="tag" :class="item.app.channelOnline ? 'online' : 'offline'">
            {{ item.app.channelOnline ? t('aiOpen.channelOnline') : t('aiOpen.channelOffline') }}
          </span>
          <span class="tag" :class="settingsClass(item.app)">{{ settingsLabel(item.app) }}</span>
        </div>
        <div v-if="permissionKeys(item.app).length" class="card-perms">
          <span class="card-perms-label">{{ t('aiOpen.permDeclared') }}</span>
          <span v-for="key in permissionKeys(item.app)" :key="key" class="perm-chip">{{ permissionLabel(key) }}</span>
        </div>
        <div class="card-foot">
          <el-button text size="small" @click.stop="openLogs(item.app)">
            <span v-if="lastLevel(item.app)" class="log-dot" :class="lastLevel(item.app)"></span>
            {{ logLabel(item.app) }}
          </el-button>
          <el-button v-if="hasSettings(item.app)" text size="small" @click.stop="openDrawer(item.app)">
            {{ t('aiOpen.settings') }}
          </el-button>
        </div>
      </div>
    </TransitionGroup>

    <el-drawer v-model="drawerVisible" :title="t('aiOpen.settings')" :size="drawerSize">
      <AppDataBindingDrawer
        v-if="drawerApp"
        :key="drawerApp.id"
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
import { computed, onMounted, onUnmounted, ref, TransitionGroup } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { appDescription, appDisplayName } from '@/utils/appI18n'
import { ElMessage } from 'element-plus'
import { Rank } from '@element-plus/icons-vue'
import { appsState, getBindings, listApps, prefsState, saveAppOrder, saveBindings as saveBindingsApi, setAppEnabled, type AiApp, type LogLevel, type ProgramBinding, type UserAppPref } from '@/api/ai'
import AppDataBindingDrawer from '@/components/ai/AppDataBindingDrawer.vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import AppLogsDrawer from '@/components/ai/AppLogsDrawer.vue'
import { useAppRunnerStore } from '@/stores/appRunner'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const runnerStore = useAppRunnerStore()
const appList = computed(() => appsState)
const prefs = computed(() => prefsState)
const drawerVisible = ref(false)
const isMobile = ref(window.innerWidth <= 768)
const drawerSize = computed(() => isMobile.value ? '100%' : '440px')
const drawerApp = ref<AiApp | null>(null)
const bindingRef = ref<{ save: () => void } | null>(null)
const canSave = ref(false)
const logsVisible = ref(false)
const logsApp = ref<AiApp | null>(null)
const dragId = ref<string | null>(null)
const dragFrom = ref(-1)
const dropIndex = ref(-1)

const items = computed(() => appList.value
  .filter(a => a.status === 'active')
  .map(app => ({
    app,
    pref: prefs.value.find(p => p.appId === app.id) ?? { appId: app.id, enabled: app.enabled, order: Number.MAX_SAFE_INTEGER },
  }))
  .sort((a, b) => a.pref.order - b.pref.order))

const gridItems = computed(() => {
  const list = items.value
  if (dragId.value === null) return list
  const dragged = list.find(item => item.app.id === dragId.value)
  if (!dragged) return list
  const rest = list.filter(item => item.app.id !== dragId.value)
  const index = Math.min(Math.max(dropIndex.value, 0), rest.length)
  const preview = rest.slice()
  preview.splice(index, 0, dragged)
  return preview
})

function checkLayout(): void {
  isMobile.value = window.innerWidth <= 768
}

onMounted(async () => {
  checkLayout()
  window.addEventListener('resize', checkLayout)
  try {
    await listApps()
  } catch {}
})

onUnmounted(() => {
  window.removeEventListener('resize', checkLayout)
})

function onToggle(item: { app: AiApp; pref: UserAppPref }): void {
  const pref = item.pref
  const next = !pref.enabled
  if (next && !settingsReady(item.app)) {
    ElMessage.warning(t('aiOpen.runnerDirEmpty'))
    return
  }
  pref.enabled = next
  setAppEnabled(pref.appId, next).catch(() => {
    pref.enabled = !next
  })
}

function hasSettings(app: AiApp): boolean {
  return app.dirNeeds.length > 0 || (app.programNeeds?.length || 0) > 0
}

function settingsReady(app: AiApp): boolean {
  if (typeof app.dirReady === 'boolean') return app.dirReady
  if (typeof app.settingsReady === 'boolean') return app.settingsReady
  return app.dirNeeds
    .filter(need => need.required !== false)
    .every(need => app.bindings.some(binding => binding.dirKey === need.key && binding.path.trim().length > 0))
}

function settingsLabel(app: AiApp): string {
  if (!hasSettings(app)) return t('aiOpen.dirNone')
  return settingsReady(app) ? t('aiOpen.settingsSet') : t('aiOpen.settingsPending')
}

function settingsClass(app: AiApp): string {
  if (!hasSettings(app)) return ''
  return settingsReady(app) ? 'online' : 'warn'
}

const PERMISSION_LABELS = {
  notify: 'aiOpen.permNotify',
  udp: 'aiOpen.permUdp',
  process: 'aiOpen.permProcess',
} as const

type PermissionKey = keyof typeof PERMISSION_LABELS

function permissionKeys(app: AiApp): PermissionKey[] {
  return (Object.keys(PERMISSION_LABELS) as PermissionKey[]).filter(key => app.permissions?.[key])
}

function permissionLabel(key: PermissionKey): string {
  return t(PERMISSION_LABELS[key])
}

function lastLevel(app: AiApp): LogLevel | '' {
  return app.lastLogLevel ?? ''
}

function logLabel(app: AiApp): string {
  const level = lastLevel(app)
  if (!level) return t('aiOpen.logs')
  const map: Record<LogLevel, string> = {
    debug: t('aiOpen.logsLevelDebug'),
    warn: t('aiOpen.logsLevelWarn'),
    error: t('aiOpen.logsLevelError'),
  }
  return `${t('aiOpen.logs')} · ${map[level] || map.debug}`
}

function onDragStart(id: string, e: DragEvent): void {
  const index = items.value.findIndex(item => item.app.id === id)
  if (index < 0) return
  dragId.value = id
  dragFrom.value = index
  dropIndex.value = index
  if (e.dataTransfer) {
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', id)
    const card = (e.currentTarget as HTMLElement | null)?.closest('.app-card') as HTMLElement | null
    if (card) {
      const rect = card.getBoundingClientRect()
      e.dataTransfer.setDragImage(card, e.clientX - rect.left, e.clientY - rect.top)
    }
  }
}

function onDragOver(id: string, e: DragEvent): void {
  if (dragId.value === null || id === dragId.value) return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  const index = items.value.findIndex(item => item.app.id === id)
  if (index >= 0) dropIndex.value = index
}

function onDrop(): void {
  if (dragId.value === null) return
  const from = dragFrom.value
  const to = Math.min(Math.max(dropIndex.value, 0), items.value.length - 1)
  if (from < 0 || from === to) {
    onDragEnd()
    return
  }
  const ordered = items.value.slice()
  const [moved] = ordered.splice(from, 1)
  if (!moved) {
    onDragEnd()
    return
  }
  ordered.splice(to, 0, moved)
  const previous = items.value.map(item => ({ pref: item.pref, order: item.pref.order }))
  ordered.forEach((item, index) => { item.pref.order = index })
  onDragEnd()
  saveAppOrder(ordered.map(item => item.app.id)).catch(() => {
    previous.forEach(({ pref, order }) => { pref.order = order })
  })
}

function onDragEnd(): void {
  dragId.value = null
  dragFrom.value = -1
  dropIndex.value = -1
}

function openLogs(app: AiApp): void {
  logsApp.value = app
  logsVisible.value = true
}

async function openDrawer(app: AiApp): Promise<void> {
  try {
    const data = await getBindings(app.id)
    const requiredByKey = new Map(app.dirNeeds.map(need => [need.key, need.required]))
    app.dirNeeds = data.dirs.map(need => ({
      ...need,
      required: need.required ?? requiredByKey.get(need.key) ?? true,
    }))
    app.programNeeds = data.programs || []
    app.bindings = data.bindings
  } catch {}
  drawerApp.value = app
  drawerVisible.value = true
}

function openApp(item: { app: AiApp; pref: UserAppPref }): void {
  if (!item.pref.enabled) {
    ElMessage.warning(t('aiOpen.enableFirst'))
    return
  }
  if (!settingsReady(item.app)) {
    openDrawer(item.app)
    return
  }
  if (item.app.form === 'tunnel' && !item.app.channelOnline) {
    ElMessage.warning(t('aiOpen.runnerChannelOffline'))
  }
  if (item.app.renderMode === 'fullscreen') {
    runnerStore.openFullscreen(item.app.id)
    return
  }
  if (route.name === 'AppRunnerEmbedded' && String(route.params.id || '') === item.app.id) {
    runnerStore.refresh()
    return
  }
  router.push(`/apps/${item.app.id}`)
}

function saveBindings(): void {
  bindingRef.value?.save()
}

function onBindingsSaved(bindings: AiApp['bindings'], programs: ProgramBinding[]): void {
  const app = drawerApp.value
  if (!app) return
  saveBindingsApi(app.id, bindings, programs).then(() => {
    app.bindings = bindings.map(b => ({ ...b }))
    if (app.programNeeds) {
      app.programNeeds = app.programNeeds.map(need => {
        const saved = programs.find(item => item.programKey === need.key)
        return saved ? { ...need, path: saved.path } : need
      })
    }
    const dirsReady = app.dirNeeds
      .filter(need => need.required !== false)
      .every(need => bindings.some(binding => binding.dirKey === need.key && binding.path.trim().length > 0))
    app.dirReady = dirsReady
    app.settingsReady = dirsReady
    drawerVisible.value = false
    ElMessage.success(t('common.submit'))
  }).catch(() => {})
}
</script>

<style scoped>
.apps-page {
  height: 100%;
  flex: 1;
  min-width: 0;
  padding: 20px 24px;
  box-sizing: border-box;
  overflow-y: auto;
}
.apps-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 16px;
}
.app-card.app-grid-move {
  transition: transform 0.24s cubic-bezier(0.2, 0, 0, 1);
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
  opacity: 0.25;
  border-style: dashed;
  pointer-events: none;
}
.card-top {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 12px;
}
.switch-wrap {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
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
.card-perms {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin: -2px 0 8px;
  font-size: 12px;
  line-height: 20px;
  color: var(--el-text-color-secondary);
}
.card-perms-label {
  margin-right: 2px;
}
.perm-chip {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border-radius: 10px;
  background: var(--el-fill-color);
  color: var(--el-text-color-regular);
  font-size: 12px;
  white-space: nowrap;
}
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
.log-dot.warn { background: var(--el-color-warning); }
.log-dot.error { background: var(--el-color-error); }
.apps-empty {
  padding: 24px 0;
}
.drawer-footer {
  text-align: right;
}
@media (max-width: 768px) {
  .apps-page {
    padding: 12px;
  }
  .apps-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }
  .app-card {
    padding: 14px;
  }
  .drawer-footer {
    display: flex;
    gap: 8px;
  }
  .drawer-footer .el-button {
    flex: 1;
    margin-left: 0;
  }
}
</style>
