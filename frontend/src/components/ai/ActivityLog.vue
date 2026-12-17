<template>
  <div class="log-wrap">
    <div class="log-filters">
      <el-select v-model="clientFilter" :placeholder="t('aiOpen.activityFilterClient')" clearable class="filter">
        <el-option v-for="c in clientOptions" :key="c" :label="c" :value="c" />
      </el-select>
      <el-select v-model="actionFilter" :placeholder="t('aiOpen.activityFilterAction')" clearable class="filter">
        <el-option v-for="a in actionOptions" :key="a" :label="actionLabel(a)" :value="a" />
      </el-select>
      <el-input v-model="pathFilter" :placeholder="t('aiOpen.activityFilterPath')" clearable class="filter" />
    </div>
    <div class="log-table">
      <div class="log-head">
        <span>{{ t('aiOpen.activityTime') }}</span>
        <span>{{ t('aiOpen.connClient') }}</span>
        <span>{{ t('aiOpen.activityAction') }}</span>
        <span>{{ t('aiOpen.activityPath') }}</span>
        <span>{{ t('aiOpen.activityResult') }}</span>
      </div>
      <div v-for="row in pageRows" :key="row.id" class="log-row">
        <span>{{ row.time }}</span>
        <span>{{ row.client }}</span>
        <span>{{ actionLabel(row.action) }}</span>
        <span>{{ row.path }}</span>
        <span :class="row.result === 'success' ? 'ok' : 'denied'">{{ resultLabel(row) }}</span>
      </div>
      <el-empty v-if="filtered.length === 0" :description="t('aiOpen.noticeFilteredEmpty')" />
    </div>
    <div class="log-bottom">
      <el-pagination
        v-model:current-page="page"
        :page-size="pageSize"
        :total="filtered.length"
        layout="prev, pager, next, jumper"
        small
        background
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { listActivities, type Activity } from '@/api/ai'

const { t } = useI18n()
const clientFilter = ref('')
const actionFilter = ref('')
const pathFilter = ref('')
const page = ref(1)
const pageSize = 10
const activities = ref<Activity[]>([])

const clientOptions = computed(() => [...new Set(activities.value.map(a => a.client))])
const actionOptions = computed(() => [...new Set(activities.value.map(a => a.action))])

onMounted(async () => {
  try {
    const data = await listActivities({ page_size: 100 })
    activities.value = data.items
  } catch {}
})

const filtered = computed(() => activities.value.filter(a =>
  (!clientFilter.value || a.client === clientFilter.value) &&
  (!actionFilter.value || a.action === actionFilter.value) &&
  (!pathFilter.value || a.path.includes(pathFilter.value)),
))
const pageRows = computed(() => filtered.value.slice((page.value - 1) * pageSize, page.value * pageSize))

watch([clientFilter, actionFilter, pathFilter], () => { page.value = 1 })

function actionLabel(action: string): string {
  const map: Record<string, string> = {
    upload: t('aiOpen.actionUpload'),
    list: t('aiOpen.actionList'),
    notify: t('aiOpen.actionNotify'),
    delete: t('aiOpen.actionDelete'),
    submitApp: t('aiOpen.actionSubmitApp'),
    download: t('aiOpen.actionDownload'),
    rename: t('aiOpen.actionRename'),
  }
  return map[action] ?? action
}

function resultLabel(row: Activity): string {
  if (row.result === 'success') return t('aiOpen.activitySuccess')
  return t('aiOpen.activityDenied', { reason: row.reason === 'readonly' ? t('aiOpen.permissionReadonly') : t('aiOpen.dirPending') })
}
</script>

<style scoped>
.log-wrap {
  display: flex;
  flex-direction: column;
  gap: 12px;
  height: 100%;
  min-height: 0;
}
.log-filters {
  display: flex;
  gap: 8px;
  flex: 0 0 auto;
}
.filter {
  width: 180px;
}
.log-table {
  flex: 1 1 auto;
  min-height: 0;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  overflow-x: hidden;
  overflow-y: auto;
}
.log-head, .log-row {
  display: grid;
  grid-template-columns: 0.9fr 1fr 0.9fr 1.6fr 1.1fr;
  gap: 12px;
  padding: 10px 16px;
  font-size: 13px;
}
.log-head {
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.log-row {
  border-top: 1px solid var(--el-border-color-lighter);
}
.ok { color: #10b981; }
.denied { color: #ef4444; }
.log-bottom {
  display: flex;
  flex: 0 0 auto;
  justify-content: flex-end;
  align-items: center;
  gap: 16px;
}
@media (max-width: 768px) {
  .log-filters {
    flex-direction: column;
  }
  .filter {
    width: 100%;
  }
  .log-table {
    overflow-x: auto;
    -webkit-overflow-scrolling: touch;
  }
  .log-head, .log-row {
    min-width: 620px;
  }
  .log-bottom {
    justify-content: center;
  }
  .log-bottom :deep(.el-pagination) {
    flex-wrap: wrap;
    justify-content: center;
    row-gap: 6px;
  }
  .log-bottom :deep(.el-pagination__jump) {
    display: none;
  }
}
</style>
