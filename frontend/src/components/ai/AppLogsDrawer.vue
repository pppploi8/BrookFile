<template>
  <el-drawer v-model="visible" size="560px">
    <template #header>
      <div class="logs-header">
        <span>{{ t('aiOpen.logsOf', { app: app?.name ?? '' }) }}</span>
        <el-button v-if="scoped.length > 0" text type="danger" size="small" @click="clearLogs">
          {{ t('aiOpen.logsClear') }}
        </el-button>
      </div>
    </template>
    <div class="logs-body">
      <div class="log-filters">
        <el-select v-model="levelFilter" :placeholder="t('aiOpen.logsAllLevels')" clearable class="filter">
          <el-option v-for="l in levelOptions" :key="l" :label="levelLabel(l)" :value="l" />
        </el-select>
        <el-select v-model="sourceFilter" :placeholder="t('aiOpen.logsAllSources')" clearable class="filter">
          <el-option v-for="s in sourceOptions" :key="s" :label="sourceLabel(s)" :value="s" />
        </el-select>
        <el-input v-model="keyword" :placeholder="t('aiOpen.logsFilterKeyword')" clearable class="filter keyword" />
      </div>

      <div class="log-table">
        <div class="log-head">
          <span>{{ t('aiOpen.logsTime') }}</span>
          <span>{{ t('aiOpen.logsSource') }}</span>
          <span>{{ t('aiOpen.logsLevel') }}</span>
          <span>{{ t('aiOpen.logsMessage') }}</span>
          <span class="duration">{{ t('aiOpen.logsDuration') }}</span>
        </div>
        <div v-for="row in pageRows" :key="row.id" class="log-row" @click="open(row)">
          <span class="mono">{{ row.time }}</span>
          <span class="source">{{ sourceLabel(row.source) }} · {{ row.sourceName }}</span>
          <span class="level" :class="row.level">{{ levelLabel(row.level) }}</span>
          <span class="message">{{ row.message }}</span>
          <span class="duration">{{ row.duration ? `${row.duration} ms` : '—' }}</span>
        </div>
        <el-empty v-if="filtered.length === 0" :description="t('aiOpen.logsEmpty')" />
      </div>

      <div class="log-bottom">
        <el-pagination
          v-model:current-page="page"
          :page-size="pageSize"
          :total="filtered.length"
          layout="prev, pager, next"
          small
          background
        />
      </div>
    </div>

    <el-drawer v-model="detailVisible" :title="t('aiOpen.logsDetail')" size="480px" append-to-body>
      <div v-if="current" class="detail">
        <div class="detail-grid">
          <span class="detail-label">{{ t('aiOpen.logsTime') }}</span>
          <span>{{ current.time }}</span>
          <span class="detail-label">{{ t('aiOpen.logsSource') }}</span>
          <span>{{ sourceLabel(current.source) }} · {{ current.sourceName }}</span>
          <span class="detail-label">{{ t('aiOpen.logsLevel') }}</span>
          <span class="level" :class="current.level">{{ levelLabel(current.level) }}</span>
          <span class="detail-label">{{ t('aiOpen.logsDuration') }}</span>
          <span>{{ current.duration ? `${current.duration} ms` : '—' }}</span>
        </div>

        <div class="detail-block">
          <div class="detail-label">{{ t('aiOpen.logsMessage') }}</div>
          <div class="detail-text">{{ current.message }}</div>
        </div>

        <div v-if="current.detail?.request" class="detail-block">
          <div class="detail-label">{{ t('aiOpen.logsRequest') }}</div>
          <pre>{{ current.detail.request }}</pre>
        </div>
        <div v-if="current.detail?.response" class="detail-block">
          <div class="detail-label">{{ t('aiOpen.logsResponse') }}</div>
          <pre>{{ current.detail.response }}</pre>
        </div>
        <div v-if="current.detail?.stack" class="detail-block">
          <div class="detail-label">{{ t('aiOpen.logsStack') }}</div>
          <pre>{{ current.detail.stack }}</pre>
        </div>
      </div>
    </el-drawer>
  </el-drawer>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { type AiApp } from '@/mock/aiOpen'
import { clearLogsOf, logs, type AppLog, type LogLevel, type LogSource } from '@/mock/aiLogs'

const props = defineProps<{ app: AiApp | null }>()
const visible = defineModel<boolean>({ required: true })

const { t } = useI18n()
const levelFilter = ref('')
const sourceFilter = ref('')
const keyword = ref('')
const page = ref(1)
const pageSize = 10
const detailVisible = ref(false)
const current = ref<AppLog | null>(null)

const levelOptions: LogLevel[] = ['info', 'warn', 'error']
const sourceOptions: LogSource[] = ['http', 'timer', 'background', 'lifecycle']

const scoped = computed(() => props.app ? logs.filter(l => l.app === props.app!.name) : [])
const filtered = computed(() => scoped.value.filter(l =>
  (!levelFilter.value || l.level === levelFilter.value) &&
  (!sourceFilter.value || l.source === sourceFilter.value) &&
  (!keyword.value || l.message.includes(keyword.value) || l.sourceName.includes(keyword.value)),
))
const pageRows = computed(() => filtered.value.slice((page.value - 1) * pageSize, page.value * pageSize))

watch(visible, (open) => {
  if (!open) return
  levelFilter.value = ''
  sourceFilter.value = ''
  keyword.value = ''
  page.value = 1
})
watch([levelFilter, sourceFilter, keyword], () => { page.value = 1 })

function levelLabel(level: LogLevel): string {
  const map: Record<LogLevel, string> = {
    info: t('aiOpen.logsLevelInfo'),
    warn: t('aiOpen.logsLevelWarn'),
    error: t('aiOpen.logsLevelError'),
  }
  return map[level]
}

function sourceLabel(source: LogSource): string {
  const map: Record<LogSource, string> = {
    http: t('aiOpen.logsSourceHttp'),
    timer: t('aiOpen.logsSourceTimer'),
    background: t('aiOpen.logsSourceBackground'),
    lifecycle: t('aiOpen.logsSourceLifecycle'),
  }
  return map[source]
}

function open(row: AppLog): void {
  current.value = row
  detailVisible.value = true
}

async function clearLogs(): Promise<void> {
  const appName = props.app?.name
  if (!appName) return
  try {
    await ElMessageBox.confirm(t('aiOpen.logsClearConfirm', { app: appName }), t('aiOpen.logsClear'), {
      type: 'warning',
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
    })
  } catch {
    return
  }
  clearLogsOf(appName)
  detailVisible.value = false
  current.value = null
  page.value = 1
  ElMessage.success(t('aiOpen.logsCleared'))
}
</script>

<style scoped>
.logs-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex: 1;
  min-width: 0;
}
.logs-body {
  height: 100%;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.log-filters {
  display: flex;
  gap: 8px;
  flex-shrink: 0;
}
.filter {
  width: 140px;
}
.filter.keyword {
  flex: 1;
  min-width: 0;
}
.log-table {
  flex: 1;
  min-height: 0;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  overflow-y: auto;
}
.log-head,
.log-row {
  display: grid;
  grid-template-columns: 1fr 1.2fr 0.5fr 1.9fr 0.7fr;
  gap: 10px;
  padding: 10px 14px;
  font-size: 13px;
  align-items: center;
}
.log-head {
  position: sticky;
  top: 0;
  z-index: 1;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.log-row {
  border-top: 1px solid var(--el-border-color-lighter);
  cursor: pointer;
}
.log-row:hover {
  background: var(--el-fill-color-lighter);
}
.mono {
  color: var(--el-text-color-secondary);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.source {
  color: var(--el-text-color-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.message {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.level {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.level::before {
  content: '';
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}
.level.info {
  color: var(--el-text-color-secondary);
}
.level.warn {
  color: var(--el-color-warning);
}
.level.error {
  color: var(--el-color-error);
}
.duration {
  text-align: right;
  color: var(--el-text-color-secondary);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.log-bottom {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 12px;
  flex-shrink: 0;
}
.detail-grid {
  display: grid;
  grid-template-columns: 88px 1fr;
  row-gap: 10px;
  font-size: 13px;
}
.detail-label {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.detail-block {
  margin-top: 18px;
}
.detail-text {
  margin-top: 6px;
  font-size: 13px;
  line-height: 1.6;
  word-break: break-word;
}
pre {
  margin: 6px 0 0;
  padding: 12px;
  border-radius: 8px;
  background: var(--el-fill-color-light);
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-all;
  overflow-x: auto;
}
</style>
