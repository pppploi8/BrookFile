<template>
  <div class="app-single">
    <div class="frame">
      <AiAppRunner :app-id="appId" @close="goHome" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import AiAppRunner from '@/views/ai/AiAppRunner.vue'

const route = useRoute()
const router = useRouter()

const appId = computed(() => String(route.params.id || ''))

function goHome(): void {
  router.push('/home')
}
</script>

<style scoped>
.app-single {
  display: flex;
  flex: 1;
  min-height: 0;
  background: var(--el-bg-color);
}
.frame {
  display: flex;
  flex: 1;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
  background: var(--el-bg-color);
}
</style>