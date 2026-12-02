<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Loading } from '@element-plus/icons-vue'
import ReaderShell from '@/components/reader/ReaderShell.vue'
import type { BookMetaResponse } from '../../../apps/ebooks/src/ebook'
import { openBook } from '@/reader/openBook'
import type { BookFormat } from '@/reader/types'

const route = useRoute()
const router = useRouter()
const { t } = useI18n()

const bookId = computed(() => String(route.params.id))
const meta = ref<BookMetaResponse | null>(null)
const loading = ref(true)
const error = ref<string | null>(null)
const downloadProgress = ref(0)
const downloading = ref(false)
const abortController = ref<AbortController | null>(null)

const title = computed(() => meta.value?.book.title ?? '')
const format = computed<BookFormat>(() => (meta.value?.book.format ?? 'pdf') as BookFormat)

let cachedData: ArrayBuffer | null = null
// 组件卸载时主动 abort 会走下面的 AbortError 分支，那不是「用户取消」，不能再退回上一页
let disposed = false

async function loadBook() {
  loading.value = true
  error.value = null
  abortController.value = new AbortController()
  try {
    const result = await openBook(bookId.value, {
      signal: abortController.value.signal,
      onDownloadStart: () => {
        downloading.value = true
        downloadProgress.value = 0
      },
      onProgress: (loaded, total) => {
        if (total > 0) downloadProgress.value = Math.round((loaded / total) * 100)
      },
    })
    if (result.kind === 'failed') {
      error.value = result.code
      return
    }
    meta.value = result.meta
    if (result.kind === 'ready') {
      cachedData = result.data
    } else {
      error.value = result.status
    }
  } catch (e) {
    // 取消下载不是错误：直接回书架；但组件已在卸载途中时什么都不做
    if (e instanceof Error && e.name === 'AbortError') {
      if (!disposed) goBack()
      return
    }
    error.value = e instanceof Error ? e.message : 'LOAD_FAILED'
  } finally {
    downloading.value = false
    abortController.value = null
    loading.value = false
  }
}

// 引擎拿到数据后 pdf.js 会把它 transfer 到 worker（原 buffer 被 detach）。
// 这里每次给一份副本，保证 cachedData 始终完整，引擎重建/二次取源都不会拿到空数据。
const getSource = async (): Promise<ArrayBuffer> => {
  if (!cachedData) throw new Error('BOOK_NOT_LOADED')
  return cachedData.slice(0)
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
  disposed = true
  if (abortController.value) abortController.value.abort()
})
</script>

<template>
  <div v-if="loading && !downloading" class="reader-unsupported">
    <el-icon class="is-loading" :size="32"><Loading /></el-icon>
    <span class="loading-text">{{ t('reader.loading') }}</span>
  </div>
  <div v-else-if="downloading" class="reader-unsupported">
    <div class="download-progress-container">
      <div class="download-title">{{ title }}</div>
      <el-progress :percentage="downloadProgress" :stroke-width="10" />
      <el-button class="download-cancel" @click="abortController?.abort()">{{ t('common.cancel') }}</el-button>
    </div>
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
    v-else-if="meta"
    :book-id="bookId"
    :title="title"
    :format="format"
    :chapters="chapters"
    :get-source="getSource"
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
.download-progress-container {
  width: 420px;
  display: flex;
  flex-direction: column;
  gap: 16px;
  align-items: center;
}
.download-title {
  font-size: 16px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  text-align: center;
  word-break: break-all;
}
.download-progress-container .el-progress {
  width: 100%;
}
.download-cancel {
  margin-top: 8px;
}
</style>
