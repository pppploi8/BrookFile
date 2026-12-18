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
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { activateSkin, deleteSkin, listSkins, type SkinSummary } from '@/api/skins'
import { useUserStore } from '@/stores/user'
import { useSkinStore } from '@/stores/skin'

const { t } = useI18n()
const router = useRouter()
const userStore = useUserStore()
const skinStore = useSkinStore()

const items = ref<SkinSummary[]>([])
const current = ref<string | null>(null)
const loading = ref(false)
const actingId = ref('')

const isAdmin = computed(() => !!userStore.user?.is_admin)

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