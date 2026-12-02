<template>
  <div class="notice-page">
    <div class="notice-head">
      <el-radio-group v-model="filter" size="default">
        <el-radio-button value="all">{{ t('aiOpen.all') }}</el-radio-button>
        <el-radio-button value="unread">{{ t('aiOpen.unread') }} {{ unreadCount }}</el-radio-button>
      </el-radio-group>
      <el-button @click="markAll">{{ t('aiOpen.bellMarkAll') }}</el-button>
    </div>

    <div class="notice-list">
      <template v-for="group in grouped" :key="group.label">
        <div class="group-label">{{ group.label }}</div>
        <div v-for="item in group.items" :key="item.id" class="notice-item">
          <div class="notice-dot" :class="{ read: item.read }"></div>
          <div class="notice-body">
            <div class="notice-meta">
              <span class="notice-source">{{ item.client }}</span>
              <span class="notice-time">{{ item.time }}</span>
            </div>
            <div class="notice-title">{{ item.title }}</div>
            <div class="notice-text">{{ item.body }}</div>
          </div>
          <div class="notice-row-actions">
            <el-link v-if="!item.read" :underline="false" @click="markRead(item)">{{ t('aiOpen.markRead') }}</el-link>
            <el-link :underline="false" @click="remove(item)">{{ t('aiOpen.deleteNotice') }}</el-link>
          </div>
        </div>
      </template>
      <el-empty v-if="filtered.length === 0" :description="emptyText" />
    </div>

    <div class="notice-bottom">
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
import { deleteNotice, listNotices, noticesState, readAllNotices, readNotice, type Notice } from '@/api/ai'

const { t } = useI18n()
const filter = ref<'all' | 'unread'>('all')
const page = ref(1)
const pageSize = 8
const items = ref<Notice[]>(noticesState.map(n => ({ ...n })))

onMounted(async () => {
  try {
    const data = await listNotices(200, 0)
    items.value = data.map(n => ({ ...n }))
  } catch {}
})

const unreadCount = computed(() => items.value.filter(n => !n.read).length)
const filtered = computed(() => filter.value === 'all' ? items.value : items.value.filter(n => !n.read))
const pageItems = computed(() => filtered.value.slice((page.value - 1) * pageSize, page.value * pageSize))
const emptyText = computed(() => filter.value === 'all' ? t('aiOpen.noticeEmpty') : t('aiOpen.noticeFilteredEmpty'))

const grouped = computed(() => [
  { label: t('aiOpen.today'), items: pageItems.value.filter(n => !n.time.includes('昨天') && !n.time.includes('-')) },
  { label: t('aiOpen.yesterday'), items: pageItems.value.filter(n => n.time.includes('昨天')) },
  { label: '更早', items: pageItems.value.filter(n => n.time.includes('-') && !n.time.includes('昨天')) },
].filter(g => g.items.length > 0))

watch(filter, () => { page.value = 1 })

async function markRead(item: Notice): Promise<void> {
  try {
    await readNotice(item.id)
    item.read = true
  } catch {}
}

async function markAll(): Promise<void> {
  try {
    await readAllNotices()
    items.value.forEach(n => { n.read = true })
  } catch {}
}

async function remove(item: Notice): Promise<void> {
  try {
    await deleteNotice(item.id)
    items.value = items.value.filter(n => n.id !== item.id)
    if (pageItems.value.length === 0 && page.value > 1) page.value -= 1
  } catch {}
}
</script>

<style scoped>
.notice-page {
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 20px 24px;
  box-sizing: border-box;
  overflow: hidden;
}
.notice-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.notice-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
}
.group-label {
  padding: 12px 20px;
  background: var(--el-fill-color-light);
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-secondary);
}
.notice-item {
  display: flex;
  gap: 12px;
  padding: 16px 20px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.notice-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--el-color-primary);
  margin-top: 6px;
  flex-shrink: 0;
}
.notice-dot.read {
  background: var(--el-border-color);
}
.notice-body {
  flex: 1;
  min-width: 0;
}
.notice-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 6px;
}
.notice-source {
  font-size: 13px;
  color: var(--el-color-primary);
}
.notice-time {
  margin-left: auto;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.notice-title {
  font-size: 14px;
  font-weight: 600;
  margin-bottom: 4px;
}
.notice-text {
  font-size: 13px;
  color: var(--el-text-color-regular);
  white-space: pre-wrap;
}
.notice-row-actions {
  display: flex;
  flex-direction: column;
  gap: 8px;
  align-items: flex-end;
}
.notice-bottom {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 16px;
  flex-shrink: 0;
}
@media (max-width: 768px) {
  .notice-page {
    padding: 12px;
    gap: 12px;
  }
  .notice-head {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }
  .notice-head :deep(.el-radio-group) {
    display: flex;
    width: 100%;
  }
  .notice-head :deep(.el-radio-button) {
    flex: 1;
  }
  .notice-head :deep(.el-radio-button__inner) {
    width: 100%;
    padding: 8px 10px;
  }
  .notice-head .el-button {
    width: 100%;
    margin-left: 0;
  }
  .notice-list {
    border-radius: 10px;
  }
  .notice-item {
    gap: 8px;
    padding: 14px 12px;
    flex-wrap: wrap;
  }
  .notice-dot {
    margin-top: 5px;
  }
  .notice-body {
    flex-basis: calc(100% - 20px);
  }
  .notice-meta {
    gap: 6px;
  }
  .notice-title {
    font-size: 15px;
  }
  .notice-text {
    font-size: 12px;
  }
  .notice-row-actions {
    flex-direction: row;
    width: 100%;
    margin-left: 20px;
    justify-content: flex-end;
    gap: 16px;
  }
  .notice-bottom {
    justify-content: center;
    gap: 8px;
  }
  .notice-bottom :deep(.el-pagination) {
    width: 100%;
    justify-content: center;
    flex-wrap: wrap;
    row-gap: 6px;
  }
  .notice-bottom :deep(.el-pagination__jump) {
    display: none;
  }
}
</style>
