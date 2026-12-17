<template>
  <div class="program-select">
    <el-input :model-value="modelValue" readonly :placeholder="placeholder">
      <template #append>
        <el-button @click="open">选择</el-button>
      </template>
    </el-input>
    <div v-if="!modelValue" class="program-hint">
      <span v-if="detected">自动查找：{{ detected }}</span>
      <span v-else>未自动找到，可留空，运行时自动搜索</span>
    </div>
    <el-button v-else class="program-reset" link type="primary" @click="clear">恢复自动查找</el-button>

    <el-dialog v-model="visible" title="选择本机程序" width="640px" :close-on-click-modal="false">
      <div class="path-bar">
        <el-button link :icon="ArrowUp" :disabled="!parent" @click="go(parent)">上一级</el-button>
        <span class="path-text">{{ currentPath || '选择磁盘或目录' }}</span>
      </div>
      <div v-loading="loading" class="entry-list">
        <button
          v-for="entry in entries"
          :key="entry.path"
          type="button"
          class="entry"
          :class="{ selected: selected === entry.path }"
          @click="activate(entry)"
        >
          <el-icon class="entry-icon">
            <Folder v-if="entry.kind === 'directory'" />
            <Document v-else />
          </el-icon>
          <span class="entry-name">{{ entry.name }}</span>
          <el-tag v-if="entry.executable" size="small" type="success">可执行</el-tag>
        </button>
        <div v-if="!loading && !entries.length" class="entry-empty">这个目录是空的</div>
      </div>
      <div class="manual-row">
        <span>选不到？手动填写完整路径</span>
        <el-input v-model="manualPath" placeholder="例如 /usr/bin/aria2c 或 C:\Tools\aria2c.exe" />
      </div>
      <template #footer>
        <el-button @click="visible = false">取消</el-button>
        <el-button :disabled="!selected" @click="chooseSelected">选择当前文件</el-button>
        <el-button type="primary" @click="chooseManual">使用手动路径</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { ArrowUp, Document, Folder } from '@element-plus/icons-vue'
import { browseLocal, type LocalBrowseEntry } from '@/api/system'

const props = defineProps<{
  modelValue: string
  detected?: string
  command?: string
}>()
const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const visible = ref(false)
const loading = ref(false)
const currentPath = ref('')
const parent = ref<string | null>(null)
const entries = ref<LocalBrowseEntry[]>([])
const selected = ref('')
const manualPath = ref('')

const placeholder = computed(() => props.command ? `自动查找 ${props.command}` : '自动查找')

function parentOf(path: string): string {
  const normalized = path.replace(/\\/g, '/')
  const index = normalized.lastIndexOf('/')
  if (index <= 0) return normalized.startsWith('/') ? '/' : ''
  if (index === 2 && /^[A-Za-z]:\//.test(normalized)) return path.slice(0, 3)
  return path.slice(0, index)
}

function open(): void {
  visible.value = true
  selected.value = ''
  manualPath.value = props.modelValue || ''
  const start = props.modelValue ? parentOf(props.modelValue) : ''
  load(start)
}

async function load(path: string): Promise<void> {
  loading.value = true
  try {
    const result = await browseLocal(path)
    currentPath.value = result.path
    parent.value = result.parent
    entries.value = result.entries
  } catch (value: any) {
    if (path) {
      await load('')
    } else {
      ElMessage.error(value?.message || '无法读取本机目录')
    }
  } finally {
    loading.value = false
  }
}

function go(path: string | null): void {
  if (!path) return
  selected.value = ''
  load(path)
}

function activate(entry: LocalBrowseEntry): void {
  if (entry.kind === 'directory') {
    go(entry.path)
    return
  }
  selected.value = entry.path
  manualPath.value = entry.path
}

function chooseSelected(): void {
  if (!selected.value) return
  emit('update:modelValue', selected.value)
  visible.value = false
}

function chooseManual(): void {
  const path = manualPath.value.trim()
  if (!path) {
    ElMessage.warning('请填写程序完整路径')
    return
  }
  emit('update:modelValue', path)
  visible.value = false
}

function clear(): void {
  emit('update:modelValue', '')
}
</script>

<style scoped>
.program-select {
  width: 100%;
  min-width: 0;
}

.program-hint {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 6px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.program-reset {
  margin-top: 2px;
}

.path-bar {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  margin-bottom: 10px;
}

.path-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.entry-list {
  height: 320px;
  overflow: auto;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
}

.entry {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 8px;
  padding: 9px 12px;
  border: 0;
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: transparent;
  color: var(--el-text-color-primary);
  text-align: left;
  cursor: pointer;
}

.entry:hover,
.entry.selected {
  background: var(--el-fill-color-light);
}

.entry-icon {
  flex-shrink: 0;
  color: var(--el-text-color-secondary);
}

.entry-name {
  overflow: hidden;
  flex: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
}

.entry-empty {
  padding: 40px 12px;
  color: var(--el-text-color-secondary);
  text-align: center;
  font-size: 13px;
}

.manual-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 14px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
</style>
