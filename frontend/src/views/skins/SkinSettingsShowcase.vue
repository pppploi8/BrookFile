<template>
  <div class="settings-preview" @click.capture="guardSettingsClick">
    <Settings />
  </div>
</template>

<script setup lang="ts">
import Settings from '@/views/Settings.vue'

function guardSettingsClick(event: MouseEvent): void {
  const target = event.target as HTMLElement | null
  if (!target) return
  if (target.closest('.el-tabs__header')) return
  if (target.closest('.el-button, button, .el-link, a, input[type="file"]')) {
    event.preventDefault()
    event.stopPropagation()
  }
}
</script>

<style scoped>
.settings-preview {
  flex: 1;
  min-width: 0;
  min-height: 0;
  height: 100%;
  display: flex;
  overflow: hidden;
  background: var(--el-bg-color);
}
</style>