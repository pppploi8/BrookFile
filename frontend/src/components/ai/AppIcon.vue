<template>
  <span
    class="app-icon"
    :class="{ 'is-outline': isOutline, 'is-mask': useMask, 'is-image': isRasterImage, 'is-fill': fill && isRasterImage }"
    :style="boxStyle"
    :title="app.name"
  >
    <el-icon v-if="displayIcon" :size="size">
      <component :is="displayIcon" />
    </el-icon>
    <span v-else-if="useMask" class="app-icon-mask" :style="maskStyle"></span>
    <img v-else-if="sourceIcon" class="app-icon-image" :class="{ 'is-cover': isRasterImage }" :src="sourceIcon" alt="" />
    <span v-else>{{ initial }}</span>
  </span>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { Reading, Notebook, Lock, DataLine, Apple } from '@element-plus/icons-vue'

const props = withDefaults(defineProps<{
  app: { id?: string; name: string; accent?: string; iconUrl?: string | null }
  iconUrl?: string | null
  size?: number
  fill?: boolean
}>(), { size: 32, fill: false })

const sourceIcon = computed(() => props.iconUrl ?? props.app.iconUrl)
const initial = computed(() => (props.app.name || '?').trim().charAt(0).toUpperCase())
const isSvgIcon = computed(() => {
  const url = sourceIcon.value || ''
  if (!url) return false
  if (url.startsWith('data:')) return /^data:image\/svg\+xml[;,]/i.test(url)
  return /\.svg(?:$|[?#])/i.test(url)
})

/** 内置应用沿用与文件、应用一致的单色线性图标。 */
const builtinIcon = computed(() => {
  if (props.iconUrl) return null
  switch (props.app.id) {
    case 'ebooks': return Reading
    case 'notes': return Notebook
    case 'passwords': return Lock
    default: return null
  }
})

const isLegacyBadge = computed(() => {
  if (props.iconUrl) return false
  const url = sourceIcon.value || ''
  const prefix = 'data:image/svg+xml;base64,'
  if (!url.startsWith(prefix)) return false
  try {
    const svg = atob(url.slice(prefix.length))
    return /<rect\b[^>]*\bwidth=["']64["'][^>]*\bheight=["']64["']/i.test(svg)
  } catch {
    return false
  }
})

/** 旧版彩色底图标在确认更新前不强行套用线条蒙版，避免显示成色块。 */
const legacyFallbackIcon = computed(() => {
  if (props.iconUrl || !isLegacyBadge.value) return null
  if (props.app.id === 'monitor') return DataLine
  if (props.app.id === 'nutrition') return Apple
  return null
})

const displayIcon = computed(() => builtinIcon.value || legacyFallbackIcon.value)
const isRasterImage = computed(() => !!sourceIcon.value && !displayIcon.value && !isSvgIcon.value)
const useMask = computed(() => !!sourceIcon.value && !displayIcon.value && isSvgIcon.value && !isLegacyBadge.value)
const isOutline = computed(() => !!displayIcon.value || (!!sourceIcon.value && !isRasterImage.value))

const boxStyle = computed(() => {
  const style: Record<string, string | number> = {
    width: `${props.size}px`,
    height: `${props.size}px`,
  }
  if (isRasterImage.value) {
    style.background = 'transparent'
    if (props.fill) {
      style.width = '100%'
      style.height = '100%'
      style.borderRadius = 'inherit'
    } else {
      style.borderRadius = `${Math.round(props.size * 0.24)}px`
    }
    return style
  }
  if (isOutline.value) {
    style.borderRadius = '0'
    style.background = 'transparent'
  } else {
    style.borderRadius = `${Math.round(props.size * 0.24)}px`
    style.background = props.app.accent || '#64748b'
    style.fontSize = `${Math.max(11, Math.round(props.size * 0.46))}px`
  }
  return style
})

const maskStyle = computed(() => {
  if (!useMask.value || !sourceIcon.value) return {}
  const url = `url("${sourceIcon.value}")`
  return {
    WebkitMaskImage: url,
    maskImage: url,
    WebkitMaskRepeat: 'no-repeat',
    maskRepeat: 'no-repeat',
    WebkitMaskPosition: 'center',
    maskPosition: 'center',
    WebkitMaskSize: 'contain',
    maskSize: 'contain',
  }
})
</script>

<style scoped>
.app-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 auto;
  overflow: hidden;
  color: currentColor;
  font-weight: 700;
  line-height: 1;
  user-select: none;
}
.app-icon.is-outline {
  color: inherit;
}
.app-icon-mask {
  display: block;
  width: 100%;
  height: 100%;
  background: currentColor;
}
.app-icon-image {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
}
.app-icon-image.is-cover {
  object-fit: cover;
}
</style>
