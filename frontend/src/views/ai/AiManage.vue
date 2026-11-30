<template>
  <div class="manage-page">
    <el-tabs v-model="tab" class="manage-tabs">
      <el-tab-pane :label="t('aiOpen.guide')" name="guide">
        <AiGuide embedded />
      </el-tab-pane>
      <el-tab-pane :label="t('aiOpen.connections')" name="connections">
        <AiConnections embedded />
      </el-tab-pane>
      <el-tab-pane :label="t('aiOpen.access')" name="access">
        <AiAccess embedded />
      </el-tab-pane>
      <el-tab-pane :label="t('aiOpen.activity')" name="activity">
        <ActivityLog />
      </el-tab-pane>
    </el-tabs>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import AiGuide from '@/views/ai/AiGuide.vue'
import AiConnections from '@/views/ai/AiConnections.vue'
import AiAccess from '@/views/ai/AiAccess.vue'
import ActivityLog from '@/components/ai/ActivityLog.vue'

const { t } = useI18n()
const route = useRoute()

const allowed = ['guide', 'connections', 'access', 'activity']
const initial = typeof route.query.tab === 'string' && allowed.includes(route.query.tab) ? route.query.tab : 'guide'
const tab = ref(initial)
</script>

<style scoped>
.manage-page {
  height: 100%;
  box-sizing: border-box;
  padding: 20px 24px;
  overflow-y: auto;
}
.manage-tabs :deep(.el-tabs__content) {
  overflow: visible;
}
</style>
