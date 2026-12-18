<template>
  <div class="skin-preview-shell">
    <header class="skin-preview-toolbar">
      <div class="toolbar-left">
        <el-button text :icon="ArrowLeft" @click="goBack">{{ t('common.back') }}</el-button>
        <div class="toolbar-title-wrap">
          <span class="toolbar-title">{{ detail?.name || skinId }}</span>
          <span v-if="detail" class="toolbar-version">v{{ detail.version }}</span>
          <el-tag v-if="detail" size="small" :type="detail.target === 'pending' ? 'warning' : 'success'" effect="dark">
            {{ detail.target === 'pending' ? t('skin.pendingBadge') : t('skin.activeBadge') }}
          </el-tag>
          <el-tag v-if="detail?.is_active" size="small" type="primary" effect="plain">{{ t('skin.applied') }}</el-tag>
        </div>
      </div>

      <div class="toolbar-center">
        <el-radio-group v-model="device" size="small">
          <el-radio-button value="desktop">{{ t('skin.pcPreview') }}</el-radio-button>
          <el-radio-button value="mobile">{{ t('skin.mobilePreview') }}</el-radio-button>
        </el-radio-group>
        <el-radio-group v-model="theme" size="small">
          <el-radio-button value="dark">{{ t('skin.dark') }}</el-radio-button>
          <el-radio-button value="light">{{ t('skin.light') }}</el-radio-button>
          <el-radio-button value="ink">{{ t('skin.ink') }}</el-radio-button>
        </el-radio-group>
        <el-radio-group v-if="device === 'desktop'" v-model="dock" size="small">
          <el-radio-button value="windows">{{ t('skin.dockWindows') }}</el-radio-button>
          <el-radio-button value="mac">{{ t('skin.dockMac') }}</el-radio-button>
        </el-radio-group>
        <el-button text :icon="Refresh" :loading="loading" @click="refreshPreview">{{ t('skin.reload') }}</el-button>
      </div>

      <div class="toolbar-actions">
        <template v-if="detail">
          <el-button
            v-if="detail.has_pending && detail.target === 'active'"
            type="warning"
            plain
            size="small"
            @click="switchTarget('pending')"
          >
            {{ t('skin.previewPending') }}
          </el-button>
          <template v-if="detail.target === 'pending'">
            <el-button type="danger" plain size="small" :loading="acting" @click="rejectPending">
              {{ t('skin.rejectUpdate') }}
            </el-button>
            <el-button type="primary" size="small" :loading="acting" @click="confirmAndApply">
              {{ t('skin.confirmApply') }}
            </el-button>
          </template>
          <template v-else>
            <el-button v-if="!detail.is_active" type="primary" size="small" :loading="acting" @click="applyActive">
              {{ t('skin.apply') }}
            </el-button>
            <el-button v-else type="danger" plain size="small" :loading="acting" @click="resetDefault">
              {{ t('skin.resetDefault') }}
            </el-button>
          </template>
        </template>
      </div>
    </header>

    <div v-if="detail" class="skin-preview-hint" :class="{ pending: detail.target === 'pending' }">
      <span v-if="detail.target === 'pending'">{{ t('skin.pendingHint') }}</span>
      <span v-else>{{ t('skin.activeHint') }}</span>
      <span v-if="detail.description" class="hint-desc">{{ detail.description }}</span>
    </div>

    <div ref="bodyRef" class="skin-preview-body" :class="{ 'is-mobile': device === 'mobile' }">
      <div v-if="loading && !detail" class="preview-state">
        <span class="preview-spinner"></span>
        <span>{{ t('skin.loading') }}</span>
      </div>
      <div v-else-if="error" class="preview-state preview-error">
        <span>{{ t('skin.previewLoadFailed') }}</span>
        <el-button size="small" type="primary" @click="loadDetail">{{ t('skin.retry') }}</el-button>
      </div>
      <div v-else-if="detail" class="skin-preview-stage" :class="`stage-${device}`">
        <div v-if="device === 'desktop'" class="preview-frame preview-frame--desktop" :style="desktopFrameBoxStyle">
          <div class="preview-iframe-stage">
            <iframe
              class="preview-iframe preview-iframe--desktop"
              :src="frameSrc"
              :style="desktopFrameStyle"
              title="skin preview"
              @load="onFrameLoad"
            />
          </div>
          <div v-if="frameLoading" class="preview-frame-loading">
            <span class="preview-spinner"></span>
          </div>
        </div>

        <div v-else class="preview-frame preview-frame--mobile">
          <div class="preview-phone">
            <div class="preview-phone-status">
              <span>09:41</span>
              <span>5G · 100%</span>
            </div>
            <div class="preview-phone-home">
              <iframe
                class="preview-iframe preview-iframe--mobile"
                :src="frameSrc"
                title="skin preview"
                @load="onFrameLoad"
              />
              <div v-if="frameLoading" class="preview-frame-loading">
                <span class="preview-spinner"></span>
              </div>
              <div class="preview-interaction-shield" aria-hidden="true"></div>
            </div>
            <div class="preview-phone-bar"></div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { ArrowLeft, Refresh } from '@element-plus/icons-vue'
import {
  acceptSkinPending,
  activateSkin,
  getSkinDetail,
  rejectSkinPending,
  type SkinDetail,
} from '@/api/skins'

const route = useRoute()
const router = useRouter()
const { t } = useI18n()

const detail = ref<SkinDetail | null>(null)
const loading = ref(false)
const acting = ref(false)
const error = ref(false)
const frameLoading = ref(true)
const reloadKey = ref(0)
const bodyRef = ref<HTMLElement | null>(null)
const viewportW = ref(typeof window !== 'undefined' ? window.innerWidth : 1440)
const viewportH = ref(typeof window !== 'undefined' ? window.innerHeight : 900)
const desktopScale = ref(1)

const skinId = computed(() => String(route.params.id ?? ''))
const target = computed(() => (typeof route.query.target === 'string' ? route.query.target : ''))
const device = ref<'desktop' | 'mobile'>(route.query.device === 'mobile' ? 'mobile' : 'desktop')
const theme = ref<'dark' | 'light' | 'ink'>(
  route.query.theme === 'light' ? 'light' : route.query.theme === 'ink' ? 'ink' : 'dark',
)
const dock = ref<'windows' | 'mac'>(route.query.dock === 'mac' ? 'mac' : 'windows')

const frameSrc = computed(() => {
  if (!detail.value) return 'about:blank'
  const path = device.value === 'mobile' ? '/skin-render/mobile/home' : '/skin-render/desktop'
  const params = new URLSearchParams({
    __skin_id: detail.value.id,
    __skin_target: detail.value.target,
    __skin_theme: theme.value,
    __skin_dock: dock.value,
    __skin_r: String(reloadKey.value),
  })
  return `${path}?${params.toString()}`
})

const desktopFrameStyle = computed(() => ({
  width: `${viewportW.value}px`,
  height: `${viewportH.value}px`,
  transform: `translate(-50%, -50%) scale(${desktopScale.value})`,
}))

const desktopFrameBoxStyle = computed(() => ({
  width: `${Math.round(viewportW.value * desktopScale.value + 20)}px`,
  height: `${Math.round(viewportH.value * desktopScale.value + 20)}px`,
}))

let stageObserver: ResizeObserver | null = null

function syncQuery(): void {
  const nextQuery = {
    ...route.query,
    target: detail.value?.target || target.value || undefined,
    device: device.value,
    theme: theme.value,
    dock: dock.value,
  }
  router.replace({ query: nextQuery }).catch(() => {})
}

function updateScale(): void {
  viewportW.value = window.innerWidth
  viewportH.value = window.innerHeight
  const body = bodyRef.value
  if (!body) return
  const style = getComputedStyle(body)
  const availableW = body.clientWidth
    - parseFloat(style.paddingLeft || '0')
    - parseFloat(style.paddingRight || '0')
    - 20
  const availableH = body.clientHeight
    - parseFloat(style.paddingTop || '0')
    - parseFloat(style.paddingBottom || '0')
    - 20
  const next = Math.min(availableW / viewportW.value, availableH / viewportH.value)
  desktopScale.value = next > 0 ? next : 1
}

function setupStageObserver(): void {
  stageObserver?.disconnect()
  stageObserver = null
  if (bodyRef.value) {
    stageObserver = new ResizeObserver(() => updateScale())
    stageObserver.observe(bodyRef.value)
  }
  updateScale()
}

function onFrameLoad(): void {
  frameLoading.value = false
  updateScale()
}

async function loadDetail(): Promise<void> {
  if (!skinId.value) {
    error.value = true
    return
  }
  loading.value = true
  error.value = false
  try {
    const data = await getSkinDetail(skinId.value, target.value)
    frameLoading.value = true
    detail.value = data
    loading.value = false
    await nextTick()
    setupStageObserver()
  } catch {
    loading.value = false
    error.value = true
  }
}

async function refreshPreview(): Promise<void> {
  reloadKey.value += 1
  await loadDetail()
}

async function switchTarget(nextTarget: 'pending' | 'active'): Promise<void> {
  await router.replace({ query: { ...route.query, target: nextTarget } })
}

async function confirmAndApply(): Promise<void> {
  if (!detail.value) return
  acting.value = true
  try {
    await acceptSkinPending(detail.value.id)
    await activateSkin(detail.value.id)
    ElMessage.success(t('skin.acceptedApplied'))
    await router.push('/home')
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    acting.value = false
  }
}

async function rejectPending(): Promise<void> {
  if (!detail.value) return
  acting.value = true
  try {
    await rejectSkinPending(detail.value.id)
    ElMessage.success(t('skin.rejected'))
    await router.push('/skins')
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    acting.value = false
  }
}

async function applyActive(): Promise<void> {
  if (!detail.value) return
  acting.value = true
  try {
    await activateSkin(detail.value.id)
    ElMessage.success(t('skin.activated'))
    await router.push('/home')
  } catch {
    // 错误提示由统一请求层处理
  } finally {
    acting.value = false
  }
}

async function resetDefault(): Promise<void> {
  acting.value = true
  try {
    await ElMessageBox.confirm(t('skin.resetDefault'), t('common.confirm'), { type: 'warning' })
    await activateSkin('')
    ElMessage.success(t('skin.deactivated'))
    await router.push('/home')
  } catch {
    // 取消或错误提示由统一请求层处理
  } finally {
    acting.value = false
  }
}

function goBack(): void {
  router.push('/skins')
}

watch([device, theme, dock], async () => {
  syncQuery()
  frameLoading.value = true
  await nextTick()
  setupStageObserver()
})

watch(() => route.query.target, () => {
  if (!loading.value) void loadDetail()
})

watch(detail, async () => {
  await nextTick()
  setupStageObserver()
})

onMounted(() => {
  window.addEventListener('resize', updateScale)
  void loadDetail()
})

onUnmounted(() => {
  window.removeEventListener('resize', updateScale)
  stageObserver?.disconnect()
  stageObserver = null
})
</script>

<style scoped>
.skin-preview-shell {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100vh;
  height: 100dvh;
  overflow: hidden;
  background: #0b0d12;
  color: #e6e8ee;
}

.skin-preview-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 56px;
  padding: 8px 18px;
  background: #12151d;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  flex-shrink: 0;
}

.toolbar-left,
.toolbar-center,
.toolbar-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.toolbar-left {
  flex: 1;
}

.toolbar-title-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.toolbar-title {
  font-size: 15px;
  font-weight: 600;
  color: #f4f5f8;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.toolbar-version {
  font-size: 12px;
  color: #9399a8;
}

.toolbar-actions {
  flex: 1;
  justify-content: flex-end;
}

.skin-preview-hint {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 7px 18px;
  font-size: 12px;
  color: #9fb4d8;
  background: rgba(56, 132, 255, 0.08);
  border-bottom: 1px solid rgba(255, 255, 255, 0.05);
  flex-shrink: 0;
}

.skin-preview-hint.pending {
  color: #ffd08a;
  background: rgba(255, 170, 46, 0.08);
}

.hint-desc {
  color: #8e95a6;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.skin-preview-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px 28px 28px;
  background:
    radial-gradient(circle at 50% 0%, rgba(64, 120, 255, 0.14), transparent 55%),
    #0b0d12;
}

.skin-preview-body.is-mobile {
  align-items: flex-start;
}

.preview-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  color: #a2a9b8;
  font-size: 14px;
}

.preview-spinner {
  width: 24px;
  height: 24px;
  border: 2px solid rgba(255, 255, 255, 0.15);
  border-top-color: #6aa7ff;
  border-radius: 50%;
  animation: preview-spin 0.8s linear infinite;
}

@keyframes preview-spin {
  to { transform: rotate(360deg); }
}

.skin-preview-stage {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  min-height: 100%;
}

.skin-preview-stage.stage-mobile {
  align-items: flex-start;
}

.preview-frame {
  position: relative;
  box-sizing: border-box;
}

.preview-frame--desktop {
  display: flex;
  width: min(1320px, 100%);
  height: min(820px, calc(100vh - 150px));
  min-height: 0;
  padding: 10px;
  border-radius: 18px;
  background: linear-gradient(145deg, #30343e, #151820);
  box-shadow: 0 30px 80px rgba(0, 0, 0, 0.55), 0 0 0 1px rgba(255, 255, 255, 0.08);
}

.preview-iframe-stage {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  border-radius: 10px;
  background: #0f0f12;
}

.preview-iframe {
  display: block;
  border: 0;
  background: #0f0f12;
}

.preview-iframe--desktop {
  position: absolute;
  left: 50%;
  top: 50%;
  transform-origin: center center;
}

.preview-frame--mobile {
  padding: 12px;
  border-radius: 42px;
  background: linear-gradient(145deg, #353a44, #15171e);
  box-shadow: 0 30px 80px rgba(0, 0, 0, 0.55), 0 0 0 1px rgba(255, 255, 255, 0.08);
}

.preview-phone {
  width: 390px;
  max-width: calc(100vw - 90px);
  height: 780px;
  max-height: calc(100vh - 180px);
  min-height: 560px;
  border-radius: 32px;
  overflow: hidden;
  background: #0f1117;
  display: flex;
  flex-direction: column;
  position: relative;
}

.preview-phone-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 22px 6px;
  font-size: 12px;
  font-weight: 600;
  color: rgba(255, 255, 255, 0.88);
  background: rgba(0, 0, 0, 0.22);
  flex-shrink: 0;
}

.preview-phone-home {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.preview-iframe--mobile {
  width: 100%;
  height: 100%;
}

.preview-phone-bar {
  width: 116px;
  height: 4px;
  border-radius: 3px;
  background: rgba(255, 255, 255, 0.32);
  margin: 6px auto 8px;
  flex-shrink: 0;
}

.preview-frame-loading {
  position: absolute;
  inset: 10px;
  z-index: 9;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 10px;
  background: rgba(11, 13, 18, 0.55);
}

.preview-frame--mobile .preview-frame-loading {
  inset: 0;
}

.preview-interaction-shield {
  position: absolute;
  inset: 10px;
  z-index: 8;
  border-radius: 10px;
}

.preview-phone-home .preview-interaction-shield {
  inset: 0;
  border-radius: 0;
}

@media (max-width: 760px) {
  .skin-preview-toolbar {
    flex-wrap: wrap;
    padding: 8px 10px;
  }

  .toolbar-center {
    order: 3;
    width: 100%;
    justify-content: center;
    flex-wrap: wrap;
  }

  .skin-preview-body {
    padding: 12px;
  }

  .preview-frame--desktop {
    height: 560px;
    min-height: 0;
  }
}
</style>