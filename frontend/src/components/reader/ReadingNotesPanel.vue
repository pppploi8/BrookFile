<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessageBox } from 'element-plus'
import { ArrowLeft, Camera, Close, Delete, MoreFilled, Plus, Search } from '@element-plus/icons-vue'
import { ElMessage } from '@/utils/message'
import { formatFileSize } from '@/utils/format'
import { NOTE_ASSET_DIR, NOTE_POS_CLASS, renderMarkdown, resolveAssetRefs } from '@/utils/markdown'
import MarkdownEditor from '@/components/MarkdownEditor.vue'
import { useImageViewer } from '@/composables/useImageViewer'
import { useUserStore } from '@/stores/user'
import type { BookFormat } from '@/reader/types'
import type { Extension } from '@codemirror/state'
import * as Y from 'yjs'
import { yCollab } from 'y-codemirror.next'
import { NoteCollabProvider, type CollabStatus } from '@/utils/noteCollab'
import {
  createReadingNote,
  defaultNoteName,
  deleteReadingNote,
  listReadingNotes,
  noteTitle,
  readReadingNote,
  renameReadingNote,
  resolveReadingNoteAsset,
  uploadReadingNoteAsset,
  type ReadingNote,
} from '@/reader/readingNotes'

const props = defineProps<{
  bookId: string
  format: BookFormat
  /** 复用阅读器外壳的截图/引用取数（与 AI 面板同一个函数） */
  capture?: () => Promise<string | null>
  /** 当前阅读位置：标签用于标记文案，coord 用于回跳 */
  getPosition?: () => { label: string; coord: string | null }
  locate?: (coord: string) => boolean
}>()

const emit = defineEmits<{ (e: 'close'): void }>()

const { t } = useI18n()
const userStore = useUserStore()

const notes = ref<ReadingNote[]>([])
const keyword = ref('')
const currentName = ref('')
const tab = ref<'edit' | 'preview'>('edit')
/**
 * 正文只有一份真相：yText 的镜像。yCollab 不做初始同步，编辑器挂载时的 `doc`
 * 必须已经等于 yText，否则两边脱钩（切预览再切回、切笔记时编辑器空白）。
 * 所以正文一律由 yText 回灌到这里，不在界面侧预置内容。
 */
const content = ref('')
const rendered = ref('')
const editorRef = ref<InstanceType<typeof MarkdownEditor> | null>(null)
const { viewerOpen, viewerUrls, viewerIndex, onImageClick, closeViewer } = useImageViewer()

// 正文由 Yjs 承载、随写随存（无保存按钮）：Y.Doc 一变就换一份新的协作绑定，
// 编辑器整体重建，所以切换笔记不会串内容。
const ydoc = shallowRef<Y.Doc | null>(null)
const provider = shallowRef<NoteCollabProvider | null>(null)
const collabStatus = ref<CollabStatus | null>(null)
let renderTimer: ReturnType<typeof setTimeout> | null = null

const currentTitle = computed(() => noteTitle(currentName.value))
const canCapture = computed(() => !!props.capture)
const editorExtensions = computed<Extension[]>(() => {
  const doc = ydoc.value
  if (!doc) return []
  return [yCollab(doc.getText('content'), null)]
})

// 列表按标题过滤：笔记数量不多，本地过滤即可，不需要走接口
const filteredNotes = computed(() => {
  const q = keyword.value.trim().toLowerCase()
  if (!q) return notes.value
  return notes.value.filter((n) => n.title.toLowerCase().includes(q))
})

function formatTime(ms: number): string {
  const d = new Date(ms)
  const p = (n: number): string => String(n).padStart(2, '0')
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`
}

async function refreshList(): Promise<void> {
  try {
    notes.value = await listReadingNotes(props.bookId)
  } catch {
    notes.value = []
  }
}

// 预览前把正文里的 assets/{名} 引用换成可访问 URL（截图不以 base64 存在正文里）
function renderPreview(md: string): string {
  return renderMarkdown(resolveAssetRefs(md, (name) => resolveReadingNoteAsset(props.bookId, name)))
}

function destroyCollab(skipSnapshot = false): void {
  if (renderTimer) {
    clearTimeout(renderTimer)
    renderTimer = null
  }
  provider.value?.destroy(skipSnapshot)
  provider.value = null
  ydoc.value?.destroy()
  ydoc.value = null
  collabStatus.value = null
}

/** 打开（或刚建好）一篇笔记：接上实时同步，正文由 yText 回灌到界面 */
async function enterNote(name: string, initial: string): Promise<void> {
  currentName.value = name
  tab.value = 'edit'
  // 清空后再挂载编辑器：此时 yText 也是空的，两边从同一个空文档起步，
  // 服务端快照或本地播种随后经 observer 把正文推进编辑器（不会重复插入）
  content.value = ''
  rendered.value = ''

  const doc = new Y.Doc()
  const collab = new NoteCollabProvider({ kind: 'ebook', id: props.bookId, name }, doc, initial)
  collab.onStatusChange = (status) => {
    collabStatus.value = status
  }
  provider.value = collab
  ydoc.value = doc

  const yText = doc.getText('content')
  yText.observe(() => {
    content.value = yText.toString()
    if (renderTimer) clearTimeout(renderTimer)
    renderTimer = setTimeout(() => {
      rendered.value = renderPreview(content.value)
    }, 300)
  })

  await collab.ready
  content.value = yText.toString()
  rendered.value = renderPreview(content.value)
}

async function openNote(name: string): Promise<void> {
  destroyCollab()
  let initial = ''
  try {
    initial = await readReadingNote(props.bookId, name)
  } catch {
    return
  }
  await enterNote(name, initial)
}

async function backToList(): Promise<void> {
  destroyCollab()
  currentName.value = ''
  content.value = ''
  rendered.value = ''
  await refreshList()
}

// 命名规则与后端一致：非空、不含路径字符、不超长、不重名
function validateNoteName(value: string): boolean | string {
  const name = value.trim()
  if (!name) return t('reader.notesNameRequired')
  if (/[\\/:*?"<>|]/.test(name)) return t('reader.notesNameInvalid')
  if (name.length > 80) return t('reader.notesNameTooLong')
  if (notes.value.some((n) => n.title === name)) return t('reader.notesNameExists')
  return true
}

async function createNote(): Promise<void> {
  const preset = defaultNoteName()
  let name: string
  try {
    const res = (await ElMessageBox.prompt(t('reader.notesCreateMessage'), t('reader.notesCreate'), {
      inputValue: notes.value.some((n) => n.title === preset) ? '' : preset,
      inputPlaceholder: t('notes.noteNamePlaceholder'),
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
      inputValidator: validateNoteName,
    })) as { value: string }
    name = (res.value ?? '').trim()
  } catch {
    return
  }
  destroyCollab()
  let created: string
  try {
    created = await createReadingNote(props.bookId, name)
  } catch {
    // 失败原因（重名 / 非法名）已由请求层按 fail_code 提示，这里只需留在列表
    return
  }
  await enterNote(created, '')
  await refreshList()
}

async function onRename(): Promise<void> {
  const oldName = currentName.value
  if (!oldName) return
  let input: string
  try {
    const res = await ElMessageBox.prompt(t('reader.notesRenameMessage'), t('common.rename'), {
      inputValue: noteTitle(oldName),
      inputPlaceholder: t('notes.noteNamePlaceholder'),
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
    }) as { value: string }
    input = (res.value ?? '').trim()
  } catch {
    return
  }
  if (!input || input === noteTitle(oldName)) return

  // 改名后旧路径的会话必须掐掉，否则补发的快照会把旧文件写回来
  const text = ydoc.value?.getText('content').toString() ?? content.value
  destroyCollab(true)
  try {
    const renamed = await renameReadingNote(props.bookId, oldName, input)
    await enterNote(renamed, text)
  } catch {
    await enterNote(oldName, text)
  }
  await refreshList()
}

// 列表态与编辑态共用：二次确认后删除（文案按回收站开关分流）
async function deleteByName(name: string): Promise<void> {
  if (!name) return
  const target = noteTitle(name)
  const message = userStore.user?.recycle_bin_enabled
    ? t('reader.notesDeleteMessageRecycle', { name: target })
    : t('reader.notesDeleteMessageForever', { name: target })
  try {
    await ElMessageBox.confirm(message, t('reader.notesDelete'), {
      type: 'warning',
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
    })
  } catch {
    return
  }
  // 删的正是打开中的笔记：断开且不要把内容补写回去
  const opened = currentName.value === name
  if (opened) destroyCollab(true)
  await deleteReadingNote(props.bookId, name)
  if (opened) await backToList()
  else await refreshList()
}

// 截图先压缩再上传：压掉的是上传体积与磁盘占用（正文只留短引用，已不受图片体积影响）
async function compressImage(dataUrl: string): Promise<string> {
  const image = new Image()
  try {
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve()
      image.onerror = () => reject(new Error('load'))
      image.src = dataUrl
    })
  } catch {
    return dataUrl
  }
  const longest = Math.max(image.width, image.height) || 1
  const scale = Math.min(1, 1200 / longest)
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(image.width * scale))
  canvas.height = Math.max(1, Math.round(image.height * scale))
  const ctx = canvas.getContext('2d')
  if (!ctx) return dataUrl
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height)
  const png = canvas.toDataURL('image/png')
  const bytes = Math.floor((png.length - png.indexOf(',') - 1) * 3 / 4)
  return bytes <= 200 * 1024 ? png : canvas.toDataURL('image/jpeg', 0.8)
}

function positionMark(): string {
  const pos = props.getPosition?.()
  if (!pos || !pos.coord || !pos.label) return ''
  return `[${pos.label}](bf-pos:${encodeURIComponent(pos.coord)})`
}

async function insertCapture(): Promise<void> {
  if (!props.capture) return
  const result = await props.capture()
  if (!result) return
  tab.value = 'edit'
  await nextTick()
  const mark = positionMark()
  if (props.format === 'pdf') {
    const dataUrl = await compressImage(result)
    const name = await uploadReadingNoteAsset(props.bookId, dataUrl)
    // 上传失败不写引用，否则会留下永久裂图
    if (!name) return
    const block = [`![${t('reader.aiShot')}](${NOTE_ASSET_DIR}/${name})`]
    if (mark) block.push('', mark)
    editorRef.value?.insertText(`\n${block.join('\n')}\n`)
    return
  }
  const quoted = result.split('\n').map((line) => `> ${line}`).join('\n')
  const block = mark ? `${quoted}\n>\n> ${mark}\n` : `${quoted}\n`
  editorRef.value?.insertText(`\n${block}\n`)
}

function onPreviewClick(e: MouseEvent): void {
  if (onImageClick(e)) return
  const target = e.target instanceof HTMLElement ? e.target.closest(`.${NOTE_POS_CLASS}`) : null
  const coord = target instanceof HTMLElement ? target.dataset.coord ?? '' : ''
  if (!coord) return
  if (!props.locate?.(coord)) ElMessage.warning({ __key: 'reader.notesLocateFailed' })
}

onBeforeUnmount(() => {
  // destroy 里会补发一次快照，未落盘的内容不会丢
  destroyCollab()
})

onMounted(() => {
  void refreshList()
})
</script>

<template>
  <div class="reader-notes-panel">
    <div class="np-header">
      <el-button
        v-if="currentName"
        text
        circle
        size="small"
        class="np-icon-btn"
        :title="t('common.back')"
        @click="backToList"
      >
        <el-icon><ArrowLeft /></el-icon>
      </el-button>
      <span class="np-title" :title="currentName ? currentTitle : t('reader.notesTitle')">
        {{ currentName ? currentTitle : t('reader.notesTitle') }}
      </span>
      <template v-if="currentName">
        <span v-if="collabStatus === 'connected'" class="np-sync"
          ><span class="np-dot synced"></span>{{ t('reader.notesSynced') }}</span
        >
        <span v-else-if="collabStatus === 'disconnected'" class="np-sync"
          ><span class="np-dot disconnected"></span>{{ t('reader.notesDisconnected') }}</span
        >
        <span v-else class="np-sync"
          ><span class="np-dot syncing"></span>{{ t('reader.notesSyncing') }}</span
        >
      </template>
      <el-button
        v-if="currentName && canCapture"
        text
        circle
        size="small"
        class="np-icon-btn"
        :title="t('reader.notesCapture')"
        @click="insertCapture"
      >
        <el-icon><Camera /></el-icon>
      </el-button>
      <el-dropdown v-if="currentName" trigger="click" @command="(c: string) => c === 'rename' ? onRename() : deleteByName(currentName)">
        <el-icon class="np-more"><MoreFilled /></el-icon>
        <template #dropdown>
          <el-dropdown-menu>
            <el-dropdown-item command="rename">{{ t('common.rename') }}</el-dropdown-item>
            <el-dropdown-item command="delete">{{ t('reader.notesDelete') }}</el-dropdown-item>
          </el-dropdown-menu>
        </template>
      </el-dropdown>
      <el-button
        v-else
        text
        circle
        size="small"
        class="np-icon-btn"
        :title="t('common.close')"
        @click="emit('close')"
      >
        <el-icon><Close /></el-icon>
      </el-button>
    </div>

    <template v-if="!currentName">
      <div class="np-actions">
        <el-input
          v-model="keyword"
          size="small"
          clearable
          :prefix-icon="Search"
          :placeholder="t('reader.notesSearch')"
        />
        <el-button size="small" type="primary" plain :icon="Plus" @click="createNote">
          {{ t('reader.notesCreate') }}
        </el-button>
      </div>
      <div class="np-list">
        <div v-for="n in filteredNotes" :key="n.name" class="np-item" @click="openNote(n.name)">
          <div class="np-item-main">
            <span class="np-item-title" :title="n.title">{{ n.title }}</span>
            <span class="np-item-meta">{{ formatTime(n.updatedAt) }} · {{ formatFileSize(n.size) }}</span>
          </div>
          <el-icon
            class="np-item-del"
            :title="t('reader.notesDelete')"
            @click.stop="deleteByName(n.name)"
          >
            <Delete />
          </el-icon>
        </div>
        <div v-if="!filteredNotes.length" class="np-empty">
          {{ notes.length ? t('reader.notesNoMatch') : t('reader.notesEmpty') }}
        </div>
      </div>
    </template>

    <template v-else>
      <div class="np-tabs">
        <button class="np-tab" :class="{ active: tab === 'edit' }" @click="tab = 'edit'">
          {{ t('reader.notesEdit') }}
        </button>
        <button class="np-tab" :class="{ active: tab === 'preview' }" @click="tab = 'preview'">
          {{ t('reader.notesPreview') }}
        </button>
      </div>
      <MarkdownEditor
        v-if="tab === 'edit'"
        ref="editorRef"
        collab
        :model-value="content"
        :extensions="editorExtensions"
      />
      <div v-else class="preview-container np-preview" @click="onPreviewClick" v-html="rendered"></div>
    </template>
    <!-- 预览里的截图点击放大：内嵌在阅读器（z-index 2000）之上，故显式抬高 -->
    <el-image-viewer
      v-if="viewerOpen"
      :url-list="viewerUrls"
      :initial-index="viewerIndex"
      :z-index="3000"
      hide-on-click-modal
      @close="closeViewer"
    />
  </div>
</template>

<style scoped>
.reader-notes-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--el-bg-color);
}
.np-header {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 6px 8px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.np-header .el-button + .el-button {
  margin-left: 0;
}
.np-title {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.np-icon-btn {
  flex-shrink: 0;
  margin: 0;
}
.np-sync {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.np-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
}
.np-dot.synced {
  background-color: var(--el-color-success);
}
.np-dot.syncing {
  background-color: var(--el-color-warning);
}
.np-dot.disconnected {
  background-color: var(--el-color-danger);
}
.np-more {
  flex-shrink: 0;
  padding: 4px;
  color: var(--el-text-color-regular);
  cursor: pointer;
  outline: none;
}
.np-more:hover {
  color: var(--el-color-primary);
}
/* 搜索与新建同行：搜索占剩余宽度，按钮贴右 */
.np-actions {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px;
}
.np-actions .el-input {
  flex: 1;
  min-width: 0;
}
.np-actions .el-button {
  flex: none;
  margin: 0;
}
.np-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 0 8px 8px;
}
.np-item {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 8px;
  border-radius: 6px;
  cursor: pointer;
}
.np-item-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
/* 删除按钮常显（触屏没有 hover），padding 撑出可点热区。
   .el-icon 自带 width/height:1em 且全局 border-box，不改成 content-box 的话
   padding 会把图标本体压扁（实测 15px 图标被压成 7px 宽）。 */
.np-item-del {
  flex: none;
  box-sizing: content-box;
  padding: 4px;
  font-size: 15px;
  color: var(--el-text-color-placeholder);
  cursor: pointer;
}
.np-item-del:hover {
  color: var(--el-color-danger);
}
.np-item:hover {
  background: var(--el-fill-color-light);
}
.np-item-title {
  font-size: 13px;
  color: var(--el-text-color-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.np-item-meta {
  font-size: 11px;
  color: var(--el-text-color-secondary);
}
.np-empty {
  padding: 32px 0;
  text-align: center;
  font-size: 13px;
  color: var(--el-text-color-secondary);
}
.np-tabs {
  flex-shrink: 0;
  display: flex;
  gap: 4px;
  padding: 6px 8px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.np-tab {
  flex: 1;
  padding: 3px 0;
  font-size: 12px;
  color: var(--el-text-color-regular);
  background: transparent;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 4px;
  cursor: pointer;
}
.np-tab.active {
  color: var(--el-color-primary);
  border-color: var(--el-color-primary-light-5);
  background: var(--el-color-primary-light-9);
}
.np-preview {
  min-height: 0;
}
</style>
