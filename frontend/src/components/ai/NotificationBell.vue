<template>
  <div class="bell-wrap" v-click-outside="close">
    <div class="bell-btn" @click="toggle">
      <el-icon :size="20"><Bell /></el-icon>
      <span v-if="unreadCount > 0" class="bell-badge">{{ unreadCount }}</span>
    </div>
    <div v-if="open" class="bell-panel">
      <div class="bell-head">
        <span>{{ t('aiOpen.bellRecent') }}</span>
        <span class="bell-unread">{{ t('aiOpen.bellUnread') }} {{ unreadCount }}</span>
      </div>
      <div v-if="recent.length === 0" class="bell-empty">{{ t('aiOpen.bellEmpty') }}</div>
      <div v-else class="bell-list">
        <div v-for="item in recent" :key="item.id" class="bell-item" @click="goCenter">
          <div class="bell-item-top">
            <span class="bell-source">{{ item.client }}</span>
            <span class="bell-time">{{ item.time }}</span>
          </div>
          <div class="bell-title">{{ item.title }}</div>
        </div>
      </div>
      <div class="bell-foot">
        <el-link type="primary" :underline="false" @click="goCenter">{{ t('aiOpen.bellViewAll') }}</el-link>
        <el-link type="primary" :underline="false" @click="markAll">{{ t('aiOpen.bellMarkAll') }}</el-link>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Bell } from '@element-plus/icons-vue'
import { ClickOutside as vClickOutside } from 'element-plus'
import { listNotices, noticesState, readAllNotices, type Notice } from '@/api/ai'

const { t } = useI18n()
const router = useRouter()
const open = ref(false)
const items = noticesState
let stream: EventSource | null = null
let loading = false
const buffered: Notice[] = []

const unreadCount = computed(() => items.filter(n => !n.read).length)
const recent = computed(() => items.slice(0, 3))

function receive(notice: Notice): void {
  if (loading) {
    buffered.push(notice)
    return
  }
  if (items.some(n => n.id === notice.id)) return
  items.unshift(notice)
  if (items.length > 200) items.length = 200
}

async function load(): Promise<void> {
  if (loading) return
  loading = true
  try {
    await listNotices(200, 0)
  } catch {
  } finally {
    loading = false
    const pending = buffered.splice(0, buffered.length)
    for (const notice of pending) {
      if (!items.some(n => n.id === notice.id)) items.unshift(notice)
    }
    if (items.length > 200) items.length = 200
  }
}

function connectStream(): void {
  if (stream) return
  const es = new EventSource('/api/ai/notices/stream', { withCredentials: true })
  stream = es
  es.addEventListener('notice', (event) => {
    try {
      const notice = JSON.parse((event as MessageEvent<string>).data) as Notice
      if (notice?.id) receive(notice)
    } catch {}
  })
  es.addEventListener('resync', () => { void load() })
  es.onopen = () => { void load() }
}

onMounted(() => {
  connectStream()
  void load()
})

onUnmounted(() => {
  if (stream) {
    stream.close()
    stream = null
  }
})

async function toggle(): Promise<void> {
  open.value = !open.value
  if (open.value) await load()
}

function close(): void {
  open.value = false
}

async function markAll(): Promise<void> {
  try {
    await readAllNotices()
    open.value = false
  } catch {}
}

function goCenter(): void {
  open.value = false
  router.push('/notifications')
}
</script>

<style scoped>
.bell-wrap {
  position: relative;
}
.bell-btn {
  width: var(--bell-btn-size, 40px);
  height: var(--bell-btn-size, 40px);
  display: flex;
  align-items: center;
  justify-content: center;
  box-sizing: border-box;
  background: var(--bell-btn-bg, var(--action-btn-bg, var(--el-fill-color-light)));
  border-radius: var(--bell-btn-radius, 10px);
  cursor: pointer;
  color: var(--text-secondary, var(--el-text-color-regular));
  position: relative;
  transition: background 0.2s ease;
}
.bell-btn:hover {
  background: var(--action-btn-hover, var(--el-fill-color));
}
.bell-badge {
  position: absolute;
  top: 2px;
  right: 2px;
  min-width: 16px;
  height: 16px;
  padding: 0 4px;
  border-radius: 8px;
  background: #ef4444;
  color: #fff;
  font-size: 11px;
  line-height: 16px;
  text-align: center;
}
.bell-panel {
  position: absolute;
  top: var(--bell-panel-top, 48px);
  bottom: var(--bell-panel-bottom, auto);
  right: 0;
  width: min(360px, calc(100vw - 24px));
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  box-shadow: 0 8px 32px rgba(0, 0, 0, 0.15);
  z-index: 100;
  overflow: hidden;
}
.bell-head {
  display: flex;
  justify-content: space-between;
  padding: 12px 16px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  font-size: 13px;
  font-weight: 600;
}
.bell-unread {
  color: var(--el-text-color-secondary);
  font-weight: 400;
}
.bell-empty {
  padding: 32px 16px;
  text-align: center;
  color: var(--el-text-color-secondary);
  font-size: 13px;
}
.bell-list {
  overflow-y: auto;
  -webkit-overflow-scrolling: touch;
}
.bell-item {
  padding: 12px 16px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  cursor: pointer;
}
.bell-item:hover {
  background: var(--el-fill-color-light);
}
.bell-item-top {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 4px;
}
.bell-source {
  font-size: 12px;
  color: var(--el-color-primary);
}
.bell-time {
  margin-left: auto;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.bell-title {
  font-size: 13px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.bell-foot {
  display: flex;
  justify-content: space-between;
  padding: 12px 16px;
}
@media (max-width: 768px) {
  .bell-btn {
    width: 36px;
    height: 36px;
    border-radius: 10px;
  }
  .bell-panel {
    position: fixed;
    top: 64px;
    left: 12px;
    right: 12px;
    width: auto;
    max-height: calc(100dvh - 80px);
    display: flex;
    flex-direction: column;
    z-index: 3000;
    border-radius: 14px;
  }
  .bell-list {
    flex: 1;
    min-height: 0;
  }
  .bell-item {
    padding: 14px 16px;
  }
  .bell-foot {
    padding: 14px 16px;
    flex-shrink: 0;
    border-top: 1px solid var(--el-border-color-lighter);
  }
}
</style>
