<template>
  <div class="binding-wrap">
    <el-form v-if="rows.length > 0" label-position="top" class="binding-form">
      <el-form-item v-for="row in rows" :key="row.key" :label="row.purpose">
        <FolderSelect v-model="row.path" :placeholder="t('aiOpen.drawerSelect')" class="binding-select" />
      </el-form-item>
    </el-form>
    <div v-else class="binding-zero">{{ t('aiOpen.drawerZero') }}</div>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import FolderSelect from '@/components/FolderSelect.vue'
import type { AiApp } from '@/api/ai'

const props = defineProps<{ app: AiApp }>()
const emit = defineEmits<{
  saved: [bindings: AiApp['bindings']]
  canSaveChange: [value: boolean]
}>()
const { t } = useI18n()

type Row = { key: string; purpose: string; path: string }
const rows = reactive<Row[]>([])

watch(() => props.app, (app) => {
  rows.splice(0, rows.length, ...app.dirNeeds.map((need) => ({
    key: need.key,
    purpose: need.purpose,
    path: app.bindings.find((binding) => binding.dirKey === need.key)?.path ?? '',
  })))
}, { immediate: true })

const canSave = computed(() => rows.length > 0 && rows.every(r => r.path.trim().length > 0))

watch(canSave, value => emit('canSaveChange', value), { immediate: true })

function save(): void {
  if (!canSave.value) return
  emit('saved', rows.map(r => ({ dirKey: r.key, path: r.path })))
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
