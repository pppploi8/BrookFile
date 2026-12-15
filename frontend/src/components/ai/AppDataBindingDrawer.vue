<template>
  <div class="binding-wrap">
    <el-form v-if="rows.length > 0 || programRows.length > 0" label-position="top" class="binding-form">
      <el-form-item v-for="row in rows" :key="row.key" :label="row.purpose">
        <FolderSelect v-model="row.path" :placeholder="t('aiOpen.drawerSelect')" class="binding-select" />
      </el-form-item>
      <el-form-item v-for="row in programRows" :key="row.key" :label="row.purpose">
        <ProgramSelect
          v-model="row.path"
          :detected="row.detected"
          :command="row.command"
        />
      </el-form-item>
    </el-form>
    <div v-else class="binding-zero">{{ t('aiOpen.drawerZero') }}</div>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import FolderSelect from '@/components/FolderSelect.vue'
import ProgramSelect from '@/components/ai/ProgramSelect.vue'
import type { AiApp, ProgramBinding } from '@/api/ai'

const props = defineProps<{ app: AiApp }>()
const emit = defineEmits<{
  saved: [bindings: AiApp['bindings'], programs: ProgramBinding[]]
  canSaveChange: [value: boolean]
}>()
const { t } = useI18n()

type Row = { key: string; purpose: string; path: string }
type ProgramRow = Row & { command: string; detected: string }
const rows = reactive<Row[]>([])
const programRows = reactive<ProgramRow[]>([])

watch(() => props.app, (app) => {
  rows.splice(0, rows.length, ...app.dirNeeds.map((need) => ({
    key: need.key,
    purpose: need.purpose,
    path: app.bindings.find((binding) => binding.dirKey === need.key)?.path ?? '',
  })))
  programRows.splice(0, programRows.length, ...(app.programNeeds || []).map((need) => ({
    key: need.key,
    purpose: need.purpose,
    path: need.path || '',
    command: need.command,
    detected: need.detected,
  })))
}, { immediate: true })

const canSave = computed(() => rows.every(r => r.path.trim().length > 0))

watch(canSave, value => emit('canSaveChange', value), { immediate: true })

function save(): void {
  if (!canSave.value) return
  emit(
    'saved',
    rows.map(r => ({ dirKey: r.key, path: r.path })),
    programRows.map(r => ({ programKey: r.key, path: r.path.trim() })),
  )
}

defineExpose({ save })
</script>

<style scoped>
.binding-wrap {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}
.binding-form {
  width: 100%;
  min-width: 0;
}
.binding-select {
  width: 100%;
  min-width: 0;
}
.binding-zero {
  font-size: 13px;
  color: var(--el-text-color-secondary);
}
</style>
