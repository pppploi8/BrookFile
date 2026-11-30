<template>
  <div class="bell-wrap">
    <div class="bell-btn" @click="toggle">
      <el-icon :size="20"><Bell /></el-icon>
      <span v-if="unreadCount > 0" class="bell-badge">{{ unreadCount }}</span>
    </div>
    <div v-if="open" class="bell-panel" v-click-outside="close">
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
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Bell } from '@element-plus/icons-vue'
import { ClickOutside as vClickOutside } from 'element-plus'
import { notices } from '@/mock/aiOpen'

const { t } = useI18n()
const router = useRouter()
const open = ref(false)
const readIds = ref<Set<string>>(new Set(notices.filter(n => n.read).map(n => n.id)))

const unreadCount = computed(() => notices.filter(n => !readIds.value.has(n.id)).length)
const recent = computed(() => notices.slice(0, 3))

function toggle(): void {
  open.value = !open.value
}

function close(): void {
  open.value = false
}

function markAll(): void {
  readIds.value = new Set(notices.map(n => n.id))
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
  width: 40px;
  height: 40px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--el-fill-color-light);
  border-radius: 10px;
  cursor: pointer;
  color: var(--el-text-color-regular);
  position: relative;
  transition: background 0.2s ease;
}
.bell-btn:hover {
  background: var(--el-fill-color);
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
  top: 48px;
  right: 0;
  width: 360px;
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
</style>
