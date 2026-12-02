<template>
  <div class="conn-page" :class="{ embedded }">
    <div v-if="list.length === 0" class="conn-empty">{{ t('aiOpen.connEmpty') }}</div>
    <div v-else class="conn-table">
      <div class="conn-head">
        <span>{{ t('aiOpen.connClient') }}</span>
        <span>{{ t('aiOpen.connExpiry') }}</span>
        <span>{{ t('aiOpen.connLastUsed') }}</span>
        <span></span>
      </div>
      <div v-for="conn in list" :key="conn.id" class="conn-row">
        <span class="conn-name">{{ conn.clientName }}</span>
        <span>{{ expiryLabel(conn) }}</span>
        <span>{{ conn.lastUsed }}</span>
        <span class="conn-actions">
          <el-link :underline="false" @click="openEdit(conn)">{{ t('aiOpen.connEdit') }}</el-link>
          <el-link type="danger" :underline="false" @click="remove(conn)">{{ t('aiOpen.connDelete') }}</el-link>
        </span>
      </div>
    </div>

    <el-drawer v-model="editVisible" :title="t('aiOpen.connEditTitle')" :size="drawerSize">
      <div v-if="editing">
        <div class="auth-field">
          <label>{{ t('aiOpen.connClient') }}</label>
          <span class="client-name">{{ editing.clientName }}</span>
        </div>

        <div class="auth-field">
          <label>{{ t('aiOpen.authorizeValidity') }}</label>
          <el-select v-model="editExpiry" class="field-input">
            <el-option :label="t('aiOpen.authorizePermanent')" :value="0" />
            <el-option :label="t('aiOpen.authorizeDays', { count: 7 })" :value="7" />
            <el-option :label="t('aiOpen.authorizeDays', { count: 30 })" :value="30" />
            <el-option :label="t('aiOpen.authorizeDays', { count: 90 })" :value="90" />
          </el-select>
        </div>
      </div>
      <template #footer>
        <div class="drawer-footer">
          <el-button @click="editVisible = false">{{ t('common.cancel') }}</el-button>
          <el-button type="primary" @click="saveEdit">{{ t('common.save') }}</el-button>
        </div>
      </template>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessageBox } from 'element-plus'
import { connectionsState, deleteConnection, listConnections, updateConnection, type Connection } from '@/api/ai'

defineProps<{ embedded?: boolean }>()

const { t } = useI18n()
const list = ref<Connection[]>(connectionsState.map(c => ({ ...c })))

const isMobile = ref(false)
const drawerSize = computed(() => (isMobile.value ? '100%' : '440px'))

function syncViewport(): void {
  isMobile.value = window.innerWidth <= 768
}

onMounted(async () => {
  syncViewport()
  window.addEventListener('resize', syncViewport)
  try {
    const items = await listConnections()
    list.value = items.map(c => ({ ...c }))
  } catch {}
})

onUnmounted(() => {
  window.removeEventListener('resize', syncViewport)
})

const editVisible = ref(false)
const editing = ref<Connection | null>(null)
/** 0 表示永久 */
const editExpiry = ref(0)

function expiryLabel(conn: Connection): string {
  return conn.expiresDays === null ? t('aiOpen.authorizePermanent') : t('aiOpen.authorizeDays', { count: conn.expiresDays })
}

function openEdit(conn: Connection): void {
  editing.value = conn
  editExpiry.value = conn.expiresDays ?? 0
  editVisible.value = true
}

async function saveEdit(): Promise<void> {
  if (!editing.value) return
  try {
    await updateConnection(editing.value.id, editExpiry.value === 0 ? null : editExpiry.value)
    editing.value.expiresDays = editExpiry.value === 0 ? null : editExpiry.value
    editVisible.value = false
  } catch {}
}

async function remove(conn: Connection): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.connDelete'), t('common.confirm'), { type: 'warning' })
    await deleteConnection(conn.id)
    list.value = list.value.filter(c => c.id !== conn.id)
  } catch {
    // 用户取消
  }
}
</script>

<style scoped>
.conn-page {
  height: 100%;
  padding: 20px 24px;
  box-sizing: border-box;
  overflow: hidden;
}
.conn-page.embedded {
  height: auto;
  padding: 0;
  overflow: visible;
}
.conn-table {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  overflow: hidden;
}
.conn-head, .conn-row {
  display: grid;
  grid-template-columns: 1.2fr 0.8fr 0.9fr 0.6fr;
  gap: 12px;
  align-items: center;
  padding: 12px 16px;
  font-size: 13px;
}
.conn-head {
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.conn-row {
  border-top: 1px solid var(--el-border-color-lighter);
}
.conn-name {
  font-weight: 600;
}
.conn-actions {
  display: flex;
  justify-content: flex-end;
  gap: 12px;
}
.conn-empty {
  margin-top: 12px;
  font-size: 13px;
  color: var(--el-text-color-secondary);
}
/* 抽屉内字段：与授权页保持一致 */
.auth-field {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-bottom: 20px;
}
.auth-field label {
  font-size: 13px;
  font-weight: 600;
}
.client-name {
  font-size: 13px;
  color: var(--el-text-color-regular);
}
.field-input {
  max-width: 400px;
}
.drawer-footer {
  text-align: right;
}
@media (max-width: 768px) {
  .conn-page {
    padding: 12px;
  }
  .conn-head {
    display: none;
  }
  .conn-table {
    display: flex;
    flex-direction: column;
    gap: 10px;
    border: 0;
    background: transparent;
    overflow: visible;
  }
  .conn-row {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 6px 10px;
    padding: 14px;
    border: 1px solid var(--el-border-color-lighter);
    border-radius: 12px;
    background: var(--el-bg-color);
  }
  .conn-row:first-child {
    border-top: 1px solid var(--el-border-color-lighter);
  }
  .conn-name {
    grid-column: 1 / -1;
    font-size: 15px;
  }
  .conn-actions {
    grid-column: 1 / -1;
    justify-content: flex-start;
    gap: 16px;
    margin-top: 4px;
  }
  .field-input {
    max-width: none;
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
