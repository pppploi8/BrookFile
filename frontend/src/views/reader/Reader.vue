<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, shallowRef } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Loading } from '@element-plus/icons-vue'
import ReaderShell from '@/components/reader/ReaderShell.vue'
import type { BookMetaResponse } from '../../../apps/ebooks/src/ebook'
import { openBook } from '@/reader/openBook'
import type { BookFormat } from '@/reader/types'
import type { BookSource } from '@/reader/source'

const route = useRoute()
const router = useRouter()
const { t } = useI18n()

const bookId = computed(() => String(route.params.id))
const meta = ref<BookMetaResponse | null>(null)
const loading = ref(true)
const error = ref<string | null>(null)
const source = shallowRef<BookSource | null>(null)

const title = computed(() => meta.value?.book.title ?? '')
const format = computed<BookFormat>(() => (meta.value?.book.format ?? 'pdf') as BookFormat)
const encoding = computed(() => meta.value?.book.txt_encoding || 'utf-8')

async function loadBook() {
  loading.value = true
  error.value = null
  try {
    const result = await openBook(bookId.value)
    if (result.kind === 'failed') {
      error.value = result.code
      return
    }
    meta.value = result.meta
    if (result.kind === 'ready') {
      source.value = result.source
    } else {
      error.value = result.status
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'LOAD_FAILED'
  } finally {
    loading.value = false
  }
}

const chapters = computed(() => meta.value?.chapters ?? [])

function goBack(): void {
  if (window.history.length > 1) router.back()
  else router.push('/ebooks')
}

onMounted(() => {
  loadBook()
})

onUnmounted(() => {
  source.value = null
})
</script>

<template>
  <div v-if="loading" class="reader-unsupported">
    <el-icon class="is-loading" :size="32"><Loading /></el-icon>
    <span class="loading-text">{{ t('reader.loading') }}</span>
  </div>
  <div v-else-if="error" class="reader-unsupported">
    <el-result
      v-if="error === 'file_not_found'"
      icon="warning"
      :title="t('ebook.srcMissingTitle')"
      :sub-title="t('ebook.srcMissingDesc', { title, path: meta?.book.source_path ?? '' })"
    >
      <template #extra>
        <el-button @click="goBack">{{ t('common.back') }}</el-button>
      </template>
    </el-result>
    <el-result
      v-else-if="error === 'content_changed'"
      icon="warning"
      :title="t('ebook.srcChangedTitle')"
      :sub-title="t('ebook.srcChangedDesc', { title })"
    >
      <template #extra>
        <el-button @click="goBack">{{ t('common.back') }}</el-button>
      </template>
    </el-result>
    <el-result v-else icon="error" :title="t('reader.loadError')" :sub-title="error">
      <template #extra>
        <el-button @click="goBack">{{ t('common.back') }}</el-button>
      </template>
    </el-result>
  </div>
  <ReaderShell
    v-else-if="meta && source"
    :book-id="bookId"
    :title="title"
    :format="format"
    :chapters="chapters"
    :source="source"
    :encoding="encoding"
    @back="goBack"
  />
</template>

<style scoped>
.reader-unsupported {
  position: fixed;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 16px;
}
.loading-text {
  font-size: 14px;
  color: var(--el-text-color-secondary);
}
</style>
