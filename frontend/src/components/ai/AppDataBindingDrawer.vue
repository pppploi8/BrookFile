<template>
  <div class="binding-wrap">
    <template v-if="rows.length > 0">
      <div class="binding-head">
        <span>{{ t('aiOpen.drawerPurpose') }}</span>
        <span>{{ t('aiOpen.drawerDir') }}</span>
      </div>
      <div v-for="row in rows" :key="row.purpose" class="binding-row">
        <div class="binding-purpose">{{ row.purpose }}</div>
        <div class="binding-controls">
          <FolderSelect v-model="row.path" :placeholder="t('aiOpen.drawerSelect')" />
        </div>
      </div>
    </template>
    <div v-else class="binding-zero">{{ t('aiOpen.drawerZero') }}</div>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import FolderSelect from '@/components/FolderSelect.vue'
import type { AiApp } from '@/mock/aiOpen'

const props = defineProps<{ app: AiApp }>()
const emit = defineEmits<{
  saved: [bindings: AiApp['bindings']]
  canSaveChange: [value: boolean]
}>()
const { t } = useI18n()

type Row = { purpose: string; path: string }
const rows = reactive<Row[]>(
  props.app.dirNeeds.map((need, i) => ({
    purpose: need.purpose,
    path: props.app.bindings[i]?.path ?? '',
  })),
)

const canSave = computed(() => rows.every(r => r.path.trim().length > 0))

watch(canSave, value => emit('canSaveChange', value), { immediate: true })

function save(): void {
  emit('saved', rows.map(r => ({ dirKey: props.app.dirNeeds.find(n => n.purpose === r.purpose)?.key ?? r.purpose, path: r.path })))
}

defineExpose({ save })
</script>

<style scoped>
.binding-wrap {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.binding-head, .binding-row {
  display: grid;
  grid-template-columns: 100px 1fr;
  gap: 12px;
  align-items: center;
}
.binding-head {
  font-size: 12px;
  color: var(--el-text-color-secondary);
  border-bottom: 1px solid var(--el-border-color-lighter);
  padding-bottom: 8px;
}
.binding-purpose {
  font-size: 13px;
}
.binding-controls {
  display: flex;
  gap: 8px;
}
.binding-zero {
  font-size: 13px;
  color: var(--el-text-color-secondary);
}
</style>
