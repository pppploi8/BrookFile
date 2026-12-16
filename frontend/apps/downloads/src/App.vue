<template>
  <div class="downloads">
    <header class="hero">
      <div class="hero-main">
        <div class="title-row">
          <el-tag v-if="daemon.running" type="success" size="small">服务运行中</el-tag>
          <el-tag v-else type="info" size="small">服务未运行</el-tag>
        </div>
        <p class="hero-sub">
          aria2 {{ daemon.version || '—' }}
          <span v-if="daemon.running">
            · ↓ {{ formatSpeed(daemon.downloadSpeed) }}
            <template v-if="daemon.uploadSpeed > 0"> · ↑ {{ formatSpeed(daemon.uploadSpeed) }}</template>
            · {{ daemon.numActive }} 个活动任务
          </span>
        </p>
      </div>
      <div class="hero-actions">
        <el-button :icon="Refresh" :loading="loading" @click="reload(true)">刷新</el-button>
        <el-button :icon="Setting" @click="openSettings">设置</el-button>
        <el-button type="primary" :icon="Plus" @click="openAdd">添加</el-button>
      </div>
    </header>

    <div class="filter-bar">
      <el-input
        v-model="query"
        class="filter-search"
        clearable
        :prefix-icon="Search"
        placeholder="搜索文件名或链接"
      />
    </div>

    <el-alert
      v-if="error"
      class="error-alert"
      type="error"
      :title="error"
      :closable="false"
      show-icon
    />

    <div v-if="!loading && !visibleTasks.length && !error" class="empty-wrap">
      <el-empty :description="emptyText">
        <el-button v-if="hasFilter" @click="resetFilters">清除筛选</el-button>
        <el-button v-else type="primary" :icon="Plus" @click="openAdd">添加第一个下载</el-button>
      </el-empty>
    </div>

    <div v-else class="task-list" v-loading="loading && !tasks.length">
      <div class="task-list-head">
        <span>文件名</span>
        <span>进度</span>
        <span>做种率</span>
        <span>状态</span>
        <span>操作</span>
      </div>
      <div v-for="task in visibleTasks" :key="task.gid" class="task-row">
        <div class="task-name-cell">
          <span class="task-name" :title="task.filePath || task.torrentName || task.filename">{{ task.filename || task.gid }}</span>
          <div class="task-sub">
            <template v-if="task.phase === 'metadata'">
              正在解析种子信息…
            </template>
            <template v-else>
              {{ formatBytes(task.completedLength) }} / {{ formatBytes(taskTotalBytes(task)) }}
              <span v-if="task.fileCount > 1"> · 已选 {{ task.selectedCount }}/{{ task.fileCount }} 个文件</span>
              <span v-if="task.status === 'active' && !task.seeding"> · 剩余 {{ formatRemaining(task) }}</span>
            </template>
          </div>
          <div v-if="task.fileCount > 1 || task.phase === 'selection'" class="task-sub task-file-link">
            <el-button link type="primary" size="small" @click="openTaskFiles(task)">
              {{ task.phase === 'selection' ? '选择文件' : '查看文件' }}
            </el-button>
          </div>
          <div v-if="task.metadata && task.phase !== 'metadata'" class="task-sub task-tracker">
            连接 {{ task.connections }} · 种子 {{ task.numSeeders }} · Tracker {{ task.trackerCount || task.announceCount }}
          </div>
          <div v-if="task.warning" class="task-note task-warning" :title="task.warning">{{ task.warning }}</div>
          <div v-if="task.errorMessage" class="task-note task-error" :title="task.errorMessage">{{ task.errorMessage }}</div>
        </div>

        <div class="task-progress-cell">
          <div v-if="task.phase === 'metadata'" class="task-parse-state">
            <el-icon class="is-loading"><Loading /></el-icon>
            <span>解析种子…</span>
          </div>
          <el-progress
            v-else
            :percentage="task.progress"
            :status="progressStatus(task)"
            :show-text="false"
            :stroke-width="8"
          />
          <div class="task-progress-meta">
            <span>{{ task.phase === 'metadata' ? '等待种子' : `${task.progress}%` }}</span>
            <span v-if="task.phase === 'selection'">待选择文件</span>
            <span v-else-if="task.seeding">↑ {{ formatSpeed(task.uploadSpeed) }}</span>
            <span v-else-if="task.status === 'active'">{{ formatSpeed(task.downloadSpeed) }}</span>
            <span v-else-if="task.fileCount > 1">已选 {{ task.selectedCount }}/{{ task.fileCount }}</span>
            <span v-else-if="task.status === 'complete'">已完成</span>
          </div>
        </div>

        <div class="task-ratio-cell">
          <template v-if="isTorrentTask(task)">
            {{ formatRatio(task.shareRatio) }}<template v-if="task.seedRatio > 0"> / {{ formatRatio(task.seedRatio) }}</template>
          </template>
          <span v-else>—</span>
        </div>

        <div class="task-status-cell">
          <el-tag size="small" :type="statusType(task)">{{ statusLabel(task) }}</el-tag>
        </div>

        <div class="task-actions-cell">
          <el-button v-if="task.phase === 'selection'" link type="primary" :icon="FolderOpened" title="选择文件" @click="openTaskFiles(task)" />
          <el-button v-if="task.canPause" link type="primary" :icon="VideoPause" title="暂停" @click="pause(task)" />
          <el-button v-if="task.canResume" link type="primary" :icon="VideoPlay" title="继续" @click="resume(task)" />
          <el-button v-if="task.canCancel" link type="warning" :icon="Close" title="取消" @click="cancel(task)" />
          <el-button link type="danger" :icon="Delete" title="删除记录" @click="remove(task)" />
        </div>
      </div>
    </div>

    <div v-if="visibleTotal > 0" class="history-footer">
      <span>共 {{ visibleTotal }} 条</span>
      <div v-if="totalPages > 1" class="history-pager">
        <el-button size="small" :disabled="page <= 1 || loading" @click="goPage(-1)">上一页</el-button>
        <span>第 {{ page }} / {{ totalPages }} 页</span>
        <el-button size="small" :disabled="page >= totalPages || loading" @click="goPage(1)">下一页</el-button>
      </div>
    </div>

    <el-dialog v-model="deleteVisible" title="删除下载记录" width="min(440px, 92vw)" :close-on-click-modal="false">
      <div class="delete-dialog-body">
        <p class="delete-dialog-text">
          确定删除“{{ deleteTarget?.filename || deleteTarget?.gid }}”的下载记录？
        </p>
        <el-checkbox v-if="deleteHasFiles" v-model="deleteWithFile">
          {{ deleteFileCount > 1 ? `同时删除全部 ${deleteFileCount} 个文件` : '同时删除文件' }}
        </el-checkbox>
      </div>
      <template #footer>
        <el-button :disabled="deleteLoading" @click="deleteVisible = false">取消</el-button>
        <el-button type="danger" :loading="deleteLoading" @click="submitDelete">删除</el-button>
      </template>
    </el-dialog>

    <el-dialog
      v-if="addVisible"
      v-model="addVisible"
      title="添加下载"
      :width="addDialogWidth"
      :close-on-click-modal="false"
      :close-on-press-escape="addStep === 'input'"
      :show-close="addStep === 'input'"
      @closed="onAddClosed"
    >
      <template v-if="addStep === 'input'">
        <div class="add-mode-row">
          <el-radio-group v-model="addMode">
            <el-radio-button value="link">链接</el-radio-button>
            <el-radio-button value="torrent">种子文件</el-radio-button>
          </el-radio-group>
        </div>
        <el-input
          v-if="addMode === 'link'"
          v-model="addText"
          type="textarea"
          :rows="5"
          resize="vertical"
          placeholder="每行一个链接，支持 http、https、ftp、磁力链和 .torrent 地址"
        />
        <div v-else class="add-torrent-row">
          <input
            ref="torrentInput"
            class="torrent-input"
            type="file"
            accept=".torrent,application/x-bittorrent"
            @change="onTorrentPick"
          />
          <el-button :icon="FolderOpened" @click="pickTorrent">{{ torrentFile ? '重新选择' : '选择种子文件' }}</el-button>
          <span v-if="torrentName" class="torrent-name" :title="torrentName">{{ torrentName }}</span>
        </div>
      </template>

      <div v-else-if="addStep === 'parsing'" class="add-parse-state">
        <el-icon class="is-loading add-parse-icon"><Loading /></el-icon>
        <div class="add-parse-title">正在解析种子文件…</div>
        <div v-if="addQueue.length > 1" class="add-parse-sub">还有 {{ addQueue.length - 1 }} 个任务等待解析</div>
      </div>

      <div v-else-if="addStep === 'error'" class="add-parse-state">
        <el-icon class="add-parse-icon add-parse-error"><WarningFilled /></el-icon>
        <div class="add-parse-title">解析失败</div>
        <div class="add-parse-sub">{{ addParsingError }}</div>
      </div>

      <template v-else>
        <div class="file-dialog-head">
          <div class="file-dialog-name" :title="addTask?.name">{{ addTask?.name || '磁力链任务' }}</div>
          <div class="file-dialog-meta">
            共 {{ addFileCount }} 个文件
            <span> · 已选 {{ addSelected.length }} 个 · {{ formatBytes(addSelectedSize) }}</span>
          </div>
        </div>
        <div v-if="addFiles.length" class="file-scroll add-file-list">
          <table class="file-table">
            <tbody>
              <tr
                v-for="file in addFiles"
                :key="file.index"
                class="file-row"
                :class="{ selected: isAddFileSelected(file.index) }"
                @click="toggleAddFile(file.index)"
              >
                <td class="file-cell-check">
                  <el-checkbox
                    :model-value="isAddFileSelected(file.index)"
                    @click.stop="toggleAddFile(file.index)"
                  />
                </td>
                <td class="file-index">{{ file.index }}</td>
                <td class="file-name" :title="file.path || file.name">{{ file.name }}</td>
                <td class="file-size">{{ formatBytes(file.length) }}</td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-if="addFiles.length" class="file-bulk">
          <el-button link type="primary" @click="selectAllAddFiles">全选</el-button>
          <el-button link @click="clearAddFiles">清空</el-button>
        </div>
      </template>

      <template #footer>
        <div class="file-dialog-footer add-dialog-footer">
          <el-button v-if="addStep === 'input'" @click="addVisible = false">取消</el-button>
          <el-button v-else :loading="addCancelling" @click="cancelAdd">取消并删除任务</el-button>
          <el-button v-if="addStep === 'input'" type="primary" :loading="addLoading" :disabled="addMode === 'torrent' && !torrentFile" @click="submitAdd">添加任务</el-button>
          <el-button
            v-else
            type="primary"
            :loading="addStarting"
            :disabled="addStep !== 'selecting' || !addSelected.length"
            @click="confirmAddSelection"
          >下载</el-button>
        </div>
      </template>
    </el-dialog>

    <el-dialog
      v-if="selectionVisible"
      v-model="selectionVisible"
      :title="selectionMode === 'view' ? '任务文件' : '选择要下载的文件'"
      width="min(720px, 94vw)"
      class="file-dialog"
      :close-on-click-modal="false"
      :show-close="selectionMode === 'select' ? false : true"
    >
      <div class="file-dialog-head">
        <div class="file-dialog-name" :title="selectionTask?.name">{{ selectionTask?.name || '任务' }}</div>
        <div class="file-dialog-meta">
          共 {{ selectionFileCount }} 个文件
          <span v-if="selectionMode === 'select'"> · 已选 {{ selectionSelected.length }} 个 · {{ formatBytes(selectionSelectedSize) }}</span>
          <span v-if="selectionTask?.hasMore"> · 仅显示前 {{ selectionFiles.length }} 个</span>
        </div>
      </div>
      <div v-if="selectionLoading" class="file-loading">
        <el-icon class="is-loading"><Loading /></el-icon>
        <span>加载文件列表…</span>
      </div>
      <div v-else class="file-scroll">
        <table class="file-table">
          <tbody>
            <tr
              v-for="file in selectionFiles"
              :key="file.index"
              class="file-row"
              :class="{ selected: isFileSelected(file.index), disabled: selectionMode === 'view' }"
              @click="toggleFile(file.index)"
            >
              <td class="file-cell-check">
                <el-checkbox
                  :model-value="isFileSelected(file.index)"
                  :disabled="selectionMode === 'view'"
                  @click.stop="toggleFile(file.index)"
                />
              </td>
              <td class="file-index">{{ file.index }}</td>
              <td class="file-name" :title="file.path || file.name">{{ file.name }}</td>
              <td class="file-size">{{ formatBytes(file.length) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-if="selectionFiles.length && selectionMode === 'select'" class="file-bulk">
        <el-button link type="primary" @click="selectAllFiles">全选</el-button>
        <el-button link @click="clearFileSelection">清空</el-button>
      </div>
      <template #footer>
        <div class="file-dialog-footer">
          <el-button v-if="selectionMode === 'select'" :disabled="selectionStarting" @click="cancelSelection">取消并删除任务</el-button>
          <el-button
            v-if="selectionMode === 'select'"
            type="primary"
            :loading="selectionStarting"
            :disabled="!selectionSelected.length"
            @click="startSelectedFiles"
          >下载选中文件</el-button>
          <el-button v-else @click="selectionVisible = false">关闭</el-button>
        </div>
      </template>
    </el-dialog>

    <el-dialog v-if="settingsVisible" v-model="settingsVisible" title="下载设置" width="min(560px, 92vw)" :close-on-click-modal="false">
      <div class="settings-section">
        <div class="settings-label">公共 Tracker</div>
        <el-input
          v-model="trackerText"
          type="textarea"
          :rows="6"
          resize="none"
        />
      </div>
      <div class="settings-section">
        <div class="settings-label">P2P 上传上限</div>
        <el-input
          v-model="uploadLimitKb"
          type="number"
          min="0"
          step="64"
          clearable
          placeholder="无限制"
        >
          <template #append>KB/s</template>
        </el-input>
      </div>
      <div class="settings-section">
        <div class="settings-label">分享率</div>
        <el-input
          v-model="seedRatioText"
          type="number"
          min="0"
          step="0.1"
          placeholder="1"
        >
          <template #append>倍</template>
        </el-input>
      </div>
      <template #footer>
        <el-button @click="settingsVisible = false">取消</el-button>
        <el-button type="primary" :loading="settingsSaving" @click="submitSettings">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Close, Delete, FolderOpened, Loading, Plus, Refresh, Search, Setting, VideoPause, VideoPlay, WarningFilled } from '@element-plus/icons-vue'
import {
  addDownload,
  addTorrent,
  cancelTask,
  deleteTask,
  deleteTaskFile,
  getSettings,
  getTaskFiles,
  getTasks,
  pauseTask,
  resumeTask,
  saveSettings,
  startTask,
  type DaemonState,
  type DownloadTask,
  type TaskFile,
  type TaskFilesResult,
} from './api'

const tasks = ref<DownloadTask[]>([])
const daemon = ref<DaemonState>({
  running: false,
  version: '',
  downloadSpeed: 0,
  uploadSpeed: 0,
  numActive: 0,
  numWaiting: 0,
  numStopped: 0,
})
const loading = ref(false)
const error = ref('')
const query = ref('')
const appliedQuery = ref('')
const total = ref(0)
const page = ref(1)
const addVisible = ref(false)
const addText = ref('')
const addMode = ref<'link' | 'torrent'>('link')
const torrentFile = ref<File | null>(null)
const torrentInput = ref<HTMLInputElement | null>(null)
const addLoading = ref(false)
const addStep = ref<'input' | 'parsing' | 'selecting' | 'error'>('input')
const addTask = ref<TaskFilesResult | null>(null)
const addFiles = ref<TaskFile[]>([])
const addSelected = ref<number[]>([])
const addParsingError = ref('')
const addQueue = ref<Array<{ gid: string; warning: string }>>([])
const addWarnings = ref<string[]>([])
const addStarting = ref(false)
const addCancelling = ref(false)
let addPolling = false
const settingsVisible = ref(false)
const trackerText = ref('')
const uploadLimitKb = ref('0')
const seedRatioText = ref('1')
const settingsSaving = ref(false)
const deleteVisible = ref(false)
const deleteTarget = ref<DownloadTask | null>(null)
const deleteWithFile = ref(false)
const deleteLoading = ref(false)
const deleteFileCount = computed(() => {
  const target = deleteTarget.value
  if (!target) return 0
  const selected = Number(target.selectedCount || 0)
  if (selected > 0) return selected
  return Number(target.fileCount || 0) === 1 ? 1 : 0
})
const deleteHasFiles = computed(() => {
  const target = deleteTarget.value
  if (!target || deleteFileCount.value <= 0) return false
  return Number(target.completedLength || 0) > 0 || target.status === 'complete'
})
const selectionVisible = ref(false)
const selectionMode = ref<'select' | 'view'>('select')
const selectionTask = ref<TaskFilesResult | null>(null)
const selectionFiles = ref<TaskFile[]>([])
const selectionSelected = ref<number[]>([])
const selectionLoading = ref(false)
const selectionStarting = ref(false)
const pageSize = 50
const watching = new Set<string>()
const selectionQueue: string[] = []

const hasFilter = computed(() => appliedQuery.value !== '')
const totalPages = computed(() => Math.max(1, Math.ceil(total.value / pageSize)))
const emptyText = computed(() => {
  if (appliedQuery.value) return `没有匹配“${appliedQuery.value}”的下载任务`
  return '还没有下载任务'
})
const selectionFileCount = computed(() => selectionTask.value?.fileCount || selectionFiles.value.length)
const selectionSelectedSize = computed(() => {
  let totalSize = 0
  selectionSelected.value.forEach((index) => {
    const file = selectionFiles.value.find((item) => item.index === index)
    if (file) totalSize += file.length
  })
  return totalSize
})
const addFileCount = computed(() => addTask.value?.fileCount || addFiles.value.length)
const addSelectedSize = computed(() => {
  let totalSize = 0
  addSelected.value.forEach((index) => {
    const file = addFiles.value.find((item) => item.index === index)
    if (file) totalSize += file.length
  })
  return totalSize
})
const addDialogWidth = computed(() => addStep.value === 'selecting' ? 'min(720px, 94vw)' : 'min(520px, 92vw)')
const torrentName = computed(() => torrentFile.value ? torrentFile.value.name : '')
const pendingAddGids = computed(() => {
  const gids = new Set<string>()
  addQueue.value.forEach((item) => gids.add(item.gid))
  if (addStep.value !== 'input' && addTask.value && addTask.value.gid) gids.add(addTask.value.gid)
  return gids
})
const visibleTasks = computed(() => tasks.value.filter((task) => !pendingAddGids.value.has(task.gid)))
const visibleTotal = computed(() => Math.max(0, total.value - (tasks.value.length - visibleTasks.value.length)))
const TORRENT_MAX_BYTES = 2 * 1024 * 1024

let timer: number | undefined
let searchTimer: number | undefined
let watchTimer: number | undefined
let requestId = 0
let refreshing = false
let selectionRequestId = 0

function errorText(value: any): string {
  const code = String(value && (value.code || value.fail_code) || '')
  const raw = value && value.message ? String(value.message).trim() : ''
  const readable = raw && raw !== code && !/^[A-Za-z][A-Za-z0-9_]{2,}$/.test(raw) ? raw : ''
  if (code === 'DIR_NOT_READY') return '请先在“设置”里绑定数据目录和下载保存目录'
  if (code === 'DAEMON_NOT_READY') return '下载服务还没有初始化，请稍后重试'
  if (code === 'NEED_SELECTION') return '请先选择要下载的文件'
  if (code === 'TASK_NOT_READY') return '种子信息还没有解析完成，请稍后再试'
  if (code === 'TASK_ALREADY_STARTED') return '任务已经开始，不能再修改文件选择'
  if (code === 'TASK_ACTIVE') return '请先取消任务，再删除文件'
  if (code === 'FILE_NOT_FOUND') return '没有找到可删除的本地文件'
  if (code === 'URL_INVALID') return readable || '下载地址无效或无法识别，请检查后重试'
  if (code === 'TORRENT_INVALID') return readable || '种子文件无法识别或已损坏'
  if (code === 'TORRENT_TOO_LARGE') return readable || '种子文件不能超过 2 MB'
  if (code === 'ARIA2_ERROR') return readable || '下载服务调用失败，请稍后重试'
  if (code === 'NOT_FOUND') return readable || '任务不存在或已被删除'
  if (code === 'E_PROCESS' && /程序/.test(readable)) return `无法启动 aria2：${readable}`
  if (readable) return readable
  if (code === 'E_RUNTIME' || code === 'APP_RUNTIME_ERROR') return '下载服务运行出错，请稍后重试'
  if (code === 'APP_TIMEOUT') return '下载服务响应超时，请稍后重试'
  return '操作失败，请稍后重试'
}

async function loadPage(targetPage: number, manual = true): Promise<void> {
  const id = ++requestId
  const requested = Math.max(1, Math.floor(targetPage || 1))
  if (manual) loading.value = true
  try {
    const result = await getTasks({
      query: appliedQuery.value,
      offset: (requested - 1) * pageSize,
      limit: pageSize,
    })
    if (id !== requestId) return
    const lastPage = Math.max(1, Math.ceil(result.total / pageSize))
    if (result.total > 0 && !result.items.length && requested > lastPage) {
      page.value = lastPage
      await loadPage(lastPage, true)
      return
    }
    tasks.value = result.items
    daemon.value = result.daemon
    total.value = result.total
    page.value = Math.min(requested, lastPage)
    error.value = ''
  } catch (value) {
    if (id === requestId) error.value = errorText(value)
  } finally {
    if (id === requestId) loading.value = false
  }
}

async function reload(manual = true): Promise<void> {
  await loadPage(page.value, manual)
}

async function refresh(): Promise<void> {
  if (refreshing || loading.value) return
  refreshing = true
  const id = ++requestId
  const requested = page.value
  try {
    const result = await getTasks({
      query: appliedQuery.value,
      offset: (requested - 1) * pageSize,
      limit: pageSize,
    })
    if (id !== requestId) return
    const lastPage = Math.max(1, Math.ceil(result.total / pageSize))
    if (result.total > 0 && !result.items.length && requested > lastPage) {
      page.value = lastPage
      refreshing = false
      await loadPage(lastPage, true)
      return
    }
    tasks.value = result.items
    daemon.value = result.daemon
    total.value = result.total
    page.value = Math.min(requested, lastPage)
    error.value = ''
  } catch (value) {
    if (id === requestId && !error.value) error.value = errorText(value)
  } finally {
    refreshing = false
  }
}

function goPage(offset: number): void {
  const next = page.value + offset
  if (next < 1 || next > totalPages.value || loading.value) return
  loadPage(next, true)
}

function resetFilters(): void {
  if (searchTimer !== undefined) window.clearTimeout(searchTimer)
  query.value = ''
  appliedQuery.value = ''
  page.value = 1
  loadPage(1, true)
}

watch(query, () => {
  if (searchTimer !== undefined) window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    const value = query.value.trim()
    if (value === appliedQuery.value) return
    appliedQuery.value = value
    page.value = 1
    loadPage(1, true)
  }, 300)
})

function resetAddState(): void {
  addStep.value = 'input'
  addTask.value = null
  addFiles.value = []
  addSelected.value = []
  addParsingError.value = ''
  addQueue.value = []
  addWarnings.value = []
  addStarting.value = false
  addCancelling.value = false
  addLoading.value = false
  torrentFile.value = null
  if (torrentInput.value) torrentInput.value.value = ''
}

function openAdd(): void {
  addText.value = ''
  addMode.value = 'link'
  resetAddState()
  addVisible.value = true
}

function onAddClosed(): void {
  resetAddState()
  addText.value = ''
}

function beginAddTask(item: { gid: string; warning: string }): void {
  addStep.value = 'parsing'
  addTask.value = null
  addFiles.value = []
  addSelected.value = []
  addParsingError.value = ''
}

function finishAdd(message: string): void {
  const warning = addWarnings.value[0] || ''
  addVisible.value = false
  resetAddState()
  if (warning) ElMessage.warning(warning)
  else ElMessage.success(message)
  void refresh()
}

function pickTorrent(): void {
  torrentInput.value?.click()
}

function onTorrentPick(event: Event): void {
  const input = event.target as HTMLInputElement
  const file = input.files && input.files[0] ? input.files[0] : null
  input.value = ''
  if (!file) return
  if (file.size > TORRENT_MAX_BYTES) {
    ElMessage.error('种子文件不能超过 2 MB')
    return
  }
  torrentFile.value = file
}

function readFileBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => {
      const text = String(reader.result || '')
      const comma = text.indexOf(',')
      resolve(comma >= 0 ? text.slice(comma + 1) : '')
    }
    reader.onerror = () => reject(reader.error || new Error('读取种子文件失败'))
    reader.readAsDataURL(file)
  })
}

async function submitTorrent(): Promise<void> {
  const file = torrentFile.value
  if (!file) {
    ElMessage.warning('请选择种子文件')
    return
  }
  if (file.size > TORRENT_MAX_BYTES) {
    ElMessage.error('种子文件不能超过 2 MB')
    return
  }
  addLoading.value = true
  let gid = ''
  try {
    const base64 = await readFileBase64(file)
    if (!base64) throw new Error('读取种子文件失败')
    const result = await addTorrent(base64, file.name)
    gid = result.gid
    addQueue.value = [{ gid: result.gid, warning: result.warning || '' }]
    addWarnings.value = result.warning ? [result.warning] : []
    beginAddTask(addQueue.value[0])
  } catch (value) {
    if (gid) {
      try { await deleteTask(gid, true) } catch (ignored) {}
    }
    addQueue.value = []
    addWarnings.value = []
    resetAddState()
    ElMessage.error(errorText(value))
  } finally {
    addLoading.value = false
  }
}

async function submitAdd(): Promise<void> {
  if (addMode.value === 'torrent') {
    await submitTorrent()
    return
  }
  const urls = addText.value.split(/\r?\n/).map((item) => item.trim()).filter(Boolean)
  if (!urls.length) {
    ElMessage.warning('请输入下载链接')
    return
  }
  if (urls.length > 32) {
    ElMessage.warning('一次最多添加 32 个链接')
    return
  }
  const torrentUrls = urls.filter((url) => isTorrentLike(url))
  const directUrls = urls.filter((url) => !isTorrentLike(url))
  const queue: Array<{ gid: string; warning: string }> = []
  addLoading.value = true
  try {
    let warning = ''
    for (const url of directUrls) {
      const result = await addDownload([url])
      if (result.warning && !warning) warning = result.warning
      try {
        await startTask(result.gid)
      } catch (value: any) {
        if ((value && (value.code || value.fail_code)) === 'TASK_NOT_READY') {
          watching.add(result.gid)
        } else {
          throw value
        }
      }
    }

    for (const url of torrentUrls) {
      const result = await addDownload([url])
      queue.push({ gid: result.gid, warning: result.warning || '' })
      if (result.warning && !warning) warning = result.warning
    }

    if (!queue.length) {
      addVisible.value = false
      resetAddState()
      if (warning) ElMessage.warning(warning)
      else ElMessage.success('已开始下载')
      await refresh()
      return
    }

    addQueue.value = queue
    addWarnings.value = warning ? [warning] : []
    beginAddTask(queue[0])
  } catch (value) {
    for (const item of queue) {
      try { await deleteTask(item.gid, true) } catch (ignored) {}
    }
    addQueue.value = []
    resetAddState()
    ElMessage.error(errorText(value))
  } finally {
    addLoading.value = false
  }
}

function isTorrentLike(url: string): boolean {
  return /^magnet:/i.test(url) || /\.torrent(?:[?#].*)?$/i.test(url)
}

async function pollAddTask(): Promise<void> {
  if (!addVisible.value || addStep.value !== 'parsing' || !addQueue.value.length || addPolling) return
  addPolling = true
  const item = addQueue.value[0]
  try {
    const result = await getTaskFiles(item.gid)
    if (!addVisible.value || addStep.value !== 'parsing' || !addQueue.value.length || addQueue.value[0].gid !== item.gid) return
    if (!result.ready) {
      if (result.status === 'removed') {
        addQueue.value.shift()
        if (addQueue.value.length) beginAddTask(addQueue.value[0])
        else {
          addVisible.value = false
          resetAddState()
        }
        return
      }
      if (result.status === 'error') {
        addParsingError.value = result.errorMessage || '种子信息解析失败'
        addStep.value = 'error'
      }
      return
    }
    if (result.fileCount <= 1) {
      await startTask(item.gid)
      addQueue.value.shift()
      if (addQueue.value.length) beginAddTask(addQueue.value[0])
      else finishAdd('已开始下载')
      return
    }
    addTask.value = result
    addFiles.value = result.files
    addSelected.value = []
    addStep.value = 'selecting'
  } catch (value) {
    if (addQueue.value.length && addQueue.value[0].gid === item.gid && addStep.value === 'parsing') {
      addParsingError.value = errorText(value)
      addStep.value = 'error'
    }
  } finally {
    addPolling = false
  }
}

function isAddFileSelected(index: number): boolean {
  return addSelected.value.indexOf(index) >= 0
}

function toggleAddFile(index: number): void {
  const position = addSelected.value.indexOf(index)
  if (position >= 0) addSelected.value.splice(position, 1)
  else addSelected.value.push(index)
}

function selectAllAddFiles(): void {
  addSelected.value = addFiles.value.map((file) => file.index)
}

function clearAddFiles(): void {
  addSelected.value = []
}

async function confirmAddSelection(): Promise<void> {
  const task = addTask.value
  if (!task || addStep.value !== 'selecting' || !addSelected.value.length) return
  addStarting.value = true
  try {
    const indexes = addSelected.value.slice().sort((left, right) => left - right)
    await startTask(task.gid, indexes)
    addQueue.value.shift()
    if (addQueue.value.length) beginAddTask(addQueue.value[0])
    else finishAdd(`已开始下载 ${indexes.length} 个文件`)
  } catch (value) {
    ElMessage.error(errorText(value))
  } finally {
    addStarting.value = false
  }
}

async function cancelAdd(): Promise<void> {
  if (addStep.value === 'input') {
    addVisible.value = false
    return
  }
  const gids = addQueue.value.map((item) => item.gid)
  addCancelling.value = true
  for (const gid of gids) watching.delete(gid)
  let failure = ''
  try {
    for (const gid of gids) {
      try {
        await deleteTask(gid, true)
      } catch (value) {
        if (!failure) failure = errorText(value)
      }
    }
    addVisible.value = false
    resetAddState()
    await refresh()
    if (failure) ElMessage.warning(`已关闭添加弹窗，但任务清理失败：${failure}`)
    else ElMessage.success('已取消添加')
  } finally {
    addCancelling.value = false
  }
}

async function pollWatching(): Promise<void> {
  if (!watching.size) return
  const gids = Array.from(watching)
  for (const gid of gids) {
    if (!watching.has(gid)) continue
    try {
      const result = await getTaskFiles(gid)
      if (!result.ready) {
        if (result.status === 'removed') {
          watching.delete(gid)
          await refresh()
          continue
        }
        if (result.status === 'error') {
          watching.delete(gid)
          if (result.errorMessage) ElMessage.error(result.errorMessage)
          await refresh()
        }
        continue
      }
      watching.delete(gid)
      if (result.fileCount <= 1) {
        await startTask(gid)
        ElMessage.success('已开始下载')
        await refresh()
      } else {
        enqueueSelection(gid, result, 'select')
      }
    } catch (value) {
      watching.delete(gid)
      ElMessage.error(errorText(value))
    }
  }
}

function enqueueSelection(gid: string, result: TaskFilesResult, mode: 'select' | 'view'): void {
  if (selectionVisible.value) {
    if (mode === 'select' && selectionQueue.indexOf(gid) < 0) selectionQueue.push(gid)
    return
  }
  showSelection(result, mode)
}

function showSelection(result: TaskFilesResult, mode: 'select' | 'view'): void {
  selectionMode.value = mode
  selectionTask.value = result
  selectionFiles.value = result.files
  selectionSelected.value = []
  selectionVisible.value = true
  selectionLoading.value = false
}

function openNextSelection(): void {
  if (!selectionQueue.length) return
  const gid = selectionQueue.shift()
  if (!gid) return
  void loadSelection(gid, 'select')
}

async function loadSelection(gid: string, mode: 'select' | 'view'): Promise<void> {
  const request = ++selectionRequestId
  selectionMode.value = mode
  selectionVisible.value = true
  selectionLoading.value = true
  selectionFiles.value = []
  selectionSelected.value = []
  selectionTask.value = null
  try {
    const result = await getTaskFiles(gid)
    if (request !== selectionRequestId) return
    if (!result.ready) {
      selectionVisible.value = false
      ElMessage.info('文件列表还没有解析完成')
      return
    }
    showSelection(result, mode)
  } catch (value) {
    if (request === selectionRequestId) {
      selectionVisible.value = false
      ElMessage.error(errorText(value))
    }
  } finally {
    if (request === selectionRequestId) selectionLoading.value = false
  }
}

async function openTaskFiles(task: DownloadTask): Promise<void> {
  if (task.phase === 'selection') {
    await loadSelection(task.gid, 'select')
    return
  }
  await loadSelection(task.gid, 'view')
}

function isFileSelected(index: number): boolean {
  return selectionSelected.value.indexOf(index) >= 0
}

function toggleFile(index: number): void {
  if (selectionMode.value === 'view') return
  const position = selectionSelected.value.indexOf(index)
  if (position >= 0) selectionSelected.value.splice(position, 1)
  else selectionSelected.value.push(index)
}

function selectAllFiles(): void {
  if (selectionMode.value === 'view') return
  selectionSelected.value = selectionFiles.value.map((file) => file.index)
}

function clearFileSelection(): void {
  if (selectionMode.value === 'view') return
  selectionSelected.value = []
}

async function startSelectedFiles(): Promise<void> {
  const task = selectionTask.value
  if (!task || !selectionSelected.value.length) return
  selectionStarting.value = true
  try {
    const indexes = selectionSelected.value.slice().sort((left, right) => left - right)
    await startTask(task.gid, indexes)
    ElMessage.success(`已开始下载 ${indexes.length} 个文件`)
    selectionVisible.value = false
    await refresh()
    window.setTimeout(() => openNextSelection(), 0)
  } catch (value) {
    ElMessage.error(errorText(value))
  } finally {
    selectionStarting.value = false
  }
}

async function cancelSelection(): Promise<void> {
  const task = selectionTask.value
  if (!task) return
  try {
    await ElMessageBox.confirm('取消后会删除这个还没开始的任务，确定吗？', '取消选择', {
      type: 'warning',
      confirmButtonText: '取消并删除',
      cancelButtonText: '返回',
    })
  } catch (value) {
    return
  }
  selectionStarting.value = true
  try {
    await deleteTask(task.gid, true)
    ElMessage.success('已取消并删除任务')
    selectionVisible.value = false
    await refresh()
    window.setTimeout(() => openNextSelection(), 0)
  } catch (value) {
    ElMessage.error(errorText(value))
  } finally {
    selectionStarting.value = false
  }
}

async function openSettings(): Promise<void> {
  settingsVisible.value = true
  try {
    const result = await getSettings()
    trackerText.value = result.trackers.join('\n')
    uploadLimitKb.value = result.uploadLimitKb ? String(result.uploadLimitKb) : ''
    seedRatioText.value = String(result.seedRatio)
  } catch (value) {
    ElMessage.error(errorText(value))
  }
}

async function submitSettings(): Promise<void> {
  const trackers = trackerText.value.split(/\r?\n/).map((item) => item.trim()).filter(Boolean)
  const kb = uploadLimitKb.value.trim() === '' ? 0 : Number(uploadLimitKb.value)
  const ratio = seedRatioText.value.trim() === '' ? 1 : Number(seedRatioText.value)
  if (!Number.isFinite(kb) || kb < 0) {
    ElMessage.error('上传上限必须是非负数字')
    return
  }
  if (!Number.isFinite(ratio) || ratio < 0 || ratio > 100) {
    ElMessage.error('分享率必须在 0 到 100 之间')
    return
  }
  settingsSaving.value = true
  try {
    const result = await saveSettings({
      trackers,
      uploadLimit: Math.round(kb * 1024),
      seedRatio: ratio,
    })
    trackerText.value = result.trackers.join('\n')
    uploadLimitKb.value = result.uploadLimitKb ? String(result.uploadLimitKb) : ''
    seedRatioText.value = String(result.seedRatio)
    if (result.warning) ElMessage.warning(result.warning)
    else ElMessage.success('已保存下载设置')
    settingsVisible.value = false
  } catch (value) {
    ElMessage.error(errorText(value))
  } finally {
    settingsSaving.value = false
  }
}

async function pause(task: DownloadTask): Promise<void> {
  try {
    await pauseTask(task.gid)
    ElMessage.success('已暂停')
    await refresh()
  } catch (value) {
    ElMessage.error(errorText(value))
  }
}

async function resume(task: DownloadTask): Promise<void> {
  try {
    await resumeTask(task.gid)
    ElMessage.success('已继续')
    await refresh()
  } catch (value) {
    ElMessage.error(errorText(value))
  }
}

async function cancel(task: DownloadTask): Promise<void> {
  try {
    await ElMessageBox.confirm('确定取消这个下载？', '取消下载', {
      type: 'warning',
      confirmButtonText: '取消下载',
      cancelButtonText: '返回',
    })
  } catch (value) {
    return
  }
  try {
    await cancelTask(task.gid)
    ElMessage.success('已取消')
    await refresh()
  } catch (value) {
    ElMessage.error(errorText(value))
  }
}

function remove(task: DownloadTask): void {
  deleteTarget.value = task
  deleteWithFile.value = false
  deleteVisible.value = true
}

async function submitDelete(): Promise<void> {
  const task = deleteTarget.value
  if (!task) return
  const wantsFile = deleteWithFile.value
  const pending = !task.completedLength && (
    task.phase === 'metadata' || task.phase === 'selection' || task.status === 'paused'
  )
  deleteLoading.value = true
  try {
    let fileDeleted = false
    if (wantsFile) {
      if (task.canCancel) {
        await cancelTask(task.gid)
      }
      try {
        await deleteTaskFile(task.gid)
        fileDeleted = true
      } catch (value: any) {
        if ((value && (value.code || value.fail_code)) !== 'FILE_NOT_FOUND') throw value
      }
    }
    await deleteTask(task.gid, pending)
    deleteVisible.value = false
    ElMessage.success(fileDeleted ? '已删除记录和文件' : '已删除下载记录')
    await refresh()
  } catch (value) {
    ElMessage.error(errorText(value))
  } finally {
    deleteLoading.value = false
  }
}

function statusLabel(task: DownloadTask): string {
  if (task.phase === 'metadata') {
    if (task.status === 'error') return '获取种子失败'
    return '解析种子'
  }
  if (task.phase === 'selection') return '待选择文件'
  if (task.metadata && !task.metadataReady) {
    if (task.status === 'paused') return '已暂停'
    if (task.status === 'error') return '获取种子失败'
    return '获取种子信息'
  }
  if (task.metadata && task.metadataReady && task.status === 'complete') return '种子信息已获取'
  if (task.seeding) return '做种中'
  const labels: Record<string, string> = {
    active: '下载中',
    waiting: '等待中',
    paused: '已暂停',
    complete: '已完成',
    error: '失败',
    removed: '已取消',
    unknown: '状态丢失',
  }
  return labels[task.status] || task.status || '未知'
}

function statusType(task: DownloadTask): '' | 'success' | 'warning' | 'danger' | 'info' {
  if (task.phase === 'metadata') return task.status === 'error' ? 'danger' : 'warning'
  if (task.phase === 'selection') return 'warning'
  if (task.metadata && !task.metadataReady) return task.status === 'error' ? 'danger' : 'warning'
  if (task.seeding) return 'success'
  if (task.status === 'complete') return 'success'
  if (task.status === 'error' || task.status === 'unknown') return 'danger'
  if (task.status === 'paused' || task.status === 'waiting') return 'warning'
  if (task.status === 'removed') return 'info'
  return ''
}

function progressStatus(task: DownloadTask): '' | 'success' | 'exception' | 'warning' {
  if (task.phase === 'metadata') return task.status === 'error' ? 'exception' : 'warning'
  if (task.phase === 'selection') return 'warning'
  if (task.metadata && !task.metadataReady) return task.status === 'error' ? 'exception' : 'warning'
  if (task.seeding) return 'success'
  if (task.status === 'complete') return 'success'
  if (task.status === 'error' || task.status === 'unknown') return 'exception'
  if (task.status === 'paused') return 'warning'
  return ''
}

function taskTotalBytes(task: DownloadTask): number {
  if (task.selectedCount > 0 && task.selectedLength > 0) return task.selectedLength
  return Number(task.totalLength || task.fileLength || 0)
}

function formatBytes(value: number): string {
  const bytes = Number(value || 0)
  if (bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let size = bytes
  let index = 0
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024
    index += 1
  }
  return `${size >= 100 || index === 0 ? Math.round(size) : size.toFixed(1)} ${units[index]}`
}

function formatSpeed(value: number): string {
  return `${formatBytes(value)}/s`
}

function formatRatio(value: number): string {
  const num = Number(value)
  return Number.isFinite(num) ? num.toFixed(2) : '0.00'
}

function isTorrentTask(task: DownloadTask): boolean {
  return Boolean(task.metadata || task.torrentName || task.seeding)
}

function formatRemaining(task: DownloadTask): string {
  const total = taskTotalBytes(task)
  if (!total || !task.downloadSpeed) return '—'
  const seconds = Math.max(0, Math.round((total - task.completedLength) / task.downloadSpeed))
  if (seconds < 60) return `${seconds} 秒`
  if (seconds < 3600) return `${Math.floor(seconds / 60)} 分钟`
  return `${Math.floor(seconds / 3600)} 小时`
}

onMounted(() => {
  reload(true)
  timer = window.setInterval(() => refresh(), 2000)
  watchTimer = window.setInterval(() => { void pollWatching(); void pollAddTask() }, 1200)
})

onUnmounted(() => {
  if (timer !== undefined) window.clearInterval(timer)
  if (watchTimer !== undefined) window.clearInterval(watchTimer)
  if (searchTimer !== undefined) window.clearTimeout(searchTimer)
})
</script>

<style scoped>
.downloads {
  display: flex;
  min-height: 0;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
  box-sizing: border-box;
  padding: 20px;
  background: var(--el-bg-color-page);
}

.hero {
  display: flex;
  flex-shrink: 0;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 18px;
}

.hero-main {
  min-width: 0;
}

.title-row {
  display: flex;
  align-items: center;
  gap: 10px;
}

.hero-sub {
  margin: 6px 0 0;
  font-size: 13px;
  color: var(--el-text-color-secondary);
}

.hero-actions {
  display: flex;
  flex-shrink: 0;
  gap: 8px;
}

.hero-actions .el-button + .el-button {
  margin-left: 0;
}

.filter-bar {
  display: flex;
  flex-shrink: 0;
  align-items: center;
  margin-bottom: 14px;
}

.filter-search {
  width: 100%;
}

.history-footer {
  display: flex;
  flex-shrink: 0;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px;
  padding: 8px 4px 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.history-pager {
  display: flex;
  align-items: center;
  gap: 8px;
}

.history-footer .el-button {
  margin: 0;
}

.error-alert {
  margin-bottom: 16px;
}

.empty-wrap {
  display: flex;
  min-height: 0;
  flex: 1;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}

.task-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  background: var(--el-bg-color);
}

.task-list::-webkit-scrollbar {
  width: 6px;
}

.task-list::-webkit-scrollbar-thumb {
  border-radius: 3px;
  background: var(--el-border-color);
}

.task-list-head,
.task-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 150px 92px 68px 124px;
  align-items: center;
  gap: 12px;
}

.task-list-head {
  padding: 9px 14px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: var(--el-fill-color-lighter);
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.task-list-head span:last-child {
  text-align: right;
}

.task-row {
  padding: 12px 14px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}

.task-row:last-child {
  border-bottom: none;
}

.task-row:hover {
  background: var(--el-fill-color-light);
}

.task-name-cell {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 4px;
}

.task-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
  font-weight: 500;
  color: var(--el-text-color-primary);
}

.task-sub,
.task-progress-meta {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

.task-progress-cell {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 5px;
}

.task-progress-meta {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}

.task-progress-meta span:last-child {
  flex-shrink: 0;
  color: var(--el-color-primary);
}

.task-note {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
}

.task-error {
  color: var(--el-color-danger);
}

.task-warning {
  color: var(--el-color-warning);
}

.task-tracker {
  color: var(--el-text-color-placeholder);
}

.task-ratio-cell {
  color: var(--el-text-color-secondary);
  font-size: 12px;
  white-space: nowrap;
}

.task-status-cell {
  display: flex;
  justify-content: flex-start;
}

.task-actions-cell {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 2px;
}

.task-actions-cell .el-button {
  margin: 0;
}

.task-actions-cell .el-button + .el-button {
  margin-left: 2px;
}

.task-file-link {
  margin-top: -2px;
}

.task-file-link .el-button {
  height: 20px;
  padding: 0;
  font-size: 12px;
}

.task-parse-state {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 8px;
  font-size: 12px;
  color: var(--el-color-primary);
}

.add-parse-state {
  display: flex;
  min-height: 160px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  text-align: center;
}

.add-parse-icon {
  font-size: 28px;
  color: var(--el-color-primary);
}

.add-parse-icon.add-parse-error {
  color: var(--el-color-danger);
}

.add-parse-title {
  color: var(--el-text-color-primary);
  font-size: 14px;
  font-weight: 600;
}

.add-parse-sub {
  max-width: 100%;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.6;
  word-break: break-word;
}

.add-file-list {
  max-height: 46vh;
}

.add-mode-row {
  display: flex;
  margin-bottom: 12px;
}

.add-torrent-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  min-height: 92px;
}

.torrent-input {
  display: none;
}

.torrent-name {
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  color: var(--el-text-color-regular);
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.add-dialog-footer {
  width: 100%;
}

.file-dialog :deep(.el-dialog__body) {
  padding-top: 8px;
}

.file-dialog-head {
  min-width: 0;
  margin-bottom: 10px;
}

.file-dialog-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
  font-weight: 600;
}

.file-dialog-meta {
  margin-top: 4px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.file-scroll {
  max-height: 48vh;
  overflow: auto;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 6px;
  overscroll-behavior: contain;
  -webkit-overflow-scrolling: touch;
}

.file-table {
  width: max-content;
  min-width: 100%;
  border-collapse: collapse;
  font-size: 12px;
}

.file-row {
  cursor: pointer;
}

.file-row td {
  padding: 9px 10px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  vertical-align: middle;
  white-space: nowrap;
}

.file-row:last-child td {
  border-bottom: none;
}

.file-row:hover td {
  background: var(--el-fill-color-light);
}

.file-row.selected td {
  background: var(--el-color-primary-light-9);
}

.file-row.disabled {
  cursor: default;
}

.file-cell-check .el-checkbox {
  height: auto;
  margin-right: 0;
}

.file-index {
  color: var(--el-text-color-placeholder);
  font-size: 11px;
  text-align: right;
}

.file-name {
  font-size: 12px;
  line-height: 1.6;
}

.file-size {
  color: var(--el-text-color-secondary);
  font-size: 11px;
  text-align: right;
}

.file-bulk {
  display: flex;
  gap: 12px;
  padding-top: 8px;
}

.file-bulk .el-button {
  margin-left: 0;
}

.file-loading {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 120px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.file-dialog-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  flex-wrap: nowrap;
}

.file-dialog-footer .el-button {
  margin-left: 0;
}

.delete-dialog-body {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.delete-dialog-text {
  margin: 0;
  line-height: 1.6;
  word-break: break-all;
}

.settings-section + .settings-section {
  margin-top: 18px;
}

.settings-label {
  margin-bottom: 8px;
  color: var(--el-text-color-primary);
  font-size: 14px;
  font-weight: 600;
}

.settings-section :deep(.el-input-group__append) {
  padding: 0 10px;
  white-space: nowrap;
}

@media (max-width: 640px) {
  .downloads {
    padding: 10px 12px;
  }

  .hero {
    flex-direction: column;
    gap: 8px;
    margin-bottom: 10px;
  }

  .hero-sub {
    margin-top: 4px;
  }

  .hero-actions {
    width: 100%;
    gap: 6px;
  }

  .hero-actions .el-button {
    flex: 1;
    min-width: 0;
    margin-left: 0;
    padding-left: 8px;
    padding-right: 8px;
  }

  .filter-bar {
    margin-bottom: 10px;
  }

  .filter-search {
    width: 100%;
  }

  .empty-wrap .el-empty {
    padding: 8px 0;
  }

  .task-list {
    scrollbar-width: none;
  }

  .task-list::-webkit-scrollbar {
    display: none;
  }

  .task-list-head {
    display: none;
  }

  .task-row {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px 10px;
    padding: 12px;
  }

  .task-name-cell {
    grid-column: 1;
    grid-row: 1;
  }

  .task-status-cell {
    grid-column: 2;
    grid-row: 1;
    align-self: start;
    justify-content: flex-end;
  }

  .task-progress-cell {
    grid-column: 1;
    grid-row: 2;
  }

  .task-ratio-cell {
    grid-column: 2;
    grid-row: 2;
    align-self: center;
    text-align: right;
  }

  .task-actions-cell {
    grid-column: 1 / 3;
    grid-row: 3;
  }

  .file-dialog :deep(.el-dialog) {
    width: 94vw;
    margin-top: 6vh;
  }

  .file-scroll {
    max-height: 52vh;
  }

  .file-row td {
    padding: 8px;
  }

  .file-dialog-footer .el-button {
    padding: 8px 10px;
    font-size: 12px;
  }

  .file-dialog-footer {
    gap: 6px;
  }
}

/* 轻应用在 iframe 内时，后台标签页会暂停 CSS 过渡，导致弹窗停在 opacity:0。 */
:global(.dialog-fade-enter-active),
:global(.dialog-fade-leave-active) {
  transition: none !important;
}

:global(.dialog-fade-enter-from),
:global(.dialog-fade-leave-to) {
  opacity: 1 !important;
}
</style>
