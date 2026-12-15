<template>
  <img
    class="brand-logo"
    :src="source"
    :style="{ width: `${size}px`, height: `${size}px` }"
    alt=""
  />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import defaultLogo from '@/assets/brand-mark.png'

const props = withDefaults(defineProps<{
  src?: string | null
  size?: number
}>(), {
  src: null,
  size: 40,
})

const source = computed(() => props.src || defaultLogo)
</script>

<style scoped>
.brand-logo {
  display: block;
  flex: 0 0 auto;
  object-fit: contain;
}
</style>
