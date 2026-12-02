<template>
  <router-view />
</template>

<script setup lang="ts">
import { watch } from 'vue'
import { useRoute } from 'vue-router'
import i18n from '@/i18n'

const route = useRoute()

function setShelfTitle(): void {
  const bf = (window as any).bf
  if (!bf || !bf.chrome || !bf.chrome.available) return
  bf.chrome.setTitle(i18n.global.locale.value === 'zh' ? '电子书' : 'Ebooks')
}

watch(() => route.path, (path) => {
  if (!path.startsWith('/ebooks/read/')) setShelfTitle()
}, { immediate: true })
</script>
