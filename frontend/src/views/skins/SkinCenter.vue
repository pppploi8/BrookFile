<template>
  <div class="skin-center">
    <div class="skin-center-header">
      <div>
        <h3 class="skin-center-title">{{ t('skin.title') }}</h3>
        <p class="skin-center-subtitle">{{ t('skin.subtitle') }}</p>
      </div>
      <div class="skin-center-actions">
        <el-tag v-if="current" type="primary" effect="plain">{{ t('skin.activeSkin') }}: {{ current }}</el-tag>
        <el-tag v-else type="info" effect="plain">{{ t('skin.defaultSkin') }}</el-tag>
        <el-button v-if="current && isAdmin" size="small" :loading="actingId === '__reset__'" @click="resetDefault">
          {{ t('skin.resetDefault') }}
        </el-button>
      </div>
    </div>

    <div v-if="isAdmin" class="skin-toolbar">
      <input ref="importInput" type="file" accept=".zip,application/zip" class="skin-hidden-input" @change="importSkins" />
      <el-button :icon="Upload" size="small" @click="importInput?.click()">{{ t('skin.importSkins') }}</el-button>
      <el-button :icon="Download" size="small" @click="exportSkins">{{ t('skin.exportSkins') }}</el-button>
      <el-button :icon="FolderOpened" size="small" @click="openBackup">{{ t('skin.backupAll') }}</el-button>
      <el-button :icon="RefreshLeft" size="small" @click="openRestore">{{ t('skin.restoreSkins') }}</el-button>
    </div>

    <div v-if="loading" class="skin-loading">
      <span class="skin-loading-spinner"></span>
      <span>{{ t('skin.loading') }}</span>
    </div>

    <div v-else-if="!items.length" class="skin-empty">
      <p class="skin-empty-title">{{ t('skin.noSkins') }}</p>
      <p class="skin-empty-hint">{{ t('skin.emptyHint') }}</p>
    </div>

    <div v-else class="skin-grid">
      <div v-for="item in items" :key="item.id" class="skin-card" :class="{ 'is-active': item.is_active }">
        <div class="skin-card-top">
          <div class="skin-card-name-wrap">
            <div class="skin-card-name">{{ item.name }}</div>
            <div class="skin-card-id">{{ item.id }}</div>
          </div>
          <div class="skin-card-tags">
            <el-tag v-if="item.is_active" size="small" type="success" effect="dark">{{ t('skin.applied') }}</el-tag>
            <el-tag v-if="item.has_pending" size="small" type="warning">{{ t('skin.pendingBadge') }}</el-tag>
          </div>
        </div>

        <p class="skin-card-desc">{{ item.description || '—' }}</p>

        <div class="skin-card-meta">
          <div v-if="item.active" class="skin-meta-row">
            <span class="skin-meta-label">{{ t('skin.activeBadge') }}</span>
            <span class="skin-meta-value">v{{ item.active.version }}</span>
          </div>
          <div v-if="item.pending" class="skin-meta-row">
            <span class="skin-meta-label">{{ t('skin.pendingBadge') }}</span>
            <span class="skin-meta-value">v{{ item.pending.version }} · {{ item.pending.submitted_at }}</span>
          </div>
          <div v-if="item.author || (item.pending || item.active)?.author" class="skin-meta-row">
            <span class="skin-meta-label">{{ t('skin.author') }}</span>
            <span class="skin-meta-value">{{ item.author }}</span>
          </div>
        </div>

        <div class="skin-card-actions">
          <el-button
            v-if="item.has_pending"
            type="primary"
            size="small"
            @click="openPreview(item, 'pending')"
          >
            {{ t('skin.previewPending') }}
          </el-button>
          <el-button
            v-if="item.has_active"
            size="small"
            :type="item.has_pending ? 'default' : 'primary'"
            @click="openPreview(item, 'active')"
          >
            {{ t('skin.preview') }}
          </el-button>
          <el-button
            v-if="isAdmin && item.has_active && !item.is_active"
            size="small"
            :loading="actingId === item.id"
            @click="applySkin(item)"
          >
            {{ t('skin.apply') }}
          </el-button>
          <el-button
            v-if="isAdmin"
            size="small"
            type="danger"
            plain
            :loading="actingId === item.id"
            @click="removeSkin(item)"
          >
            {{ t('skin.delete') }}
          </el-button>
        </div>
      </div>
    </div>

    <el-dialog v-model="backupVisible" :title="t('skin.backupTitle')" width="min(460px, calc(100vw - 32px))" append-to-body>
      <el-form label-position="top">
        <el-form-item :label="t('skin.backupDir')">
          <FolderSelect v-model="backupDir" :placeholder="t('skin.backupDirPlaceholder')" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="backupVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="backupLoading" :disabled="!backupDir" @click="doBackup">
          {{ t('skin.backupConfirm') }}
        </el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="restoreVisible" :title="t('skin.restoreTitle')" width="min(560px, calc(100vw - 32px))" append-to-body>
      <el-form label-position="top">
        <el-form-item :label="t('skin.restoreFile')">
          <FileSelect v-model="restoreFile" :placeholder="t('skin.restoreFilePlaceholder')" />
        </el-form-item>
      </el-form>
      <div v-if="inspectLoading" class="skin-dialog-hint">{{ t('skin.restoreLoading') }}</div>
      <template v-else-if="restoreSkins.length > 0">
        <div class="skin-restore-label">{{ t('skin.restoreChoose') }}</div>
        <el-checkbox-group v-model="restoreIds" class="skin-restore-list">
          <el-checkbox v-for="item in restoreSkins" :key="item.id" :label="item.id">
            <span class="skin-restore-name">{{ item.name }}</span>
            <span class="skin-restore-meta">v{{ item.version }}<template v-if="item.author"> · {{ item.author }}</template><template v-if="item.exists"> · {{ t('skin.restoreExists') }}</template></span>
          </el-checkbox>
        </el-checkbox-group>
      </template>
      <div v-else-if="restoreFile" class="skin-dialog-hint">{{ t('skin.restoreNoSkins') }}</div>
      <template #footer>
        <el-button @click="restoreVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="restoreLoading" :disabled="restoreIds.length === 0" @click="doRestore">
          {{ t('skin.restoreConfirm') }}
        </el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Download, FolderOpened, RefreshLeft, Upload } from '@element-plus/icons-vue'
import {
  activateSkin,
  backupAllSkins,
  deleteSkin,
  exportSkinArchive,
  importSkinArchive,
  inspectSkinBackup,
  listSkins,
  restoreSkinArchive,
  type SkinBackupArchiveSkin,
  type SkinSummary,
} from '@/api/skins'
import FileSelect from '@/components/FileSelect.vue'
import FolderSelect from '@/components/FolderSelect.vue'
import { useUserStore } from '@/stores/user'
import { useSkinStore } from '@/stores/skin'

const { t, te } = useI18n()
const router = useRouter()
const userStore = useUserStore()
const skinStore = useSkinStore()

const items = ref<SkinSummary[]>([])
const current = ref<string | null>(null)
const loading = ref(false)
const actingId = ref('')
const importInput = ref<HTMLInputElement>()
const backupVisible = ref(false)
const backupDir = ref('')
const backupLoading = ref(false)
const restoreVisible = ref(false)
const restoreFile = ref('')
const restoreSkins = ref<SkinBackupArchiveSkin[]>([])
const restoreIds = ref<string[]>([])
const inspectLoading = ref(false)
const restoreLoading = ref(false)
let inspectSeq = 0

const isAdmin = computed(() => !!userStore.user?.is_admin)
const restoreHasExisting = computed(() => restoreSkins.value.some(item => item.exists && restoreIds.value.includes(item.id)))

async function load(): Promise<void> {
  loading.value = true
  try {
    items.value = await listSkins()
    current.value = items.value.find(item => item.is_active)?.id || null
  } catch {
    items.value = []
    current.value = null
  } finally {
    loading.value = false
  }
}

function openPreview(item: SkinSummary, target: 'pending' | 'active'): void {
  router.push({
    path: `/skins/preview/${encodeURIComponent(item.id)}`,
    query: { target },
  })
}

async function applySkin(item: SkinSummary): Promise<void> {
  actingId.value = item.id
  try {
    await activateSkin(item.id)
    ElMessage.success(t('skin.activated'))
    await load()
    void skinStore.applyActiveSkin(true)
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    actingId.value = ''
  }
}

async function resetDefault(): Promise<void> {
  actingId.value = '__reset__'
  try {
    await ElMessageBox.confirm(t('skin.resetDefault'), t('common.confirm'), { type: 'warning' })
    await activateSkin('')
    ElMessage.success(t('skin.deactivated'))
    await load()
    void skinStore.applyActiveSkin(true)
  } catch {
    // 取消或错误提示由统一请求层处理
  } finally {
    actingId.value = ''
  }
}

async function removeSkin(item: SkinSummary): Promise<void> {
  try {
    await ElMessageBox.confirm(t('skin.deleteConfirm', { name: item.name }), t('common.confirm'), { type: 'warning' })
  } catch {
    return
  }
  actingId.value = item.id
  try {
    await deleteSkin(item.id)
    ElMessage.success(t('skin.deleted'))
    await load()
    void skinStore.applyActiveSkin(true)
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    actingId.value = ''
  }
}

async function exportSkins(): Promise<void> {
  try {
    const blob = await exportSkinArchive()
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = 'skins.zip'
    a.click()
    URL.revokeObjectURL(url)
  } catch {
    ElMessage.error(t('skin.exportFailed'))
  }
}

async function importSkins(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  try {
    const result = await importSkinArchive(file)
    ElMessage.success(t('skin.importDone', { count: result.count }))
    await load()
  } catch (error: any) {
    const code = String(error?.message || 'SKIN_IMPORT_FAILED')
    ElMessage.error(te(`errors.${code}`) ? t(`errors.${code}`) : t('skin.importFailed'))
  }
  input.value = ''
}

function openBackup(): void {
  backupDir.value = ''
  backupVisible.value = true
}

async function doBackup(): Promise<void> {
  if (!backupDir.value) return
  backupLoading.value = true
  try {
    const result = await backupAllSkins(backupDir.value)
    ElMessage.success(t('skin.backupDone', { count: result.count, file: result.file }))
    backupVisible.value = false
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    backupLoading.value = false
  }
}

function openRestore(): void {
  inspectSeq += 1
  restoreFile.value = ''
  restoreSkins.value = []
  restoreIds.value = []
  inspectLoading.value = false
  restoreVisible.value = true
}

watch(restoreFile, async (path) => {
  const seq = ++inspectSeq
  restoreSkins.value = []
  restoreIds.value = []
  inspectLoading.value = false
  if (!path) return
  inspectLoading.value = true
  try {
    const result = await inspectSkinBackup(path)
    if (seq !== inspectSeq) return
    restoreSkins.value = result.skins
    restoreIds.value = result.skins.map(item => item.id)
  } catch {
    if (seq === inspectSeq) restoreSkins.value = []
  } finally {
    if (seq === inspectSeq) inspectLoading.value = false
  }
})

async function doRestore(): Promise<void> {
  if (restoreIds.value.length === 0) return
  if (restoreHasExisting.value) {
    try {
      await ElMessageBox.confirm(t('skin.restoreOverwriteConfirm'), t('common.confirm'), { type: 'warning' })
    } catch {
      return
    }
  }
  restoreLoading.value = true
  try {
    const result = await restoreSkinArchive(restoreFile.value, restoreIds.value, true)
    ElMessage.success(t('skin.restoreDone', { count: result.restored.length }))
    restoreVisible.value = false
    restoreSkins.value = []
    restoreIds.value = []
    await load()
    void skinStore.applyActiveSkin(true)
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    restoreLoading.value = false
  }
}

onMounted(() => {
  void load()
})
</script>

<style scoped>
.skin-center {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 22px 24px 32px;
  color: var(--text-primary, #1f2937);
}

.skin-center-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 20px;
}

.skin-center-title {
  margin: 0 0 6px;
  font-size: 20px;
  font-weight: 600;
  color: var(--text-primary, #1f2937);
}

.skin-center-subtitle {
  margin: 0;
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-secondary, #6b7280);
}

.skin-center-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
}

.skin-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 16px;
}

.skin-toolbar .el-button {
  margin-left: 0;
}

.skin-hidden-input {
  display: none;
}

.skin-dialog-hint {
  font-size: 12px;
  line-height: 1.6;
  color: var(--text-secondary, #6b7280);
}

.skin-dialog-hint.warn {
  color: var(--el-color-warning, #e6a23c);
}

.skin-restore-label {
  margin: 4px 0 8px;
  font-size: 13px;
  color: var(--text-primary, #1f2937);
}

.skin-restore-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-bottom: 8px;
  max-height: 300px;
  overflow: auto;
}

.skin-restore-name {
  color: var(--text-primary, #1f2937);
}

.skin-restore-meta {
  margin-left: 8px;
  font-size: 12px;
  color: var(--text-secondary, #6b7280);
}

.skin-loading,
.skin-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  min-height: 260px;
  color: var(--text-secondary, #6b7280);
  font-size: 14px;
}

.skin-loading {
  flex-direction: row;
}

.skin-loading-spinner {
  width: 20px;
  height: 20px;
  border: 2px solid var(--border-light, rgba(127, 127, 127, 0.2));
  border-top-color: var(--el-color-primary, #409eff);
  border-radius: 50%;
  animation: skin-spin 0.8s linear infinite;
}

@keyframes skin-spin {
  to { transform: rotate(360deg); }
}

.skin-empty-title {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary, #1f2937);
}

.skin-empty-hint {
  margin: 0;
  font-size: 13px;
}

.skin-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
  gap: 16px;
}

.skin-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 18px;
  border-radius: 14px;
  background: var(--bg-secondary, rgba(127, 127, 127, 0.08));
  border: 1px solid var(--border-light, rgba(127, 127, 127, 0.18));
  transition: border-color 0.18s ease, transform 0.18s ease;
}

.skin-card.is-active {
  border-color: var(--el-color-primary, #409eff);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--el-color-primary, #409eff) 35%, transparent);
}

.skin-card-top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.skin-card-name-wrap {
  min-width: 0;
}

.skin-card-name {
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary, #1f2937);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.skin-card-id {
  margin-top: 3px;
  font-size: 11px;
  color: var(--text-muted, #9ca3af);
}

.skin-card-tags {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
}

.skin-card-desc {
  margin: 0;
  min-height: 40px;
  font-size: 13px;
  line-height: 1.55;
  color: var(--text-secondary, #6b7280);
}

.skin-card-meta {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 10px 12px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--bg-primary, #fff) 55%, transparent);
}

.skin-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  font-size: 12px;
}

.skin-meta-label {
  color: var(--text-muted, #9ca3af);
  flex-shrink: 0;
}

.skin-meta-value {
  color: var(--text-primary, #1f2937);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.skin-card-actions {
  display: flex;
  flex-wrap: nowrap;
  gap: 6px;
  margin-top: auto;
}

.skin-card-actions .el-button {
  margin-left: 0;
  padding-left: 8px;
  padding-right: 8px;
  white-space: nowrap;
}
</style>