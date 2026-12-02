<template>
  <div class="auth-page">
    <div v-if="loading" class="auth-state">
      <el-icon class="state-icon is-loading"><Loading /></el-icon>
      <p>{{ t('aiOpen.authorizeLoading') }}</p>
    </div>

    <div v-else-if="loadError" class="auth-state auth-state-error">
      <div class="state-icon"><WarningFilled /></div>
      <h2>{{ t('aiOpen.authorizeInvalid') }}</h2>
      <p>{{ t('aiOpen.authorizeInvalidDesc') }}</p>
      <el-button type="primary" @click="goManage">{{ t('aiOpen.authorizeBackManage') }}</el-button>
    </div>

    <div v-else class="auth-shell">
      <aside class="auth-aside">
        <div class="brand-row">
          <div class="brand-mark"><el-icon><FolderOpened /></el-icon></div>
          <span class="brand-name">BrookFile</span>
        </div>

        <h1>{{ t('aiOpen.authorizeLead') }}</h1>

        <div class="request-summary">
          <div class="summary-name">{{ clientName || '—' }}</div>
          <div class="summary-meta">
            <span>{{ t('aiOpen.authorizeValidity') }}</span>
            <strong>{{ validityLabel }}</strong>
          </div>
        </div>
      </aside>

      <main class="auth-panel">
        <header class="panel-header">
          <div>
            <div class="panel-eyebrow">{{ t('aiOpen.authorizeAccessConfig') }}</div>
            <h2>{{ t('aiOpen.authorizeConfigTitle') }}</h2>
          </div>
          <el-button text class="back-link" @click="goManage">
            <el-icon><ArrowLeft /></el-icon>
            {{ t('aiOpen.authorizeBackManage') }}
          </el-button>
        </header>

        <div class="panel-scroll">
        <section class="panel-section">
          <div class="section-head">
            <span class="section-num">01</span>
            <div>
              <h3>{{ t('aiOpen.authorizeClientSection') }}</h3>
            </div>
          </div>
          <div class="field-grid">
            <label class="field">
              <span>{{ t('aiOpen.authorizeName') }}</span>
              <el-input v-model="clientName" maxlength="64" />
            </label>
            <label class="field">
              <span>{{ t('aiOpen.authorizeValidity') }}</span>
              <el-select v-model="validity">
                <el-option :label="t('aiOpen.authorizePermanent')" :value="0" />
                <el-option :label="t('aiOpen.authorizeDays', { count: 7 })" :value="7" />
                <el-option :label="t('aiOpen.authorizeDays', { count: 30 })" :value="30" />
                <el-option :label="t('aiOpen.authorizeDays', { count: 90 })" :value="90" />
              </el-select>
            </label>
          </div>
        </section>

        <section class="panel-section">
          <div class="section-head section-head-row">
            <div class="section-head-main">
              <span class="section-num">02</span>
              <div>
                <h3>{{ t('aiOpen.authorizeDirsSection') }}</h3>
                <p class="scope-hint">{{ t('aiOpen.authorizeAccessFromAccount') }}</p>
              </div>
            </div>
          </div>

          <div v-if="dirs.length" class="dir-list">
            <div v-for="(row, index) in dirs" :key="row.path" class="dir-row readonly">
              <span class="dir-index">{{ index + 1 }}</span>
              <span class="dir-path-text">{{ row.path }}</span>
              <el-tag size="small" effect="plain" class="dir-perm-tag">
                {{ permissionLabel(row.permission) }}
              </el-tag>
            </div>
          </div>

          <div v-else class="dir-empty">
            <el-icon><FolderOpened /></el-icon>
            <div>
              <strong>{{ t('aiOpen.authorizeDirEmptyTitle') }}</strong>
            </div>
          </div>
        </section>

        <section class="panel-section">
          <div class="section-head">
            <span class="section-num">03</span>
            <div>
              <h3>{{ t('aiOpen.authorizeMemorySection') }}</h3>
              <p class="scope-hint">{{ t('aiOpen.authorizeAccessFromAccount') }}</p>
            </div>
          </div>

          <div class="memory-card">
            <div class="memory-icon"><el-icon><Notebook /></el-icon></div>
            <div class="memory-body">
              <span class="memory-label">{{ t('aiOpen.accessMemoryLabel') }}</span>
              <span class="memory-path">{{ memoryDir || t('aiOpen.authorizeMemoryEmpty') }}</span>
            </div>
          </div>
        </section>
        </div>

        <footer class="panel-footer">
          <div class="footer-actions">
            <el-button :disabled="submitting" @click="reject">{{ t('aiOpen.authorizeReject') }}</el-button>
            <el-button type="primary" :loading="submitting" @click="approve">
              {{ t('aiOpen.authorizeAgree') }}
            </el-button>
          </div>
        </footer>
      </main>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import {
  ArrowLeft, FolderOpened, Loading, Notebook, WarningFilled,
} from '@element-plus/icons-vue'
import { authorizeDevice, getAccess, getDeviceInfo, rejectDevice, type AccessDir } from '@/api/ai'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const code = ref('')
const clientName = ref('豆包工作')
/** 0 表示永久 */
const validity = ref(0)
const loading = ref(true)
const loadError = ref(false)
const submitting = ref(false)
const dirs = ref<AccessDir[]>([])
const memoryDir = ref('')
let accessTimer: ReturnType<typeof setInterval> | undefined

const validityLabel = computed(() =>
  validity.value === 0 ? t('aiOpen.authorizePermanent') : t('aiOpen.authorizeDays', { count: validity.value })
)

function permissionLabel(permission: string): string {
  const labels: Record<string, string> = {
    readonly: t('aiOpen.permissionReadonly'),
    readwrite: t('aiOpen.permissionReadwrite'),
    all: t('aiOpen.permissionAll'),
  }
  return labels[permission] || permission
}

async function refreshAccess(): Promise<void> {
  try {
    const data = await getAccess()
    dirs.value = data.dirs.map(d => ({ ...d }))
    memoryDir.value = data.memoryDir
  } catch {}
}

onMounted(async () => {
  const value = route.query.code
  code.value = typeof value === 'string' ? value : ''
  if (!code.value) {
    loading.value = false
    loadError.value = true
    return
  }
  try {
    const info = await getDeviceInfo(code.value)
    clientName.value = info.clientName || clientName.value
    await refreshAccess()
  } catch {
    loadError.value = true
  } finally {
    loading.value = false
  }
  // 账户里的 AI 访问范围变化后，授权页同步刷新，避免显示旧权限。
  accessTimer = setInterval(() => { void refreshAccess() }, 4000)
})

onUnmounted(() => {
  if (accessTimer) clearInterval(accessTimer)
})

function goManage(): void {
  router.push('/ai/manage')
}

async function approve(): Promise<void> {
  if (!code.value) {
    goManage()
    return
  }
  if (!clientName.value.trim()) {
    ElMessage.warning(t('aiOpen.authorizeNameRequired'))
    return
  }
  submitting.value = true
  try {
    await authorizeDevice(code.value, clientName.value.trim(), validity.value)
    ElMessage.success(t('aiOpen.authorizeDone'))
    goManage()
  } catch {} finally {
    submitting.value = false
  }
}

async function reject(): Promise<void> {
  if (code.value) {
    try { await rejectDevice(code.value) } catch {}
  }
  goManage()
}
</script>

<style scoped>
.auth-page {
  min-height: 100vh;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 32px 24px;
  background:
    radial-gradient(circle at 12% 16%, color-mix(in srgb, var(--el-color-primary) 12%, transparent), transparent 34%),
    radial-gradient(circle at 88% 82%, color-mix(in srgb, var(--el-color-primary) 8%, transparent), transparent 36%),
    var(--el-bg-color-page);
}

.auth-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
  width: min(460px, 100%);
  padding: 48px 32px;
  box-sizing: border-box;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 20px;
  background: var(--el-bg-color);
  color: var(--el-text-color-regular);
  text-align: center;
  box-shadow: var(--el-box-shadow-light);
}

.auth-state h2 {
  margin: 0;
  color: var(--el-text-color-primary);
}
.auth-state p {
  margin: 0;
  line-height: 1.7;
}
.state-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 52px;
  height: 52px;
  border-radius: 16px;
  background: var(--el-color-primary-light-9);
  color: var(--el-color-primary);
  font-size: 24px;
}
.auth-state-error .state-icon {
  background: var(--el-color-warning-light-9);
  color: var(--el-color-warning);
}

.auth-shell {
  display: grid;
  grid-template-columns: 340px minmax(0, 1fr);
  width: min(1120px, 100%);
  height: min(880px, calc(100vh - 64px));
  overflow: hidden;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 24px;
  background: var(--el-bg-color);
  box-shadow: 0 24px 80px color-mix(in srgb, var(--el-text-color-primary) 12%, transparent);
}

.auth-aside {
  position: relative;
  display: flex;
  flex-direction: column;
  padding: 36px 32px;
  overflow: hidden;
  color: #fff;
  background:
    radial-gradient(circle at 88% 8%, rgba(255, 255, 255, 0.18), transparent 30%),
    linear-gradient(155deg, #0f1f46 0%, #173f91 54%, #2563eb 100%);
}

.auth-aside::after {
  position: absolute;
  right: -80px;
  bottom: -100px;
  width: 260px;
  height: 260px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 50%;
  content: '';
}
.brand-row {
  display: flex;
  align-items: center;
  gap: 12px;
}
.brand-mark {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 11px;
  background: rgba(255, 255, 255, 0.14);
  font-size: 20px;
}
.brand-name {
  font-size: 17px;
  font-weight: 700;
  letter-spacing: 0.02em;
}
.auth-aside h1 {
  margin: 52px 0 0;
  font-size: clamp(26px, 2.4vw, 34px);
  line-height: 1.3;
  letter-spacing: -0.02em;
}
.request-summary {
  margin-top: 30px;
  padding: 18px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 16px;
  background: rgba(255, 255, 255, 0.08);
  backdrop-filter: blur(8px);
}
.summary-name {
  margin-top: 4px;
  overflow: hidden;
  font-size: 20px;
  font-weight: 650;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.summary-meta {
  display: flex;
  justify-content: space-between;
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid rgba(255, 255, 255, 0.12);
  color: rgba(255, 255, 255, 0.86);
  font-size: 12px;
}
.summary-meta strong {
  color: #fff;
  font-weight: 600;
}

.auth-panel {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
.panel-header {
  display: flex;
  flex: 0 0 auto;
  align-items: flex-start;
  justify-content: space-between;
  gap: 20px;
  padding: 32px 38px 0;
}
.panel-scroll {
  flex: 1;
  min-height: 0;
  padding: 0 38px;
  overflow-y: auto;
}
.panel-eyebrow {
  margin-bottom: 6px;
  color: var(--el-color-primary);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.14em;
  text-transform: uppercase;
}
.panel-header h2 {
  margin: 0;
  color: var(--el-text-color-primary);
  font-size: 22px;
  letter-spacing: -0.01em;
}
.back-link {
  flex-shrink: 0;
  color: var(--el-text-color-secondary);
}
.panel-section {
  padding: 24px 0 22px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.panel-section:last-child {
  border-bottom: 0;
}
.section-head {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  margin-bottom: 18px;
}
.section-head-row {
  justify-content: space-between;
}
.section-head-main {
  display: flex;
  align-items: flex-start;
  gap: 14px;
}
.section-num {
  display: flex;
  flex: 0 0 28px;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: 9px;
  background: var(--el-color-primary-light-9);
  color: var(--el-color-primary);
  font-size: 12px;
  font-weight: 700;
}
.section-head h3 {
  margin: 1px 0 0;
  color: var(--el-text-color-primary);
  font-size: 15px;
  font-weight: 650;
}
.field-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 16px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 8px;
  color: var(--el-text-color-regular);
  font-size: 12px;
  font-weight: 600;
}
.scope-hint {
  margin: 5px 0 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  font-weight: 400;
  line-height: 1.5;
}
.dir-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.dir-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  background: var(--el-fill-color-blank);
}
.dir-row.readonly {
  background: var(--el-fill-color-lighter);
}
.dir-index {
  display: flex;
  flex: 0 0 22px;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 7px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
  font-size: 11px;
}
.dir-path-text {
  flex: 1;
  min-width: 0;
  color: var(--el-text-color-primary);
  font-size: 13px;
  word-break: break-all;
}
.dir-perm-tag {
  flex: 0 0 auto;
}
.dir-empty {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 20px;
  border: 1px dashed var(--el-border-color);
  border-radius: 12px;
  color: var(--el-text-color-secondary);
  background: var(--el-fill-color-lighter);
}
.dir-empty > .el-icon {
  color: var(--el-color-primary);
  font-size: 22px;
}
.dir-empty strong {
  display: block;
  color: var(--el-text-color-regular);
  font-size: 12px;
}
.memory-card {
  position: relative;
  display: flex;
  gap: 14px;
  padding: 18px;
  border: 1px solid var(--el-color-primary-light-8);
  border-radius: 14px;
  background: var(--el-color-primary-light-9);
}
.memory-icon {
  display: flex;
  flex: 0 0 38px;
  align-items: center;
  justify-content: center;
  width: 38px;
  height: 38px;
  border-radius: 11px;
  background: var(--el-bg-color);
  color: var(--el-color-primary);
  font-size: 19px;
}
.memory-body {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}
.memory-label {
  color: var(--el-text-color-primary);
  font-size: 12px;
  font-weight: 650;
}
.memory-path {
  color: var(--el-text-color-regular);
  font-size: 13px;
  line-height: 1.5;
  word-break: break-all;
}
.panel-footer {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: flex-end;
  gap: 20px;
  padding: 16px 38px 22px;
  border-top: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  box-shadow: 0 -10px 24px color-mix(in srgb, var(--el-text-color-primary) 4%, transparent);
}
.footer-actions {
  display: flex;
  flex: 0 0 auto;
  gap: 10px;
}

@media (max-width: 900px) {
  .auth-page {
    align-items: flex-start;
    padding: 16px;
  }
  .auth-shell {
    grid-template-columns: minmax(0, 1fr);
    height: auto;
  }
  .auth-aside {
    padding: 26px;
  }
  .auth-panel {
    overflow: visible;
  }
  .panel-header {
    padding: 24px 24px 0;
  }
  .panel-scroll {
    padding: 0 24px;
    overflow: visible;
  }
  .panel-footer {
    padding: 16px 24px 24px;
  }
  .field-grid {
    grid-template-columns: minmax(0, 1fr);
  }
  .dir-row.readonly {
    padding: 12px;
  }
  .dir-path-text {
    font-size: 12px;
  }
  .memory-card {
    padding: 14px;
  }
  .panel-footer {
    align-items: stretch;
    flex-direction: column;
  }
  .footer-actions {
    justify-content: flex-end;
  }
  .footer-actions .el-button {
    flex: 1;
  }
}
</style>
