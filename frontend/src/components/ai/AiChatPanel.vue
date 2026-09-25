<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessageBox } from 'element-plus'
import MarkdownIt from 'markdown-it'
import hljs from 'highlight.js/lib/common'
import 'highlight.js/styles/github.css'
import {
  Camera,
  ChatDotRound,
  Clock,
  Close,
  Delete,
  Loading,
  Notebook,
  Plus,
  Promotion,
  VideoPause,
} from '@element-plus/icons-vue'
import { useAiChat } from '@/composables/useAiChat'
import type { AgentSessionMeta } from '@/api/system'
import type { ReadingNote } from '@/reader/readingNotes'

const props = defineProps<{
  spaceId: string
  capture?: () => Promise<string | null>
  /** PDF 的框选结果是图片（data URL），其余格式是选中的文字 */
  imageCapture?: boolean
  pageQuery?: (kind: string, params: Record<string, unknown>) => Promise<string | null>
  /** 可引用的笔记来源；缺省时不显示「引用笔记」入口 */
  listNotes?: () => Promise<ReadingNote[]>
  /** 面板自身给出关闭入口：窄屏面板铺满整屏、盖住了工具栏的开关，只能从头部退出 */
  closable?: boolean
}>()

const emit = defineEmits<{ (e: 'close'): void }>()

const { t } = useI18n()
const ai = useAiChat(() => props.spaceId, { pageQuery: props.pageQuery })
// 模板 ref 需要接到 composable 的 listEl 上，否则其内部滚动逻辑拿不到元素
const listEl = ai.listEl
function setListEl(el: unknown): void {
  listEl.value = el instanceof HTMLElement ? el : null
}

/** el-select 不接受空串作为选中值，需要一层哨兵值转换 */
const modelValue = computed({
  get: () => ai.modelId.value || ai.DEFAULT_OPTION,
  set: (v: string) => ai.selectModel(v),
})
const thinkingValue = computed({
  get: () => ai.thinkingLevel.value || ai.DEFAULT_OPTION,
  set: (v: string) => ai.selectThinking(v),
})
/** 模型 id 在窄工具栏里会被截断，用原生 tooltip 补全 */
const modelTitle = computed(() =>
  ai.modelId.value ? ai.modelId.value : t('reader.aiModelDefault'),
)

const canCapture = computed(() => !!props.capture)
/** 相机按钮的含义随格式变：PDF 是框选截图，其余是引用选中文字 */
const captureTitle = computed(() =>
  props.imageCapture ? t('reader.aiShot') : t('reader.aiRefLabel'),
)
/** 已知当前模型看不到图片时，截图按钮直接禁用——截了发过去也只会让它猜 */
const captureDisabled = computed(
  () =>
    ai.sending.value ||
    ai.streaming.value ||
    (props.imageCapture && ai.modelSupportsImages.value === false),
)
const captureHint = computed(() =>
  props.imageCapture && ai.modelSupportsImages.value === false
    ? t('reader.aiImageUnsupported')
    : captureTitle.value,
)
const canSend = computed(
  () =>
    !!ai.agentReady.value &&
    (ai.pending.value.some((p) => p.kind === 'text') || !!ai.input.value.trim()) &&
    !ai.sending.value &&
    !ai.streaming.value,
)

const canQuoteNotes = computed(() => !!props.listNotes)
// 已引用笔记紧贴入口按钮排一行，其余待发送内容（截图/引用文字）另行渲染。
// 保留原始下标——removePending 按下标删，过滤后不能丢。
const noteRefs = computed(() =>
  ai.pending.value.map((p, index) => ({ p, index })).filter((it) => it.p.kind === 'note'),
)
const attachRefs = computed(() =>
  ai.pending.value.map((p, index) => ({ p, index })).filter((it) => it.p.kind !== 'note'),
)
const notePickerOpen = ref(false)
const noteOptions = ref<ReadingNote[]>([])
const noteLoading = ref(false)

function noteLabel(name: string): string {
  return name.replace(/\.md$/i, '')
}

async function loadNoteOptions(): Promise<void> {
  if (!props.listNotes) return
  noteLoading.value = true
  try {
    noteOptions.value = await props.listNotes()
  } catch {
    noteOptions.value = []
  } finally {
    noteLoading.value = false
  }
}

const md: InstanceType<typeof MarkdownIt> = new MarkdownIt({
  html: false,
  linkify: true,
  breaks: true,
  highlight(code, lang) {
    const safeLang = lang ? lang.replace(/[^a-zA-Z0-9_-]/g, '').toLowerCase() : ''
    if (safeLang && hljs.getLanguage(safeLang)) {
      try {
        return `<pre><code class="hljs language-${safeLang}">${hljs.highlight(code, {
          language: safeLang,
          ignoreIllegals: true,
        }).value}</code></pre>`
      } catch {
        // 高亮失败时退回转义输出
      }
    }
    return `<pre><code class="hljs">${md.utils.escapeHtml(code)}</code></pre>`
  },
})

function renderMd(text: string): string {
  return md.render(text)
}

function reasoningLive(text: string): string {
  const tail = text.replace(/\s+/g, ' ').trimEnd()
  return tail.length > 48 ? `…${tail.slice(-48)}` : tail
}

/** 删除历史会话：二次确认后调用接口，失败提示由请求层统一弹出 */
async function removeSession(session: AgentSessionMeta): Promise<void> {
  const name = session.title || t('reader.aiUntitled')
  try {
    await ElMessageBox.confirm(
      t('reader.aiSessionDeleteMessage', { name }),
      t('reader.aiSessionDelete'),
      {
        type: 'warning',
        confirmButtonText: t('common.confirm'),
        cancelButtonText: t('common.cancel'),
      },
    )
  } catch {
    return
  }
  try {
    await ai.removeSession(session.id)
  } catch {
    // 失败时列表保持原样，不做乐观删除
  }
}

onMounted(() => {
  void ai.init()
})
</script>

<template>
  <div class="ai-panel">
    <div class="ai-header">
      <span class="ai-header-title" :title="ai.headerTitle.value">{{ ai.headerTitle.value }}</span>
      <el-button text circle size="small" :title="t('reader.aiNewChat')" @click="ai.newChat">
        <el-icon><Plus /></el-icon>
      </el-button>
      <el-button
        text
        circle
        size="small"
        :title="ai.historyOpen.value ? t('reader.aiBackToChat') : t('reader.aiHistory')"
        @click="ai.historyOpen.value = !ai.historyOpen.value"
      >
        <el-icon><ChatDotRound v-if="ai.historyOpen.value" /><Clock v-else /></el-icon>
      </el-button>
      <el-button v-if="closable" text circle size="small" :title="t('common.close')" @click="emit('close')">
        <el-icon><Close /></el-icon>
      </el-button>
    </div>

    <template v-if="!ai.historyOpen.value">
      <div v-if="ai.messages.value.length" :ref="setListEl" class="ai-list">
        <template v-for="m in ai.messages.value" :key="m.id">
          <div
            v-if="m.content || m.reasoning || m.images?.length"
            :data-idx="m.id"
            :class="['ai-msg', m.role]"
          >
            <details v-if="m.reasoning" class="ai-reasoning">
              <summary>
                <span>{{ t('reader.aiThinkingLabel') }}</span>
                <span
                  v-if="ai.reasoningStreaming.value && ai.streamingId.value === m.id"
                  class="ai-reasoning-live"
                  >{{ reasoningLive(m.reasoning) }}</span
                >
              </summary>
              <div class="ai-reasoning-text">{{ m.reasoning }}</div>
            </details>
            <div v-if="m.content && m.role === 'assistant'" class="ai-md" v-html="renderMd(m.content)" />
            <span v-else-if="m.content">{{ m.content }}</span>
            <div v-if="m.images?.length" class="ai-msg-images">
              <el-image
                v-for="(img, i) in m.images"
                :key="i"
                class="ai-msg-img"
                :src="img"
                :preview-src-list="m.images"
                :initial-index="i"
                fit="contain"
                preview-teleported
              />
            </div>
          </div>
        </template>
        <div v-if="ai.sendError.value" class="ai-msg ai-error-msg">
          <div>{{ t(`errors.${ai.sendError.value}`) }}</div>
          <div v-if="ai.sendErrorDetail.value" class="ai-error-detail">{{ ai.sendErrorDetail.value }}</div>
        </div>
        <div v-if="ai.toolStatus.value" class="ai-tool-status">
          <el-icon class="is-loading"><Loading /></el-icon>
          <span>{{ t('reader.aiToolRunning', { tool: ai.toolStatus.value }) }}</span>
        </div>
        <!-- 思考与正文都要等模型先出字；这段空窗期必须给出提示，否则界面看着像卡死 -->
        <div v-else-if="ai.awaitingModel.value" class="ai-tool-status">
          <el-icon class="is-loading"><Loading /></el-icon>
          <span>{{ t('reader.aiWaiting') }}</span>
        </div>
      </div>
      <div v-else-if="!ai.agentReady.value" class="ai-empty">
        <el-icon :size="22"><ChatDotRound /></el-icon>
        <span>{{ t('reader.aiNoBackend') }}</span>
      </div>
      <div v-else class="ai-empty">
        <el-icon :size="22"><ChatDotRound /></el-icon>
        <span>{{ t('reader.aiEmpty') }}</span>
      </div>
    </template>

    <div v-else class="ai-history">
      <div v-if="ai.sessions.value.length" class="ai-history-list">
        <div
          v-for="c in ai.sessions.value"
          :key="c.id"
          :class="['ai-history-item', { active: c.id === ai.activeSessionId.value }]"
          @click="ai.openSession(c.id)"
        >
          <div class="ai-history-top">
            <span class="ai-history-title">{{ c.title || t('reader.aiUntitled') }}</span>
            <span v-if="c.id === ai.activeSessionId.value" class="ai-history-current">
              {{ t('reader.aiCurrent') }}
            </span>
            <!-- 正在生成的会话文件被 pi 占着，删不掉，此时不给入口 -->
            <el-icon
              v-if="!(ai.streaming.value && c.id === ai.activeSessionId.value)"
              class="ai-history-del"
              :title="t('reader.aiSessionDelete')"
              @click.stop="removeSession(c)"
            >
              <Delete />
            </el-icon>
          </div>
          <div class="ai-history-meta">
            <span>{{ ai.formatTime(c.updated_at) }}</span>
          </div>
        </div>
      </div>
      <div v-else class="ai-history-empty">{{ t('reader.aiHistoryEmpty') }}</div>
    </div>

    <div v-if="!ai.historyOpen.value" class="ai-footer">
      <!-- 引用笔记入口放聊天框上方：底部工具栏已有截图/模型/思考等级/发送，再塞会拥挤 -->
      <div v-if="canQuoteNotes || noteRefs.length" class="ai-attach-bar">
        <el-popover
          v-model:visible="notePickerOpen"
          placement="top-start"
          :width="240"
          trigger="click"
          popper-class="ai-note-popper"
          @show="loadNoteOptions"
        >
          <template #reference>
            <el-button
              size="small"
              class="ai-quote-entry"
              :title="t('reader.aiQuoteNotes')"
              :disabled="ai.sending.value || ai.streaming.value"
            >
              <el-icon><Notebook /></el-icon>
              <span>{{ t('reader.aiQuoteNotes') }}</span>
            </el-button>
          </template>
          <div class="ai-note-picker">
            <div v-if="noteLoading" class="ai-note-empty">
              <el-icon class="is-loading"><Loading /></el-icon>
            </div>
            <template v-else-if="noteOptions.length">
              <el-checkbox
                v-for="n in noteOptions"
                :key="n.name"
                :model-value="ai.isNoteRef(n.name)"
                @change="ai.toggleNoteRef(n.name)"
              >
                <span class="ai-note-row">
                  <span class="ai-note-name">{{ n.title }}</span>
                  <span class="ai-note-time">{{ ai.formatTime(n.updatedAt) }}</span>
                </span>
              </el-checkbox>
            </template>
            <div v-else class="ai-note-empty">{{ t('reader.aiQuoteNotesEmpty') }}</div>
          </div>
        </el-popover>
        <div v-if="noteRefs.length" class="ai-quote-list">
          <div
            v-for="item in noteRefs"
            :key="item.index"
            class="ai-pending-item ai-pending-note"
          >
            <span class="ai-pending-text">{{ noteLabel(item.p.value) }}</span>
            <el-icon class="ai-pending-del" @click="ai.removePending(item.index)"><Close /></el-icon>
          </div>
        </div>
      </div>
      <div v-if="attachRefs.length" class="ai-pending">
        <div v-for="item in attachRefs" :key="item.index" class="ai-pending-item">
          <img v-if="item.p.kind === 'image'" class="ai-pending-img" :src="item.p.value" alt="" />
          <span v-else class="ai-pending-text">{{ item.p.value }}</span>
          <el-icon class="ai-pending-del" @click="ai.removePending(item.index)"><Close /></el-icon>
        </div>
      </div>
      <el-input
        v-model="ai.input.value"
        type="textarea"
        :rows="3"
        resize="none"
        :placeholder="t('reader.aiPlaceholder')"
        :disabled="!ai.agentReady.value"
        @keydown.enter.exact.prevent="ai.send()"
      />
      <div class="ai-toolbar">
        <el-button
          v-if="canCapture"
          size="small"
          circle
          class="ai-tool-btn"
          :title="captureHint"
          :disabled="captureDisabled"
          @click="ai.onCapture(props.capture, props.imageCapture)"
        >
          <el-icon><Camera /></el-icon>
        </el-button>
        <el-select
          v-model="modelValue"
          size="small"
          class="ai-model-select"
          popper-class="ai-model-popper"
          filterable
          :title="modelTitle"
          :placeholder="t('reader.aiSelectModel')"
        >
          <el-option :label="t('reader.aiModelDefault')" :value="ai.DEFAULT_OPTION" />
          <template v-if="ai.modelGroups.value.length">
            <el-option-group v-for="g in ai.modelGroups.value" :key="g.name" :label="g.name">
              <el-option
                v-for="m in g.items"
                :key="m.id"
                :label="m.label || m.id"
                :value="m.id"
              >
                <span class="ai-model-row">
                  <span class="ai-model-name">{{ m.label || m.id }}</span>
                  <span v-if="m.note" class="ai-model-note">{{ m.note }}</span>
                </span>
              </el-option>
            </el-option-group>
          </template>
          <template v-else>
            <el-option v-for="m in ai.models.value" :key="m.id" :label="m.label || m.id" :value="m.id" />
          </template>
        </el-select>
        <el-select
          v-if="ai.showThinking.value"
          v-model="thinkingValue"
          size="small"
          class="ai-thinking-select"
          :title="t('reader.aiThinkingTitle')"
        >
          <el-option :label="t('reader.aiThinkingDefault')" :value="ai.DEFAULT_OPTION" />
          <el-option
            v-for="lv in ai.thinkingOptions.value"
            :key="lv"
            :label="ai.levelLabel(lv)"
            :value="lv"
          />
        </el-select>
        <el-button
          v-if="ai.streaming.value"
          size="small"
          circle
          class="ai-send"
          :title="t('reader.aiStop')"
          @click="ai.stopStreaming"
        >
          <el-icon><VideoPause /></el-icon>
        </el-button>
        <el-button
          v-else
          type="primary"
          size="small"
          circle
          class="ai-send"
          :disabled="!canSend"
          @click="ai.send()"
        >
          <el-icon><Promotion /></el-icon>
        </el-button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.ai-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
}
.ai-header {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 6px 8px 6px 12px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
/* 头部间距统一交给 gap，抵消 Element Plus 相邻按钮自带的 12px 外边距 */
.ai-header :deep(.el-button + .el-button) {
  margin-left: 0;
}
.ai-header-title {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ai-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-anchor: none;
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.ai-tool-status {
  align-self: flex-start;
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
  padding: 4px 10px;
  border-radius: 8px;
  background: var(--el-fill-color-light);
}
.ai-msg {
  max-width: 85%;
  padding: 6px 10px;
  border-radius: 8px;
  font-size: 13px;
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
}
.ai-msg.user {
  align-self: flex-end;
  background: var(--el-color-primary-light-9);
  border: 1px solid var(--el-color-primary-light-8);
}
.ai-msg.assistant {
  align-self: flex-start;
  background: var(--el-fill-color-light);
}
/* 消息里的截图：用户发的与模型取回的用同一套渲染 */
.ai-msg-images {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 6px;
}
.ai-msg-img {
  max-width: 180px;
  max-height: 140px;
  border-radius: 6px;
  border: 1px solid var(--el-border-color-lighter);
  cursor: zoom-in;
}
.ai-msg-img :deep(img) {
  max-height: 140px;
  object-fit: contain;
}
.ai-msg.ai-error-msg {
  align-self: flex-start;
  background: var(--el-color-danger-light-9);
  border: 1px solid var(--el-color-danger-light-7);
  color: var(--el-color-danger);
}
.ai-error-detail {
  margin-top: 4px;
  font-size: 12px;
  opacity: 0.85;
  word-break: break-word;
}
.ai-empty {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--el-text-color-secondary);
  font-size: 13px;
  text-align: center;
  padding: 16px;
}
.ai-history {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px;
}
.ai-history-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.ai-history-empty {
  padding: 32px 0;
  text-align: center;
  color: var(--el-text-color-secondary);
  font-size: 13px;
}
.ai-history-item {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  padding: 8px 10px;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.ai-history-item:hover {
  background: var(--el-fill-color-light);
}
.ai-history-item.active {
  border-color: var(--el-color-primary-light-5);
  background: var(--el-color-primary-light-9);
}
.ai-history-top {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.ai-history-title {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ai-history-current {
  flex-shrink: 0;
  font-size: 11px;
  line-height: 16px;
  color: var(--el-color-primary);
  border: 1px solid var(--el-color-primary-light-7);
  border-radius: 4px;
  padding: 0 4px;
}
/* 删除入口常显（触屏没有 hover），padding 撑出可点热区。.el-icon 自带
   width/height:1em 且全局 border-box，不改成 content-box 会把图标压扁 */
.ai-history-del {
  flex: none;
  box-sizing: content-box;
  padding: 4px;
  font-size: 15px;
  color: var(--el-text-color-placeholder);
  cursor: pointer;
}
.ai-history-del:hover {
  color: var(--el-color-danger);
}
.ai-history-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 11px;
  color: var(--el-text-color-secondary);
}
.ai-footer {
  flex-shrink: 0;
  border-top: 1px solid var(--el-border-color-lighter);
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
/* 聊天框上方的引用行：带文案的入口按钮 + 已引用笔记，同行不换行 */
.ai-attach-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.ai-quote-entry {
  flex: none;
  margin: 0;
}
/* 引用了哪些笔记点入口就能看全，这里只留个大概：放不下各自压缩出省略号，再挤就裁掉 */
.ai-quote-list {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  overflow: hidden;
}
.ai-quote-list .ai-pending-note {
  /* 下限免得被压成没有文字的空白胶囊 */
  min-width: 64px;
}
.ai-pending {
  max-height: 150px;
  overflow-y: auto;
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  gap: 6px;
  padding: 6px 8px;
  border: 1px solid var(--el-color-primary-light-7);
  border-radius: 6px;
  background: var(--el-color-primary-light-9);
}
.ai-pending-item {
  position: relative;
  width: 104px;
  height: 64px;
  overflow: hidden;
  border: 1px solid var(--el-color-primary-light-8);
  border-radius: 4px;
  background: var(--el-bg-color);
  display: flex;
  align-items: center;
  justify-content: center;
}
.ai-pending-text {
  width: 100%;
  height: 100%;
  padding: 4px 6px;
  font-size: 12px;
  color: var(--el-text-color-primary);
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 4;
  -webkit-box-orient: vertical;
  word-break: break-word;
}
.ai-pending-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.ai-pending-del {
  position: absolute;
  top: 3px;
  right: 3px;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: rgba(0, 0, 0, 0.55);
  color: #fff;
  font-size: 10px;
  cursor: pointer;
}
/* 引用笔记只是一行文件名，用贴边胶囊比图片那种方块更省地方 */
.ai-pending-note {
  width: auto;
  max-width: 100%;
  height: auto;
  min-height: 26px;
  padding: 0 22px 0 10px;
  border-radius: 13px;
  background: var(--el-color-primary-light-9);
  display: flex;
  align-items: center;
}
.ai-pending-note .ai-pending-text {
  width: auto;
  height: auto;
  min-width: 0;
  padding: 4px 0;
  display: block;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.ai-pending-note .ai-pending-del {
  top: 50%;
  right: 4px;
  transform: translateY(-50%);
  background: transparent;
  color: var(--el-text-color-placeholder);
}
.ai-pending-note .ai-pending-del:hover {
  color: var(--el-color-danger);
}
.ai-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
}
.ai-tool-btn {
  flex-shrink: 0;
  margin: 0;
}
.ai-model-select {
  flex: 1;
  min-width: 100px;
}
/* 候选行：id 靠左、Agent 给的补充说明靠右淡显；id 是唯一标识，永不截断 */
.ai-model-row {
  display: flex;
  align-items: baseline;
  gap: 16px;
}
.ai-model-name {
  flex: none;
  white-space: nowrap;
}
.ai-model-note {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  color: var(--el-text-color-placeholder);
}
/* 引用笔记选择器：一行一篇，名字左、时间右淡显 */
.ai-note-picker {
  max-height: 280px;
  overflow-y: auto;
}
.ai-note-row {
  display: flex;
  align-items: baseline;
  gap: 12px;
}
.ai-note-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ai-note-time {
  flex: none;
  font-size: 12px;
  color: var(--el-text-color-placeholder);
}
.ai-note-empty {
  padding: 12px 0;
  text-align: center;
  font-size: 12px;
  color: var(--el-text-color-placeholder);
}
.ai-thinking-select {
  flex-shrink: 0;
  width: 76px;
}
.ai-reasoning {
  margin-bottom: 4px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
  border-left: 2px solid var(--el-border-color);
  padding-left: 6px;
}
.ai-reasoning summary {
  cursor: pointer;
  user-select: none;
}
.ai-reasoning-live {
  display: inline-block;
  vertical-align: bottom;
  max-width: calc(100% - 5.5em);
  margin-left: 8px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  color: var(--el-text-color-placeholder);
}
.ai-reasoning-text {
  max-height: 120px;
  overflow-y: auto;
  white-space: pre-wrap;
  word-break: break-word;
  margin-top: 4px;
}
.ai-send {
  flex-shrink: 0;
  margin: 0;
}
</style>

<style>
/* 模型下拉：候选项要放「id + 补充说明」，宽度不能跟着输入框走 */
.ai-model-popper .el-select-dropdown {
  width: 480px;
}
.ai-model-popper .el-select-dropdown__wrap {
  max-height: 360px;
}
.ai-model-popper .el-select-group__title {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
/* 引用笔记弹层：勾选框自带的行高在小面板里会顶得太开 */
.ai-note-popper .el-checkbox {
  display: flex;
  align-items: center;
  height: auto;
  margin-right: 0;
  padding: 6px 0;
}
.ai-note-popper .el-checkbox__label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
}
.ai-note-popper .el-checkbox:last-of-type {
  padding-bottom: 8px;
}
.ai-md {
  white-space: normal;
  font-size: 13px;
  line-height: 1.55;
}
.ai-md > :first-child {
  margin-top: 0;
}
.ai-md > :last-child {
  margin-bottom: 0;
}
.ai-md p {
  margin: 4px 0;
}
.ai-md h1,
.ai-md h2,
.ai-md h3,
.ai-md h4,
.ai-md h5,
.ai-md h6 {
  margin: 8px 0 4px;
  font-size: 14px;
}
.ai-md ul,
.ai-md ol {
  margin: 4px 0;
  padding-left: 18px;
}
.ai-md li {
  margin: 2px 0;
}
.ai-md code {
  background: var(--el-fill-color);
  padding: 1px 4px;
  border-radius: 4px;
  font-size: 12px;
}
.ai-md pre {
  background: var(--el-fill-color);
  padding: 8px 10px;
  border-radius: 6px;
  overflow-x: auto;
  margin: 6px 0;
}
.ai-md pre code {
  background: transparent;
  padding: 0;
}
.ai-md blockquote {
  margin: 6px 0;
  padding: 2px 10px;
  border-left: 3px solid var(--el-border-color);
  color: var(--el-text-color-secondary);
}
.ai-md table {
  border-collapse: collapse;
  margin: 6px 0;
}
.ai-md th,
.ai-md td {
  border: 1px solid var(--el-border-color-lighter);
  padding: 3px 8px;
  font-size: 12px;
}
.ai-md a {
  color: var(--el-color-primary);
}
html.dark .ai-md .hljs {
  color: #c9d1d9;
}
html.dark .ai-md .hljs-comment,
html.dark .ai-md .hljs-quote {
  color: #8b949e;
}
html.dark .ai-md .hljs-keyword,
html.dark .ai-md .hljs-doctag,
html.dark .ai-md .hljs-template-tag,
html.dark .ai-md .hljs-type {
  color: #ff7b72;
}
html.dark .ai-md .hljs-title,
html.dark .ai-md .hljs-title.function_,
html.dark .ai-md .hljs-title.class_ {
  color: #d2a8ff;
}
html.dark .ai-md .hljs-attr,
html.dark .ai-md .hljs-attribute,
html.dark .ai-md .hljs-literal,
html.dark .ai-md .hljs-meta,
html.dark .ai-md .hljs-number,
html.dark .ai-md .hljs-operator,
html.dark .ai-md .hljs-variable,
html.dark .ai-md .hljs-selector-attr,
html.dark .ai-md .hljs-selector-class,
html.dark .ai-md .hljs-selector-id {
  color: #79c0ff;
}
html.dark .ai-md .hljs-string,
html.dark .ai-md .hljs-regexp {
  color: #a5d6ff;
}
html.dark .ai-md .hljs-built_in,
html.dark .ai-md .hljs-symbol,
html.dark .ai-md .hljs-bullet,
html.dark .ai-md .hljs-link {
  color: #ffa657;
}
html.dark .ai-md .hljs-section,
html.dark .ai-md .hljs-name {
  color: #7ee787;
}
</style>
