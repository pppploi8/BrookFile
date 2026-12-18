<template>
  <div class="admin-page" :class="{ embedded }">
    <div class="admin-toolbar">
      <span class="toolbar-title">{{ t('aiOpen.appAdmin') }}</span>
      <div class="toolbar-actions">
        <input ref="importInput" type="file" accept=".zip,application/zip" class="hidden-input" @change="importApps" />
        <input ref="iconInput" type="file" accept=".svg,.png,.jpg,.jpeg,.webp,.gif,image/svg+xml,image/png,image/jpeg,image/webp,image/gif" class="hidden-input" @change="uploadIcon" />
        <el-button :icon="Upload" @click="importInput?.click()">{{ t('aiOpen.importApps') }}</el-button>
        <el-button :icon="Download" @click="exportApps()">{{ t('aiOpen.exportApps') }}</el-button>
        <el-button :icon="FolderOpened" @click="openBackup">{{ t('aiOpen.backupAll') }}</el-button>
        <el-button :icon="RefreshLeft" @click="openRestore">{{ t('aiOpen.restoreApps') }}</el-button>
      </div>
    </div>

    <template v-if="updates.length > 0">
      <div class="section-label">{{ t('aiOpen.updatePending') }} · {{ updates.length }}</div>
      <div class="pending-list">
        <div v-for="update in updates" :key="update.id" class="pending-item">
          <AppIcon
            v-if="appOf(update.appId)"
            :app="appOf(update.appId)!"
            :icon-url="appOf(update.appId)?.pendingIconUrl"
            :size="44"
          />
          <div v-else class="pending-icon" :style="{ background: '#64748b' }">
            {{ appNameOf(update.appId).charAt(0) }}
          </div>
          <div class="pending-main">
            <div class="pending-title">{{ appNameOf(update.appId) }}</div>
            <div class="pending-meta">{{ t('aiOpen.source') }}：{{ update.client }} · v{{ update.version }} · {{ update.time }}</div>
            <div class="pending-desc">{{ update.summary }}</div>
            <div class="perm-line">
              <span class="perm-label">{{ t('aiOpen.permDeclared') }}</span>
              <span
                v-for="key in permKeys(appOf(update.appId)?.pendingPermissions)"
                :key="'perm-' + key"
                class="perm-chip"
                :class="{ add: permIsNew(appOf(update.appId)?.permissions, appOf(update.appId)?.pendingPermissions, key) }"
              >{{ permIsNew(appOf(update.appId)?.permissions, appOf(update.appId)?.pendingPermissions, key) ? '+' : '' }}{{ permLabel(key) }}</span>
              <span v-if="permKeys(appOf(update.appId)?.pendingPermissions).length === 0" class="perm-chip none">
                {{ t('aiOpen.permNone') }}
              </span>
              <span
                v-for="key in permRemovedKeys(appOf(update.appId)?.permissions, appOf(update.appId)?.pendingPermissions)"
                :key="'del-' + key"
                class="perm-chip del"
              >−{{ permLabel(key) }}</span>
              <span v-if="!permHasChange(appOf(update.appId)?.permissions, appOf(update.appId)?.pendingPermissions)" class="perm-same">
                {{ t('aiOpen.permUnchanged') }}
              </span>
            </div>
          </div>
          <div class="pending-actions">
            <el-button type="primary" @click="acceptUpdate(update)">{{ t('aiOpen.acceptUpdate') }}</el-button>
            <el-button @click="rejectUpdate(update)">{{ t('aiOpen.rejectUpdate') }}</el-button>
          </div>
        </div>
      </div>
    </template>

    <template v-if="devApps.length > 0">
      <div class="section-label">{{ t('aiOpen.dev') }} · {{ devApps.length }}</div>
      <div class="admin-grid">
        <div v-for="app in devApps" :key="'dev-' + app.id" class="app-card">
          <div class="card-top">
            <AppIcon :app="app" :size="40" />
            <div class="card-name">{{ appDisplayName(app) }}</div>
            <span class="tag dev-tag">{{ app.devRunning ? t('aiOpen.devRunning') : t('aiOpen.devSleeping') }}</span>
          </div>
          <div class="card-desc">{{ appDescription(app) }}</div>
          <div class="card-tags">
            <span class="tag">v{{ app.version }}</span>
            <span class="tag">{{ app.devTarget === 'pending' ? t('aiOpen.devUpdate') : t('aiOpen.devNew') }}</span>
            <span class="tag">{{ t('aiOpen.devTtl', { minutes: app.devTtlMinutes ?? 10 }) }}</span>
          </div>
          <div class="perm-line">
            <span class="perm-label">{{ t('aiOpen.permDeclared') }}</span>
            <span
              v-for="key in permKeys(app.devPermissions)"
              :key="'perm-' + key"
              class="perm-chip"
              :class="{ add: app.devTarget === 'pending' && permIsNew(app.permissions, app.devPermissions, key) }"
            >{{ app.devTarget === 'pending' && permIsNew(app.permissions, app.devPermissions, key) ? '+' : '' }}{{ permLabel(key) }}</span>
            <span v-if="permKeys(app.devPermissions).length === 0" class="perm-chip none">{{ t('aiOpen.permNone') }}</span>
            <span
              v-for="key in app.devTarget === 'pending' ? permRemovedKeys(app.permissions, app.devPermissions) : []"
              :key="'del-' + key"
              class="perm-chip del"
            >−{{ permLabel(key) }}</span>
          </div>
          <div class="card-actions">
            <el-button size="small" @click="openDevPreview(app)">{{ t('aiOpen.devPreview') }}</el-button>
            <el-button v-if="!app.devRunning" size="small" type="primary" plain :loading="!!devStarting[app.id]" @click="startDev(app)">{{ t('aiOpen.devStart') }}</el-button>
            <el-button v-else size="small" @click="closeDev(app)">{{ t('aiOpen.devClose') }}</el-button>
            <el-button size="small" type="primary" @click="promoteDev(app)">{{ t('aiOpen.devPromote') }}</el-button>
            <el-button size="small" type="danger" plain @click="removeDev(app)">{{ t('aiOpen.removeApp') }}</el-button>
          </div>
        </div>
      </div>
    </template>

    <template v-if="pendingApps.length > 0">
      <div class="section-label">{{ t('aiOpen.pending') }} · {{ pendingApps.length }}</div>
      <div class="pending-list">
        <div v-for="app in pendingApps" :key="app.id" class="pending-item">
          <AppIcon :app="app" :size="44" />
          <div class="pending-main">
            <div class="pending-title">{{ appDisplayName(app) }}</div>
            <div class="pending-meta">
              {{ t('aiOpen.source') }}：{{ app.source }} ·
              {{ t('aiOpen.dirNeeds') }}：{{ app.dirNeeds.length === 0 ? t('aiOpen.dirNone') : t('aiOpen.dirCount', { count: app.dirNeeds.length }) }}
            </div>
            <div class="pending-desc">{{ appDescription(app) }}</div>
            <div class="perm-line">
              <span class="perm-label">{{ t('aiOpen.permDeclared') }}</span>
              <span v-for="key in permKeys(app.permissions)" :key="'perm-' + key" class="perm-chip">{{ permLabel(key) }}</span>
              <span v-if="permKeys(app.permissions).length === 0" class="perm-chip none">{{ t('aiOpen.permNone') }}</span>
            </div>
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
          <AppIcon :app="app" :size="40" />
          <div class="card-name">{{ appDisplayName(app) }}</div>
        </div>
        <div class="card-desc">{{ appDescription(app) }}</div>
        <div class="card-tags">
          <span class="tag">v{{ app.version }}</span>
          <span class="tag" :class="{ builtin: app.origin === 'builtin' }">
            {{ app.origin === 'builtin' ? t('aiOpen.builtin') : t('aiOpen.custom') }}
          </span>
          <span class="tag">{{ app.renderMode === 'fullscreen' ? t('aiOpen.renderFull') : t('aiOpen.renderEmbedded') }}</span>
          <span class="tag">{{ app.dirNeeds.length === 0 ? t('aiOpen.dirNone') : t('aiOpen.dirCount', { count: app.dirNeeds.length }) }}</span>
        </div>
        <div class="perm-line">
          <span class="perm-label">{{ t('aiOpen.permDeclared') }}</span>
          <span v-for="key in permKeys(app.permissions)" :key="'perm-' + key" class="perm-chip">{{ permLabel(key) }}</span>
          <span v-if="permKeys(app.permissions).length === 0" class="perm-chip none">{{ t('aiOpen.permNone') }}</span>
        </div>
        <div class="card-actions">
          <el-button v-if="app.origin !== 'builtin'" size="small" @click="pickIcon(app)">{{ t('aiOpen.uploadIcon') }}</el-button>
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
            <AppIcon :app="app" :size="40" />
            <div class="card-name">{{ appDisplayName(app) }}</div>
          </div>
          <div class="card-actions">
            <el-button v-if="app.origin !== 'builtin'" size="small" @click="pickIcon(app)">{{ t('aiOpen.uploadIcon') }}</el-button>
            <el-button size="small" type="primary" @click="publish(app)">{{ t('aiOpen.publishAgain') }}</el-button>
            <el-button v-if="app.origin !== 'builtin'" size="small" type="danger" plain @click="remove(app)">{{ t('aiOpen.removeApp') }}</el-button>
          </div>
        </div>
      </div>
    </template>

    <el-dialog v-model="backupVisible" :title="t('aiOpen.backupTitle')" width="min(460px, calc(100vw - 32px))" append-to-body>
      <el-form label-position="top">
        <el-form-item :label="t('aiOpen.backupDir')">
          <FolderSelect v-model="backupDir" :placeholder="t('aiOpen.backupDirPlaceholder')" />
        </el-form-item>
      </el-form>
      <div class="dialog-hint">{{ t('aiOpen.backupHint') }}</div>
      <template #footer>
        <el-button @click="backupVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="backupLoading" :disabled="!backupDir" @click="doBackup">
          {{ t('aiOpen.backupConfirm') }}
        </el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="restoreVisible" :title="t('aiOpen.restoreTitle')" width="min(520px, calc(100vw - 32px))" class="restore-dialog" append-to-body>
      <el-form label-position="top">
        <el-form-item :label="t('aiOpen.restoreFile')">
          <FileSelect v-model="restoreFile" :placeholder="t('aiOpen.restoreFilePlaceholder')" />
        </el-form-item>
      </el-form>
      <div v-if="inspectLoading" class="dialog-hint">{{ t('aiOpen.restoreLoading') }}</div>
      <template v-else-if="restoreApps.length > 0">
        <div class="restore-label">{{ t('aiOpen.restoreChoose') }}</div>
        <el-checkbox-group v-model="restoreIds" class="restore-list">
          <el-checkbox v-for="item in restoreApps" :key="item.id" :label="item.id" :disabled="item.builtin">
            <span class="restore-name">{{ item.name }}</span>
            <span class="restore-meta">v{{ item.version }}<template v-if="item.exists"> · {{ t('aiOpen.restoreExists') }}</template></span>
          </el-checkbox>
        </el-checkbox-group>
        <div v-if="restoreHasExisting" class="dialog-hint warn">{{ t('aiOpen.restoreOverwriteHint') }}</div>
        <div class="dialog-hint">{{ t('aiOpen.restorePendingHint') }}</div>
      </template>
      <div v-else-if="restoreFile" class="dialog-hint">{{ t('aiOpen.restoreNoApps') }}</div>
      <template #footer>
        <el-button @click="restoreVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="restoreLoading" :disabled="restoreIds.length === 0" @click="doRestore">
          {{ t('aiOpen.restoreConfirm') }}
        </el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, h, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Download, Upload, FolderOpened, RefreshLeft } from '@element-plus/icons-vue'
import {
  acceptAppUpdate,
  backupAllApps,
  closeDevApp,
  deleteApp,
  deleteDevApp,
  exportAppPackage,
  importAppPackage,
  inspectAppBackup,
  listAdminApps,
  listApps,
  publishApp,
  rejectAppUpdate,
  restoreAppArchive,
  startDevApp,
  unpublishApp,
  uploadAppIcon,
  type AdminApp,
  type AiApp,
  type AppPermissions,
  type AppUpdate,
  type BackupArchiveApp,
} from '@/api/ai'
import FolderSelect from '@/components/FolderSelect.vue'
import FileSelect from '@/components/FileSelect.vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import { useUserStore } from '@/stores/user'
import { appDescription, appDisplayName } from '@/utils/appI18n'

defineProps<{ embedded?: boolean }>()

const { t } = useI18n()
const router = useRouter()
const userStore = useUserStore()
const appList = ref<AiApp[]>([])
const updates = ref<AppUpdate[]>([])
const importInput = ref<HTMLInputElement>()
const iconInput = ref<HTMLInputElement>()
const iconTarget = ref<AiApp | null>(null)
const backupVisible = ref(false)
const backupDir = ref('')
const backupLoading = ref(false)
const restoreVisible = ref(false)
const restoreFile = ref('')
const restoreApps = ref<BackupArchiveApp[]>([])
const restoreIds = ref<string[]>([])
const inspectLoading = ref(false)
const restoreLoading = ref(false)
const devStarting = ref<Record<string, boolean>>({})
let inspectSeq = 0

const pendingApps = computed(() => appList.value.filter(a => a.status === 'pending'))
const activeApps = computed(() => appList.value.filter(a => a.status === 'active'))
const offlineApps = computed(() => appList.value.filter(a => a.status === 'offline'))
const devApps = computed(() => appList.value.filter(a => a.devActive))
const restoreHasExisting = computed(() => restoreApps.value.some(a => a.exists && restoreIds.value.includes(a.id)))

function toAiApp(item: AdminApp): AiApp {
  return {
    id: item.id,
    name: item.name,
    source: item.source,
    form: item.form,
    renderMode: item.renderMode,
    status: item.status,
    description: item.description,
    dirNeeds: item.dirs ?? [],
    permissions: item.permissions,
    pendingPermissions: item.pendingPermissions,
    devPermissions: item.devPermissions,
    bindings: [],
    channelOnline: item.channelOnline,
    lastUsed: '—',
    accent: item.accent,
    iconUrl: item.iconUrl,
    pendingIconUrl: item.pendingIconUrl,
    version: item.version,
    origin: item.builtin ? 'builtin' : 'custom',
    enabled: item.status === 'active',
    updatePending: item.updatePending,
    devActive: item.devActive,
    devRunning: item.devRunning,
    devAvailable: item.devAvailable,
    devTarget: item.devTarget,
    devName: item.devName,
    devRenderMode: item.devRenderMode,
    devLastAccess: item.devLastAccess,
    devTtlMinutes: item.devTtlMinutes,
    devPreviewUrl: item.devPreviewUrl,
  }
}

async function loadAdmin(): Promise<void> {
  const items = await listAdminApps()
  appList.value = items.map(toAiApp)
  updates.value = items
    .filter(item => item.updatePending)
    .map(item => ({
      id: `u-${item.id}`,
      appId: item.id,
      client: item.clientName || item.source,
      summary: item.pendingSummary || '',
      time: item.pendingTime || '',
      version: item.pendingVersion || '',
    }))
}

onMounted(async () => {
  if (!userStore.user?.is_admin) {
    router.replace('/apps')
    return
  }
  try {
    await loadAdmin()
  } catch {}
})

function appOf(id: string): AiApp | undefined {
  return appList.value.find(a => a.id === id)
}

function appNameOf(id: string): string {
  const app = appOf(id)
  return app ? appDisplayName(app) : ''
}

const PERM_KEYS = ['notify', 'udp', 'process'] as const
const PERM_LABELS: Record<(typeof PERM_KEYS)[number], string> = {
  notify: 'aiOpen.permNotify',
  udp: 'aiOpen.permUdp',
  process: 'aiOpen.permProcess',
}

function permKeys(perms?: AppPermissions | null): (typeof PERM_KEYS)[number][] {
  return PERM_KEYS.filter(key => perms?.[key])
}

function permLabel(key: (typeof PERM_KEYS)[number]): string {
  return t(PERM_LABELS[key])
}

function permText(perms?: AppPermissions | null): string {
  const list = permKeys(perms).map(permLabel)
  return list.length ? list.join('、') : t('aiOpen.permNone')
}

function permDiff(current?: AppPermissions | null, next?: AppPermissions | null): { added: string[]; removed: string[] } {
  const currentKeys = permKeys(current)
  const nextKeys = permKeys(next)
  return {
    added: nextKeys.filter(key => !currentKeys.includes(key)).map(permLabel),
    removed: currentKeys.filter(key => !nextKeys.includes(key)).map(permLabel),
  }
}

function permIsNew(current: AppPermissions | null | undefined, next: AppPermissions | null | undefined, key: (typeof PERM_KEYS)[number]): boolean {
  return Boolean(next?.[key]) && !current?.[key]
}

function permRemovedKeys(current?: AppPermissions | null, next?: AppPermissions | null): (typeof PERM_KEYS)[number][] {
  return permKeys(current).filter(key => !next?.[key])
}

function permHasChange(current?: AppPermissions | null, next?: AppPermissions | null): boolean {
  return permKeys(current).some(key => !next?.[key]) || permKeys(next).some(key => !current?.[key])
}

function devDiffOf(app: AiApp): { added: string[]; removed: string[] } {
  if (app.devTarget !== 'pending') return { added: [], removed: [] }
  return permDiff(app.permissions, app.devPermissions)
}

function permMessage(lines: string[]) {
  return h('div', { style: { whiteSpace: 'pre-line', lineHeight: '1.7' } }, lines.join('\n'))
}

function permLines(perms?: AppPermissions | null, diff?: { added: string[]; removed: string[] }): string[] {
  const lines = [`${t('aiOpen.permDeclared')}：${permText(perms)}`]
  if (diff?.added.length) lines.push(`${t('aiOpen.permAdded')}：${diff.added.join('、')}`)
  if (diff?.removed.length) lines.push(`${t('aiOpen.permRemoved')}：${diff.removed.join('、')}`)
  if (diff && !diff.added.length && !diff.removed.length) lines.push(t('aiOpen.permUnchanged'))
  return lines
}

function openBackup(): void {
  backupDir.value = ''
  backupVisible.value = true
}

async function doBackup(): Promise<void> {
  if (!backupDir.value) return
  backupLoading.value = true
  try {
    const result = await backupAllApps(backupDir.value)
    ElMessage.success(t('aiOpen.backupDone', { count: result.count, file: result.file }))
    backupVisible.value = false
  } catch {
  } finally {
    backupLoading.value = false
  }
}

function openRestore(): void {
  inspectSeq += 1
  restoreFile.value = ''
  restoreApps.value = []
  restoreIds.value = []
  inspectLoading.value = false
  restoreVisible.value = true
}

watch(restoreFile, async (path) => {
  const seq = ++inspectSeq
  restoreApps.value = []
  restoreIds.value = []
  inspectLoading.value = false
  if (!path) return
  inspectLoading.value = true
  try {
    const result = await inspectAppBackup(path)
    if (seq !== inspectSeq) return
    restoreApps.value = result.apps
    restoreIds.value = result.apps.filter(a => !a.builtin).map(a => a.id)
  } catch {
    if (seq === inspectSeq) restoreApps.value = []
  } finally {
    if (seq === inspectSeq) inspectLoading.value = false
  }
})

async function doRestore(): Promise<void> {
  if (restoreIds.value.length === 0) return
  if (restoreHasExisting.value) {
    try {
      await ElMessageBox.confirm(t('aiOpen.restoreOverwriteConfirm'), t('common.confirm'), { type: 'warning' })
    } catch {
      return
    }
  }
  restoreLoading.value = true
  try {
    const result = await restoreAppArchive(restoreFile.value, restoreIds.value, true)
    ElMessage.success(t('aiOpen.restoreDone', { count: result.restored.length }))
    restoreVisible.value = false
    restoreApps.value = []
    restoreIds.value = []
    await loadAdmin().catch(() => {})
  } catch {
  } finally {
    restoreLoading.value = false
  }
}

async function publish(app: AiApp): Promise<void> {
  if (app.status === 'pending') {
    try {
      await ElMessageBox.confirm(permMessage(permLines(app.permissions)), t('aiOpen.confirmList'), { type: 'warning' })
    } catch {
      return
    }
  }
  try {
    await publishApp(app.id)
    app.status = 'active'
    ElMessage.success(t('aiOpen.confirmList'))
    await Promise.all([loadAdmin().catch(() => {}), listApps().catch(() => {})])
  } catch {}
}

async function ensureDevRunning(app: AiApp): Promise<boolean> {
  if (app.devRunning) return true
  if (devStarting.value[app.id]) return false
  devStarting.value[app.id] = true
  try {
    await startDevApp(app.id)
    app.devRunning = true
    app.devAvailable = true
    ElMessage.success(t('aiOpen.devStarted'))
    loadAdmin().catch(() => {})
    return true
  } catch {
    return false
  } finally {
    delete devStarting.value[app.id]
  }
}

async function startDev(app: AiApp): Promise<void> {
  await ensureDevRunning(app)
}

async function openDevPreview(app: AiApp): Promise<void> {
  const href = router.resolve({ name: 'AiDevPreview', params: { id: app.id } }).href
  if (app.devRunning) {
    window.open(href, '_blank')
    return
  }
  const win = window.open('about:blank', '_blank')
  const ok = await ensureDevRunning(app)
  if (!ok) {
    win?.close()
    return
  }
  if (win) {
    win.location.href = href
  } else {
    window.open(href, '_blank')
  }
}

async function closeDev(app: AiApp): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.devCloseConfirm', { name: appDisplayName(app) }), t('common.confirm'), { type: 'warning' })
  } catch {
    return
  }
  try {
    await closeDevApp(app.id)
    app.devRunning = false
    app.devAvailable = false
    ElMessage.success(t('aiOpen.devClosed'))
    await loadAdmin().catch(() => {})
  } catch {}
}

async function removeDev(app: AiApp): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.devRemoveConfirm', { name: appDisplayName(app) }), t('common.confirm'), { type: 'warning' })
    await deleteDevApp(app.id)
    ElMessage.success(t('aiOpen.appDeleted'))
    await loadAdmin().catch(() => {})
  } catch {
    // 用户取消
  }
}

async function promoteDev(app: AiApp): Promise<void> {
  const diff = app.devTarget === 'pending' ? devDiffOf(app) : undefined
  try {
    await ElMessageBox.confirm(
      permMessage([
        t('aiOpen.devPromoteConfirm', { name: appDisplayName(app) }),
        ...permLines(app.devPermissions, diff),
      ]),
      t('common.confirm'),
      { type: 'warning' },
    )
  } catch {
    return
  }
  try {
    if (app.devTarget === 'pending') {
      await acceptAppUpdate(app.id)
    } else {
      await publishApp(app.id)
    }
    app.devActive = false
    app.devRunning = false
    ElMessage.success(t('aiOpen.devPromote'))
  } catch {
  } finally {
    await Promise.all([loadAdmin().catch(() => {}), listApps().catch(() => {})])
  }
}

async function unpublish(app: AiApp): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.unlistConfirm', { name: appDisplayName(app) }), t('common.confirm'), { type: 'warning' })
    await unpublishApp(app.id)
    app.status = 'offline'
    ElMessage.success(t('aiOpen.unlist'))
    await listApps().catch(() => {})
  } catch {
    // 用户取消
  }
}

async function remove(app: AiApp): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.removeConfirm', { name: appDisplayName(app) }), t('common.confirm'), { type: 'warning' })
    await deleteApp(app.id)
    const index = appList.value.findIndex(a => a.id === app.id)
    if (index >= 0) appList.value.splice(index, 1)
    await listApps().catch(() => {})
  } catch {
    // 用户取消
  }
}

async function rejectPending(app: AiApp): Promise<void> {
  try {
    await deleteApp(app.id)
    const index = appList.value.findIndex(a => a.id === app.id)
    if (index >= 0) appList.value.splice(index, 1)
  } catch {}
}

async function acceptUpdate(update: AppUpdate): Promise<void> {
  const app = appOf(update.appId)
  try {
    await ElMessageBox.confirm(
      permMessage(permLines(app?.pendingPermissions, permDiff(app?.permissions, app?.pendingPermissions))),
      t('aiOpen.acceptUpdate'),
      { type: 'warning' },
    )
  } catch {
    return
  }
  try {
    await acceptAppUpdate(update.appId)
    const app = appOf(update.appId)
    if (app) app.version = update.version
    updates.value = updates.value.filter(u => u.id !== update.id)
    ElMessage.success(t('aiOpen.acceptUpdate'))
    await Promise.all([loadAdmin().catch(() => {}), listApps().catch(() => {})])
  } catch {}
}

async function rejectUpdate(update: AppUpdate): Promise<void> {
  try {
    await rejectAppUpdate(update.appId)
    updates.value = updates.value.filter(u => u.id !== update.id)
  } catch {}
}

async function pickIcon(app: AiApp): Promise<void> {
  iconTarget.value = app
  if (iconInput.value) iconInput.value.value = ''
  iconInput.value?.click()
}

function imageMimeOf(file: File): string | null {
  const name = file.name.toLowerCase()
  if (name.endsWith('.png') || file.type === 'image/png') return 'image/png'
  if (name.endsWith('.jpg') || name.endsWith('.jpeg') || file.type === 'image/jpeg') return 'image/jpeg'
  if (name.endsWith('.webp') || file.type === 'image/webp') return 'image/webp'
  if (name.endsWith('.gif') || file.type === 'image/gif') return 'image/gif'
  return null
}

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result || ''))
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })
}

async function uploadIcon(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  const app = iconTarget.value
  if (!file || !app) return
  const isSvg = file.name.toLowerCase().endsWith('.svg') || file.type === 'image/svg+xml'
  const imageMime = isSvg ? null : imageMimeOf(file)
  if (!isSvg && !imageMime) {
    ElMessage.warning(t('aiOpen.iconUnsupported'))
    input.value = ''
    return
  }
  try {
    const result = isSvg
      ? await uploadAppIcon(app.id, { svg: await file.text() })
      : await uploadAppIcon(app.id, {
          image: `data:${imageMime};base64,${(await readFileAsDataUrl(file)).split(',')[1] || ''}`,
        })
    app.iconUrl = result.iconUrl
    ElMessage.success(t('aiOpen.iconUploaded'))
    await Promise.all([loadAdmin(), listApps()])
  } catch {}
  input.value = ''
  iconTarget.value = null
}

async function exportApps(app?: AiApp): Promise<void> {
  try {
    const blob = await exportAppPackage(app?.id)
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = app ? `${app.name}.zip` : 'apps.zip'
    a.click()
    URL.revokeObjectURL(url)
  } catch {}
}

async function importApps(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  try {
    await importAppPackage(file)
    ElMessage.success(t('aiOpen.importDone'))
    await loadAdmin()
  } catch (error: any) {
    ElMessage.error(String(error?.message || t('aiOpen.importFailed')))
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
  flex-shrink: 0;
  font-size: 16px;
  font-weight: 600;
}
.toolbar-actions {
  display: flex;
  flex-wrap: nowrap;
  min-width: 0;
  overflow-x: auto;
}
.hidden-input {
  display: none;
}
.dialog-hint {
  font-size: 12px;
  line-height: 1.6;
  color: var(--el-text-color-secondary);
}
.dialog-hint.warn {
  color: var(--el-color-warning);
}
.restore-label {
  margin: 4px 0 8px;
  font-size: 13px;
  color: var(--el-text-color-regular);
}
.restore-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 220px;
  overflow-y: auto;
}
.restore-name {
  color: var(--el-text-color-primary);
}
.restore-meta {
  margin-left: 8px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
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
.perm-line {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin: 10px 0 12px;
  font-size: 12px;
  line-height: 20px;
  color: var(--el-text-color-secondary);
}
.perm-label {
  color: var(--el-text-color-secondary);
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
.perm-chip.none {
  padding: 0;
  background: transparent;
  color: var(--el-text-color-placeholder);
}
.perm-chip.add {
  color: #10b981;
  background: rgba(16, 185, 129, 0.12);
}
.perm-chip.del {
  color: #ef4444;
  background: rgba(239, 68, 68, 0.12);
}
.perm-same {
  color: var(--el-text-color-placeholder);
}
.card-actions {
  display: flex;
  flex-wrap: nowrap;
  overflow-x: auto;
  overflow-y: hidden;
  border-top: 1px solid var(--el-border-color-lighter);
  padding-top: 12px;
  scrollbar-width: thin;
}
.card-actions > * {
  flex: 0 0 auto;
  white-space: nowrap;
}
.empty-text {
  font-size: 13px;
  color: var(--el-text-color-secondary);
  padding: 8px 0;
}
:global(.restore-dialog) {
  max-width: calc(100vw - 32px);
}
@media (max-width: 768px) {
  .restore-label {
    margin-top: 8px;
  }
  .restore-list {
    max-height: min(34vh, 220px);
  }
  .restore-list :deep(.el-checkbox) {
    height: auto;
    align-items: flex-start;
    padding: 4px 0;
    white-space: normal;
  }
  .restore-list :deep(.el-checkbox__input) {
    margin-top: 3px;
  }
  .restore-list :deep(.el-checkbox__label) {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    white-space: normal;
    word-break: break-word;
    line-height: 1.5;
  }
  .restore-name {
    overflow-wrap: anywhere;
  }
  .restore-meta {
    margin-left: 0;
  }
  .admin-page {
    padding: 12px;
    gap: 12px;
  }
  .admin-page.embedded {
    padding: 0;
  }
  .admin-toolbar {
    align-items: stretch;
    flex-direction: column;
    gap: 10px;
  }
  .toolbar-actions {
    flex-wrap: wrap;
    overflow: visible;
    gap: 8px;
  }
  .toolbar-actions .el-button {
    flex: 1;
    min-width: 110px;
    margin-left: 0;
  }
  .pending-item {
    flex-wrap: wrap;
    padding: 14px;
  }
  .pending-actions {
    width: 100%;
    flex-wrap: wrap;
    gap: 8px;
  }
  .pending-actions .el-button {
    flex: 1;
    margin-left: 0;
  }
  .admin-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }
  .app-card {
    padding: 14px;
  }
}
</style>
