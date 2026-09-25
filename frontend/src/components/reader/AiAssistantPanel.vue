<script setup lang="ts">
import { computed } from 'vue'
import AiChatPanel from '@/components/ai/AiChatPanel.vue'
import { listReadingNotes } from '@/reader/readingNotes'

const props = defineProps<{
  format?: string
  bookId: string
  capture?: () => Promise<string | null>
  pageQuery?: (kind: string, params: Record<string, unknown>) => Promise<string | null>
  closable?: boolean
}>()

const emit = defineEmits<{ (e: 'close'): void }>()

// 业务隔离空间：一个空间对应一个工作目录，AI 会话按空间存放，不跨书串
const spaceId = computed(() => `ebook:${props.bookId}`)

// 笔记列表按书取，交给聊天面板做「引用笔记」的可选项
const listNotes = (): ReturnType<typeof listReadingNotes> => listReadingNotes(props.bookId)
</script>

<template>
  <AiChatPanel
    :space-id="spaceId"
    :capture="props.capture"
    :page-query="props.pageQuery"
    :image-capture="props.format === 'pdf'"
    :list-notes="listNotes"
    :closable="props.closable"
    @close="emit('close')"
  />
</template>
