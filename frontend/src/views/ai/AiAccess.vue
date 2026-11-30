<template>
  <div class="access-page">
    <div class="access-form">
      <div class="form-item">
        <label class="form-label">{{ t('aiOpen.accessDirsLabel') }}</label>
        <div v-for="(row, i) in dirs" :key="i" class="dir-row">
          <FolderSelect v-model="row.path" :placeholder="t('aiOpen.authorizeDir')" class="dir-input" />
          <el-select v-model="row.permission" class="dir-perm">
            <el-option :label="t('aiOpen.permissionReadonly')" value="readonly" />
            <el-option :label="t('aiOpen.permissionReadwrite')" value="readwrite" />
            <el-option :label="t('aiOpen.permissionAll')" value="all" />
          </el-select>
          <el-button :icon="Delete" @click="removeRow(i)" />
        </div>
        <div class="dir-actions">
          <el-button :icon="Plus" @click="addRow">{{ t('aiOpen.authorizeAdd') }}</el-button>
        </div>
      </div>

      <div class="form-item">
        <label class="form-label">{{ t('aiOpen.accessMemoryLabel') }}</label>
        <FolderSelect v-model="memoryDir" :placeholder="t('aiOpen.accessMemoryPlaceholder')" class="dir-input" />
      </div>

      <div class="form-save">
        <el-button type="primary" :loading="saving" @click="handleSave">
          {{ t('common.save') }}
        </el-button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { Delete, Plus } from '@element-plus/icons-vue'
import FolderSelect from '@/components/FolderSelect.vue'
import { accessDirs, aiAccess, type AccessDir } from '@/mock/aiOpen'

const { t } = useI18n()

const dirs = reactive<AccessDir[]>(accessDirs.map(d => ({ ...d })))
const memoryDir = ref(aiAccess.memoryDir)
const saving = ref(false)

function addRow(): void {
  dirs.push({ path: '', permission: 'readonly' })
}

function removeRow(index: number): void {
  dirs.splice(index, 1)
}

async function handleSave(): Promise<void> {
  const seen = new Set<string>()
  for (const d of dirs) {
    if (!d.path) continue
    if (seen.has(d.path)) {
      ElMessage.warning(t('aiOpen.accessDupPath'))
      return
    }
    seen.add(d.path)
  }
  saving.value = true
  try {
    const rows = dirs.filter(d => d.path)
    accessDirs.splice(0, accessDirs.length, ...rows.map(d => ({ ...d })))
    if (dirs.length !== rows.length) dirs.splice(0, dirs.length, ...rows.map(d => ({ ...d })))
    aiAccess.memoryDir = memoryDir.value
    ElMessage.success(t('aiOpen.accessSaved'))
  } finally {
    saving.value = false
  }
}
</script>

<style scoped>
.access-page {
  padding-top: 8px;
}
.access-form {
  width: 100%;
  max-width: 400px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 32px;
}
.form-item {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.form-label {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}
.dir-row {
  display: flex;
  gap: 8px;
}
.dir-input {
  flex: 1;
  min-width: 0;
}
.dir-perm {
  width: 130px;
  flex-shrink: 0;
}
.dir-actions {
  display: flex;
  align-items: center;
}
.form-save {
  display: flex;
}
</style>
