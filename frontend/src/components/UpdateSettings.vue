<template>
  <div class="update-wrap">
    <div class="update-section">
      <div class="version-row">
        <span class="label">{{ t('update.currentVersion') }}</span>
        <span class="version-value">v{{ currentVersion || '-' }}</span>
        <span v-if="platform" class="platform-tag">{{ platform }}</span>
      </div>

      <div class="action-row">
        <el-button :loading="checking" :disabled="isRunning" @click="checkForUpdate">
          {{ checking ? t('update.checking') : t('update.checkUpdate') }}
        </el-button>
        <el-button
          v-if="checked && hasUpdate"
          type="primary"
          :loading="isRunning"
          :disabled="isRunning"
          @click="startUpdate"
        >
          {{ isRunning ? t('update.updating') : t('update.updateNow') }}
        </el-button>
        <el-button
          v-if="isRunning && canCancel"
          type="danger"
          plain
          :loading="cancelling"
          :disabled="cancelling || !!status?.cancelling"
          @click="cancelUpdate"
        >
          {{ cancelling ? t('update.cancelling') : t('update.cancelUpdate') }}
        </el-button>
      </div>

      <el-alert v-if="checkError" :title="checkError" type="error" :closable="false" show-icon />
      <el-alert
        v-else-if="checked && hasUpdate"
        :title="t('update.updateAvailable', { version: latestVersion })"
        type="info"
        :closable="false"
        show-icon
      />
      <el-alert
        v-else-if="checked"
        :title="t('update.upToDate')"
        type="success"
        :closable="false"
        show-icon
      />

      <div v-if="checked && !checkError" class="meta-grid">
        <div class="meta-row">
          <span class="meta-label">{{ t('update.latestVersion') }}</span>
          <span class="meta-value">v{{ latestVersion }}</span>
        </div>
        <div v-if="publishedAt" class="meta-row">
          <span class="meta-label">{{ t('update.publishedAt') }}</span>
          <span class="meta-value">{{ formatDate(publishedAt) }}</span>
        </div>
        <div v-if="assetSize > 0" class="meta-row">
          <span class="meta-label">{{ t('update.packageSize') }}</span>
          <span class="meta-value">{{ formatBytes(assetSize) }}</span>
        </div>
        <div v-if="releaseUrl" class="meta-row">
          <span class="meta-label">{{ t('update.download') }}</span>
          <el-link type="primary" :href="releaseUrl" target="_blank" rel="noopener">
            {{ t('update.manualDownload') }}
          </el-link>
        </div>
      </div>

      <div v-if="isRunning || starting" class="progress-box">
        <div class="stage-text">{{ currentStageText }}</div>
        <div v-if="retryHint" class="restart-hint">{{ retryHint }}</div>
        <div v-if="showProgressBar" class="progress-row">
          <div class="progress-track">
            <el-progress :percentage="progressPercent" :stroke-width="10" :show-text="false" />
          </div>
          <span class="progress-percent">{{ progressPercent }}%</span>
        </div>
        <div v-if="showProgressBar" class="progress-bytes">
          {{ formatBytes(status?.downloaded_bytes || 0) }} / {{ formatBytes(status?.total_bytes || 0) }}
        </div>
        <div v-if="isReconnecting || status?.stage === 'restarting'" class="restart-hint">
          {{ isReconnecting ? t('update.reconnectHint') : t('update.restartingHint') }}
        </div>
      </div>

      <el-alert
        v-if="actionError"
        :title="actionErrorText"
        :type="actionError === 'permission' ? 'warning' : 'error'"
        :closable="false"
        show-icon
      />
      <div v-if="showManualHint" class="manual-row">
        <el-link v-if="releaseUrl" type="primary" :href="releaseUrl" target="_blank" rel="noopener">
          {{ t('update.manualDownload') }}
        </el-link>
        <span v-else class="manual-tip">{{ t('update.manualDownloadTip') }}</span>
      </div>
      <el-alert
        v-if="!actionError && !isRunning && !starting && lastResultBanner"
        :title="lastResultBanner.text"
        :type="lastResultBanner.type"
        :closable="false"
        show-icon
      />

      <div v-if="changelog.length" class="changelog">
        <div class="section-title">{{ t('update.releaseNotes') }}</div>
        <div v-for="entry in changelog" :key="entry.version" class="changelog-entry">
          <div class="changelog-head">
            <span class="changelog-version">v{{ entry.version }}</span>
            <span v-if="entry.date" class="changelog-date">{{ formatDate(entry.date) }}</span>
          </div>
          <ul class="changelog-list">
            <li v-for="(change, index) in changelogChanges(entry)" :key="index">{{ change }}</li>
          </ul>
        </div>
      </div>
    </div>

    <div class="update-section">
      <div class="section-title">{{ t('update.proxy') }}</div>
      <div class="proxy-row">
        <el-switch v-model="proxyEnabled" />
        <span>{{ t('update.proxyEnabled') }}</span>
      </div>
      <el-input
        v-model="proxyUrl"
        :placeholder="t('update.proxyPlaceholder')"
        :disabled="!proxyEnabled"
        clearable
      />
      <div class="proxy-tip">{{ t('update.proxyTip') }}</div>
      <div class="proxy-actions">
        <el-button :loading="proxySaving" @click="saveProxy">{{ t('update.saveProxy') }}</el-button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import {
  cancelSystemUpdate,
  checkSystemUpdate,
  getUpdateProxy,
  getUpdateStatus,
  saveUpdateProxy,
  startSystemUpdate,
  type UpdateChangelogEntry,
  type UpdateStatusResponse,
} from '@/api/system'

const { t, te, locale } = useI18n()

const checking = ref(false)
const starting = ref(false)
const cancelling = ref(false)
const isReconnecting = ref(false)
const currentVersion = ref('')
const platform = ref('')
const latestVersion = ref('')
const hasUpdate = ref(false)
const checked = ref(false)
const publishedAt = ref('')
const releaseUrl = ref('')
const changelog = ref<UpdateChangelogEntry[]>([])

function changelogChanges(entry: UpdateChangelogEntry): string[] {
  if (locale.value === 'en') return entry.changes_en?.length ? entry.changes_en : entry.changes
  return entry.changes?.length ? entry.changes : entry.changes_en || []
}
const assetSize = ref(0)
const checkError = ref('')
const actionError = ref('')
const status = ref<UpdateStatusResponse | null>(null)

const proxyEnabled = ref(false)
const proxyUrl = ref('')
const proxySaving = ref(false)

let pollTimer: number | undefined
let pollFailures = 0
let startFromVersion = ''
let restartStartedAt = 0

const isRunning = computed(() => starting.value || !!status.value?.running)

const cancellableStages = ['checking', 'downloading', 'verifying', 'extracting']

const currentStage = computed(() => {
  const stage = status.value?.stage || 'idle'
  if (starting.value && !status.value?.running) return 'checking'
  return stage
})

const canCancel = computed(() => cancellableStages.includes(currentStage.value))

const currentStageText = computed(() => {
  const key = `update.stages.${currentStage.value}`
  return te(key) ? t(key) : currentStage.value
})

const retryHint = computed(() => {
  const current = status.value
  if (!current || current.stage !== 'downloading' || current.download_attempt <= 1) return ''
  return t('update.retryHint', {
    attempt: current.download_attempt,
  })
})

const showProgressBar = computed(() => {
  const current = status.value
  if (!current?.running || current.total_bytes <= 0) return false
  return ['downloading', 'verifying', 'extracting', 'replacing', 'restarting'].includes(current.stage)
})

const progressPercent = computed(() => {
  const total = status.value?.total_bytes || 0
  if (total <= 0) return 0
  const downloaded = status.value?.downloaded_bytes || 0
  return Math.min(100, Math.round((downloaded / total) * 100))
})

const actionErrorText = computed(() => {
  if (actionError.value === 'permission') return t('update.permissionDenied')
  if (actionError.value === 'restart_timeout') return t('errors.UPDATE_RESTART_TIMEOUT')
  return errorText(actionError.value)
})

const showManualHint = computed(() => {
  if (actionError.value === 'permission') return true
  const result = status.value?.last_result
  return !actionError.value && result?.status === 'permission_denied'
})

const lastResultBanner = computed<{ type: 'success' | 'error' | 'warning' | 'info'; text: string } | null>(() => {
  const result = status.value?.last_result
  if (!result) return null
  if (result.status === 'success') {
    const version = result.version || status.value?.current_version || ''
    return { type: 'success', text: t('update.lastSuccess', { version }) }
  }
  if (result.status === 'cancelled') {
    return { type: 'info', text: t('update.lastCancelled') }
  }
  if (result.status === 'permission_denied' || result.fail_code === 'UPDATE_PERMISSION_DENIED') {
    return { type: 'warning', text: t('update.permissionDenied') }
  }
  return { type: 'error', text: `${t('update.genericFailed')}: ${errorText(result.fail_code || '')}` }
})

function applyStatus(res: UpdateStatusResponse): void {
  status.value = res
  currentVersion.value = res.current_version
  platform.value = res.platform
}

function extractCode(error: unknown, fallback: string): string {
  if (error instanceof Error && /^[A-Z0-9_]+$/.test(error.message)) return error.message
  return fallback
}

function errorText(code: string): string {
  if (!code) return t('update.genericFailed')
  const key = `errors.${code}`
  return te(key) ? t(key) : code
}

function formatDate(value: string): string {
  return value.replace('T', ' ').replace('Z', '').slice(0, 16)
}

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return '0 B'
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${bytes} B`
}

function stopPolling(): void {
  if (pollTimer !== undefined) {
    window.clearTimeout(pollTimer)
    pollTimer = undefined
  }
}

function schedulePoll(delay = 500): void {
  stopPolling()
  pollTimer = window.setTimeout(() => {
    void pollStatus()
  }, delay)
}

function beginPolling(): void {
  pollFailures = 0
  isReconnecting.value = false
  startFromVersion = currentVersion.value
  restartStartedAt = Date.now()
  schedulePoll(400)
}

async function pollStatus(): Promise<void> {
  try {
    const res = await getUpdateStatus()
    pollFailures = 0
    isReconnecting.value = false
    applyStatus(res)
    if (res.stage === 'cancelled') {
      starting.value = false
      cancelling.value = false
      actionError.value = ''
      stopPolling()
      ElMessage.info(t('update.updateCancelled'))
      return
    }
    if (res.cancelling) {
      cancelling.value = true
    }
    if (res.running) {
      schedulePoll()
      return
    }
    if (starting.value) {
      if (res.stage === 'failed' || res.fail_code) {
        const code = res.fail_code || res.last_result?.fail_code || 'UPDATE_INSTALL_FAILED'
        actionError.value = code === 'UPDATE_PERMISSION_DENIED' ? 'permission' : code
        starting.value = false
        cancelling.value = false
        stopPolling()
        return
      }
      if (res.last_result?.status === 'success' || res.current_version !== startFromVersion) {
        starting.value = false
        cancelling.value = false
        stopPolling()
        window.location.replace('/')
        return
      }
      if (Date.now() - restartStartedAt > 20000) {
        actionError.value = 'restart_timeout'
        starting.value = false
        cancelling.value = false
        stopPolling()
        return
      }
    }
    schedulePoll()
  } catch {
    pollFailures += 1
    isReconnecting.value = true
    if (pollFailures > 60) {
      actionError.value = 'restart_timeout'
      starting.value = false
      cancelling.value = false
      isReconnecting.value = false
      stopPolling()
      return
    }
    stopPolling()
    pollTimer = window.setTimeout(() => {
      void pollStatus()
    }, 1000)
  }
}

async function refreshStatus(): Promise<void> {
  try {
    const res = await getUpdateStatus()
    applyStatus(res)
  } catch {}
}

async function checkForUpdate(): Promise<void> {
  checking.value = true
  checkError.value = ''
  try {
    const res = await checkSystemUpdate()
    currentVersion.value = res.current_version
    platform.value = res.platform
    latestVersion.value = res.latest_version
    hasUpdate.value = res.has_update
    publishedAt.value = res.published_at || ''
    releaseUrl.value = res.release_url || ''
    changelog.value = res.changelog || []
    assetSize.value = res.asset_size || 0
    checked.value = true
    actionError.value = ''
  } catch (error) {
    checkError.value = errorText(extractCode(error, 'UPDATE_CHECK_FAILED'))
  } finally {
    checking.value = false
  }
}

async function startUpdate(): Promise<void> {
  actionError.value = ''
  cancelling.value = false
  starting.value = true
  checkError.value = ''
  try {
    await startSystemUpdate()
    beginPolling()
  } catch (error) {
    const code = extractCode(error, 'UPDATE_INSTALL_FAILED')
    if (code === 'UPDATE_CANCELLED') {
      starting.value = false
      cancelling.value = false
      actionError.value = ''
      ElMessage.info(t('update.updateCancelled'))
      await refreshStatus()
      return
    }
    if (code === 'UPDATE_IN_PROGRESS') {
      starting.value = true
      beginPolling()
      return
    }
    starting.value = false
    cancelling.value = false
    actionError.value = code === 'UPDATE_PERMISSION_DENIED' ? 'permission' : code
    if (code === 'UPDATE_NOT_AVAILABLE') hasUpdate.value = false
    await refreshStatus()
  }
}

async function cancelUpdate(): Promise<void> {
  if (cancelling.value) return
  cancelling.value = true
  try {
    await cancelSystemUpdate()
    actionError.value = ''
    schedulePoll(150)
  } catch (error) {
    cancelling.value = false
    const code = extractCode(error, 'UPDATE_CANCEL_FAILED')
    if (code === 'UPDATE_CANCEL_TOO_LATE') {
      ElMessage.warning(errorText(code))
    } else if (code === 'UPDATE_NOT_RUNNING') {
      await refreshStatus()
    } else {
      ElMessage.error(errorText(code))
    }
  }
}

async function loadInitial(): Promise<void> {
  try {
    const res = await getUpdateStatus()
    applyStatus(res)
    currentVersion.value = res.current_version
    platform.value = res.platform
    if (res.running) {
      starting.value = true
      if (res.cancelling) cancelling.value = true
      beginPolling()
    }
  } catch {}
  try {
    const proxy = await getUpdateProxy()
    proxyEnabled.value = proxy.enabled
    proxyUrl.value = proxy.proxy_url
  } catch {}
}

async function saveProxy(): Promise<void> {
  proxySaving.value = true
  try {
    const res = await saveUpdateProxy({ enabled: proxyEnabled.value, proxy_url: proxyUrl.value })
    proxyEnabled.value = res.enabled
    proxyUrl.value = res.proxy_url
    ElMessage.success(t('update.proxySaved'))
  } catch (error) {
    ElMessage.error(errorText(extractCode(error, 'UPDATE_PROXY_INVALID')))
  } finally {
    proxySaving.value = false
  }
}

onMounted(() => {
  void loadInitial()
})

onUnmounted(() => {
  stopPolling()
})
</script>

<style scoped>
.update-wrap {
  width: 100%;
  max-width: 520px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 20px;
  padding-bottom: 12px;
}

.update-section {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 18px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  background: var(--el-fill-color-blank);
  box-sizing: border-box;
}

.version-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  font-size: 14px;
}

.label {
  color: var(--el-text-color-secondary);
}

.version-value {
  font-weight: 700;
  font-size: 16px;
  color: var(--el-text-color-primary);
}

.platform-tag {
  font-size: 12px;
  padding: 2px 8px;
  border-radius: 999px;
  color: var(--el-text-color-secondary);
  background: var(--el-fill-color-light);
}

.action-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
}

.action-row :deep(.el-button + .el-button) {
  margin-left: 0;
}

.meta-grid {
  display: flex;
  flex-direction: column;
  gap: 8px;
  font-size: 13px;
}

.meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.meta-label {
  color: var(--el-text-color-secondary);
}

.meta-value {
  color: var(--el-text-color-primary);
}

.progress-box {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  border-radius: 8px;
  background: var(--el-fill-color-light);
}

.stage-text {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.progress-row {
  display: flex;
  align-items: center;
  gap: 12px;
}

.progress-track {
  flex: 1;
  min-width: 0;
}

.progress-percent {
  flex: 0 0 auto;
  min-width: 40px;
  text-align: right;
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  font-variant-numeric: tabular-nums;
}

.progress-bytes,
.restart-hint,
.manual-tip {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.manual-row {
  display: flex;
  align-items: center;
  font-size: 13px;
}

.section-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.changelog {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-top: 4px;
}

.changelog-entry {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.changelog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.changelog-version {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.changelog-date {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.changelog-list {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 13px;
  line-height: 1.55;
  color: var(--el-text-color-regular);
  word-break: break-word;
}

.proxy-row {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 13px;
  color: var(--el-text-color-primary);
}

.proxy-tip {
  font-size: 12px;
  line-height: 1.5;
  color: var(--el-text-color-secondary);
}

.proxy-actions {
  display: flex;
}

@media (max-width: 640px) {
  .update-wrap {
    gap: 12px;
    padding-bottom: 8px;
  }

  .update-section {
    padding: 12px;
    gap: 12px;
    border-radius: 10px;
  }

  .action-row {
    display: grid;
    grid-template-columns: 1fr;
    gap: 8px;
  }

  .action-row :deep(.el-button) {
    width: 100%;
    margin-left: 0;
  }

  .meta-row {
    gap: 4px 12px;
  }

  .progress-box {
    padding: 10px 12px;
  }

  .changelog-list {
    padding-left: 16px;
  }

  .proxy-actions :deep(.el-button) {
    width: 100%;
  }
}
</style>