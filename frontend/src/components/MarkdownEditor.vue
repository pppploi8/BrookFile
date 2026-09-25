<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, useSlots, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLineGutter,
  highlightActiveLine,
  drawSelection,
  rectangularSelection,
  highlightSpecialChars,
} from '@codemirror/view'
import { EditorState, Compartment } from '@codemirror/state'
import type { Extension } from '@codemirror/state'
import { markdown } from '@codemirror/lang-markdown'
import { languages } from '@codemirror/language-data'
import { oneDark } from '@codemirror/theme-one-dark'
import { defaultKeymap, indentWithTab, history, historyKeymap } from '@codemirror/commands'
import { syntaxHighlighting, defaultHighlightStyle, bracketMatching, foldGutter, indentOnInput } from '@codemirror/language'
import { searchKeymap, highlightSelectionMatches } from '@codemirror/search'
import { closeBrackets, closeBracketsKeymap, autocompletion, completionKeymap } from '@codemirror/autocomplete'
import { useThemeStore } from '@/stores/theme'

const props = withDefaults(
  defineProps<{
    modelValue: string
    /** 协作模式：文档由 Yjs 承载（yCollab 由页面经 extensions 注入），不回写 modelValue */
    collab?: boolean
    /** 页面注入的额外扩展（协作绑定、渲染刷新监听等） */
    extensions?: readonly Extension[]
    showSave?: boolean
    showUpload?: boolean
    /** 上传文件，返回可写入 markdown 的引用路径；返回 null 表示失败 */
    upload?: (file: File, isImage: boolean) => Promise<string | null>
  }>(),
  {
    collab: false,
    extensions: () => [],
    showSave: false,
    showUpload: false,
  },
)

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
  (e: 'save'): void
}>()

const { t } = useI18n()
const slots = useSlots()
const themeStore = useThemeStore()

const inputEl = ref<HTMLElement | null>(null)
const imageInputRef = ref<HTMLInputElement | null>(null)
const fileInputRef = ref<HTMLInputElement | null>(null)
const view = shallowRef<EditorView | null>(null)
const themeCompartment = new Compartment()

function createExtensions(): Extension[] {
  return [
    lineNumbers(),
    highlightActiveLineGutter(),
    highlightSpecialChars(),
    history(),
    foldGutter(),
    drawSelection(),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    autocompletion(),
    rectangularSelection(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...searchKeymap,
      ...historyKeymap,
      ...completionKeymap,
      indentWithTab,
    ]),
    markdown({ codeLanguages: languages }),
    EditorView.lineWrapping,
    themeCompartment.of(themeStore.isDark ? oneDark : []),
    EditorView.theme({
      '&': { height: '100%', fontSize: '14px' },
      '.cm-scroller': { overflow: 'auto' },
    }),
    ...props.extensions,
    EditorView.updateListener.of((update) => {
      if (update.docChanged && !props.collab) emit('update:modelValue', update.state.doc.toString())
    }),
  ]
}

function rebuild(): void {
  const parent = inputEl.value
  if (!parent) return
  view.value?.destroy()
  view.value = null
  while (parent.firstChild) parent.removeChild(parent.firstChild)
  view.value = new EditorView({
    state: EditorState.create({ doc: props.modelValue || '', extensions: createExtensions() }),
    parent,
  })
}

function insertText(text: string): void {
  const v = view.value
  if (!v) return
  const { from, to } = v.state.selection.main
  v.dispatch({ changes: { from, to, insert: text } })
  v.focus()
}

function insertFormat(type: string): void {
  const v = view.value
  if (!v) return
  const { from, to } = v.state.selection.main
  const selectedText = v.state.sliceDoc(from, to)
  let insertLiteral = ''
  let cursorOffset = 0
  switch (type) {
    case 'bold': insertLiteral = `**${selectedText || 'bold text'}**`; cursorOffset = selectedText ? 0 : 2; break
    case 'italic': insertLiteral = `*${selectedText || 'italic text'}*`; cursorOffset = selectedText ? 0 : 1; break
    case 'link': insertLiteral = `[${selectedText || 'link text'}](url)`; cursorOffset = selectedText ? 0 : 1; break
    case 'unorderedList': insertLiteral = `- ${selectedText || 'list item'}`; break
    case 'orderedList': insertLiteral = `1. ${selectedText || 'list item'}`; break
    case 'heading': insertLiteral = `## ${selectedText || 'Heading'}`; break
    case 'horizontalRule': insertLiteral = '\n---\n'; break
    case 'table': insertLiteral = `\n| ${t('notes.tableCol1')} | ${t('notes.tableCol2')} | ${t('notes.tableCol3')} |\n| --- | --- | --- |\n| ${t('notes.tableContent')} | ${t('notes.tableContent')} | ${t('notes.tableContent')} |\n`; break
    default: return
  }
  const anchor = from + insertLiteral.length - cursorOffset
  v.dispatch({
    changes: { from, to, insert: insertLiteral },
    selection: type !== 'horizontalRule' && selectedText
      ? { anchor: from, head: from + insertLiteral.length }
      : { anchor },
  })
  v.focus()
}

async function uploadFile(file: File, isImage: boolean): Promise<void> {
  if (!props.upload) return
  const path = await props.upload(file, isImage)
  if (!path) return
  insertText(isImage ? `![${file.name}](<${path}>)` : `[${file.name}](<${path}>)`)
}

async function onPaste(e: ClipboardEvent): Promise<void> {
  if (!props.upload || !view.value?.hasFocus) return
  const items = e.clipboardData?.items
  if (!items) return
  for (const item of items) {
    if (item.type.startsWith('image/')) {
      e.preventDefault()
      e.stopPropagation()
      e.stopImmediatePropagation()
      const file = item.getAsFile()
      if (!file) continue
      await uploadFile(file, true)
      break
    }
  }
}

function onImageUpload(e: Event): void {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (file) void uploadFile(file, true)
}

function onFileUpload(e: Event): void {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (file) void uploadFile(file, false)
}

function scrollToLine(line: number): void {
  const v = view.value
  if (!v) return
  const total = v.state.doc.lines
  const info = v.state.doc.line(Math.min(Math.max(1, line), total))
  v.dispatch({
    selection: { anchor: info.from },
    effects: EditorView.scrollIntoView(info.from, { y: 'center' }),
  })
  v.focus()
}

function applyTheme(): void {
  view.value?.dispatch({ effects: themeCompartment.reconfigure(themeStore.isDark ? oneDark : []) })
}

watch(() => themeStore.isDark, applyTheme)

// 非协作模式下外部内容变化要同步进编辑器；协作模式的文档由 yCollab 承载，不接管
watch(() => props.modelValue, (value) => {
  const v = view.value
  if (!v || props.collab) return
  if (v.state.doc.toString() === value) return
  v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } })
})

// extensions 变化（切换协作绑定、切换笔记）意味着编辑器要整体重建
watch(() => props.extensions, rebuild)

onMounted(rebuild)

onBeforeUnmount(() => {
  view.value?.destroy()
  view.value = null
})

defineExpose({ insertText, scrollToLine, focus: () => view.value?.focus() })
</script>

<template>
  <div class="md-editor">
    <div class="md-toolbar">
      <el-tooltip :content="t('notes.toolbar.bold')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('bold')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M15.6 10.79c.97-.67 1.65-1.77 1.65-2.79 0-2.26-1.75-4-4-4H7v14h7.04c2.09 0 3.71-1.7 3.71-3.79 0-1.52-.86-2.82-2.15-3.42zM10 6.5h3c.83 0 1.5.67 1.5 1.5s-.67 1.5-1.5 1.5H10v-3zm3.5 9H10v-3h3.5c.83 0 1.5.67 1.5 1.5s-.67 1.5-1.5 1.5z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip :content="t('notes.toolbar.italic')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('italic')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M10 4v3h2.21l-3.42 8H6v3h8v-3h-2.21l3.42-8H18V4z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip :content="t('notes.toolbar.link')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('link')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M3.9 12c0-1.71 1.39-3.1 3.1-3.1h4V7H7c-2.76 0-5 2.24-5 5s2.24 5 5 5h4v-1.9H7c-1.71 0-3.1-1.39-3.1-3.1zM8 13h8v-2H8v2zm9-6h-4v1.9h4c1.71 0 3.1 1.39 3.1 3.1s-1.39 3.1-3.1 3.1H15v1.9h4c2.76 0 5-2.24 5-5s-2.24-5-5-5z"/></svg>
        </span>
      </el-tooltip>
      <div class="md-toolbar-divider"></div>
      <el-tooltip :content="t('notes.toolbar.unorderedList')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('unorderedList')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M4 10.5c-.83 0-1.5.67-1.5 1.5s.67 1.5 1.5 1.5 1.5-.67 1.5-1.5-.67-1.5-1.5-1.5zm0-6c-.83 0-1.5.67-1.5 1.5S3.17 7.5 4 7.5 5.5 6.83 5.5 6 4.83 4.5 4 4.5zm0 12c-.83 0-1.5.68-1.5 1.5s.68 1.5 1.5 1.5 1.5-.68 1.5-1.5-.68-1.5-1.5-1.5zM7 19h14v-2H7v2zm0-6h14v-2H7v2zm0-8v2h14V5H7z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip :content="t('notes.toolbar.orderedList')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('orderedList')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M2 17h2v.5H3v1h1v.5H2v1h3v-4H2v1zm1-9h1V4H2v1h1v3zm-1 3h1.8L2 13.1v.9h3v-1H3.2L5 10.9V10H2v1zm5-6v2h14V5H7zm0 14h14v-2H7v2zm0-6h14v-2H7v2z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip :content="t('notes.toolbar.heading')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('heading')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M11 7h2v10h-2zm4 6h2v4h-2zm-8-4h2v8H7zm8-2h2v2h-2z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip :content="t('notes.toolbar.horizontalRule')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('horizontalRule')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M2 11h20v2H2z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip :content="t('notes.toolbar.table')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="insertFormat('table')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M3 3v18h18V3H3zm8 14H5v-4h6v4zm0-6H5V7h6v4zm8 6h-6v-4h6v4zm0-6h-6V7h6v4z"/></svg>
        </span>
      </el-tooltip>
      <div v-if="showUpload || showSave || !!slots.tools" class="md-toolbar-divider"></div>
      <slot name="tools" />
      <el-tooltip v-if="showUpload" :content="t('notes.toolbar.imageUpload')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="imageInputRef?.click()">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M21 19V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2zM8.5 13.5l2.5 3.01L14.5 12l4.5 6H5l3.5-4.5z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip v-if="showUpload" :content="t('notes.toolbar.fileUpload')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="fileInputRef?.click()">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M14 2H6c-1.1 0-1.99.9-1.99 2L4 20c0 1.1.89 2 1.99 2H18c1.1 0 2-.9 2-2V8l-6-6zm2 14h-3v3h-2v-3H8v-2h3v-3h2v3h3v2zm-3-7V3.5L18.5 9H13z"/></svg>
        </span>
      </el-tooltip>
      <el-tooltip v-if="showSave" :content="t('notes.save')" placement="top" :show-after="500">
        <span class="md-toolbar-btn" @click="emit('save')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M17 3H5c-1.11 0-2 .9-2 2v14c0 1.1.89 2 2 2h14c1.1 0 2-.9 2-2V7l-4-4zm-5 16c-1.66 0-3-1.34-3-3s1.34-3 3-3 3 1.34 3 3-1.34 3-3 3zm3-10H5V5h10v4z"/></svg>
        </span>
      </el-tooltip>
    </div>
    <div ref="inputEl" class="md-input" @paste.capture="onPaste"></div>
    <input ref="imageInputRef" type="file" accept="image/*" style="display:none" @change="onImageUpload" />
    <input ref="fileInputRef" type="file" style="display:none" @change="onFileUpload" />
  </div>
</template>

<style scoped>
.md-editor {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
}
.md-toolbar {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 6px 10px;
  background: var(--el-fill-color-lighter);
  border-bottom: 1px solid var(--el-border-color-lighter);
  flex-shrink: 0;
  flex-wrap: wrap;
}
.md-toolbar-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: 4px;
  cursor: pointer;
  color: var(--el-text-color-regular);
  transition: all 0.2s;
}
.md-toolbar-btn:hover {
  background: var(--el-fill-color);
  color: var(--el-color-primary);
}
.md-toolbar-divider {
  width: 1px;
  height: 18px;
  background: var(--el-border-color-lighter);
  margin: 0 6px;
}
.md-input {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}
</style>
