<template>
  <div class="videos">
    <div class="path-bar">
      <el-button-group class="nav-buttons">
        <el-button :icon="ArrowLeft" :disabled="historyIndex <= 0" title="后退" @click="goBack" />
        <el-button :icon="ArrowRight" :disabled="historyIndex >= history.length - 1" title="前进" @click="goForward" />
        <el-button :icon="Top" :disabled="!listing || listing.path === ''" title="上一级" @click="goUp" />
      </el-button-group>
      <div ref="crumbBar" class="crumbs">
        <button class="crumb" :class="{ current: !crumbs.length }" @click="openPath('')">根目录</button>
        <template v-for="(crumb, index) in crumbs" :key="crumb.path">
          <span class="crumb-sep">›</span>
          <button
            class="crumb"
            :class="{ current: index === crumbs.length - 1 }"
            :title="crumb.name"
            @click="openPath(crumb.path)"
          >{{ crumb.name }}</button>
        </template>
      </div>
      <el-input
        v-model="query"
        class="search"
        clearable
        :prefix-icon="Search"
        placeholder="搜索当前文件夹"
      />
      <el-button class="refresh-btn" :icon="Refresh" :loading="loading" @click="reload">刷新</el-button>
      <el-select v-model="sortBy" class="sort-select">
        <el-option label="按名称" value="name" />
        <el-option label="按修改时间" value="mtime" />
        <el-option label="按大小" value="size" />
      </el-select>
      <el-button-group class="view-switch">
        <el-button
          :type="viewMode === 'grid' ? 'primary' : 'default'"
          :icon="Grid"
          title="图标"
          @click="viewMode = 'grid'"
        />
        <el-button
          :type="viewMode === 'list' ? 'primary' : 'default'"
          :icon="List"
          title="列表"
          @click="viewMode = 'list'"
        />
      </el-button-group>
    </div>

    <el-alert
      v-if="error"
      class="error-tip"
      type="error"
      :title="error"
      :closable="false"
      show-icon
    />

    <div class="explorer" v-loading="loading && !entries.length">
      <div v-if="!loading && !visibleEntries.length && !error" class="empty">
        <el-empty :description="query ? '没有匹配的视频' : '这个文件夹还是空的'">
          <el-button v-if="query" @click="query = ''">清除搜索</el-button>
        </el-empty>
      </div>
      <div v-else-if="viewMode === 'list'" class="rows">
        <div
          v-for="item in visibleEntries"
          :key="item.path"
          class="row"
          :class="{ selected: selectedPath === item.path, folder: item.isDir }"
          @click="onEntryClick(item)"
          @dblclick="openItem(item)"
        >
          <div class="row-thumb" :class="item.isDir ? 'thumb-folder' : 'thumb-video'">
            <template v-if="item.isDir">
              <el-icon class="row-folder-icon"><Folder /></el-icon>
            </template>
            <template v-else>
              <img v-if="thumbs[item.path]" class="thumb-img" :src="thumbs[item.path]" :alt="item.name" />
              <div v-else class="thumb-art" :class="`art-${artIndex(item.name)}`">
                <el-icon class="art-icon"><Film /></el-icon>
                <el-icon v-if="pendingThumbs[item.path]" class="is-loading thumb-spin"><Loading /></el-icon>
              </div>
            </template>
          </div>
          <div class="row-name" :title="item.name">{{ item.name }}</div>
          <div class="row-ext">{{ item.isDir ? '' : item.ext }}</div>
          <div class="row-size">{{ item.isDir ? '' : formatBytes(item.size) }}</div>
          <div class="row-date">{{ item.mtime ? item.mtime.slice(0, 10) : '' }}</div>
          <div class="row-duration">{{ item.isDir || !item.duration ? '' : formatDuration(item.duration) }}</div>
          <div class="row-state" :class="item.state">{{ item.isDir ? '' : stateText(item) }}</div>
        </div>
      </div>
      <div v-else class="grid">
        <article
          v-for="item in visibleEntries"
          :key="item.path"
          class="tile"
          :class="{ selected: selectedPath === item.path, folder: item.isDir }"
          @click="onEntryClick(item)"
          @dblclick="openItem(item)"
        >
          <div class="thumb" :class="item.isDir ? 'thumb-folder' : 'thumb-video'">
            <template v-if="item.isDir">
              <el-icon class="folder-icon"><Folder /></el-icon>
            </template>
            <template v-else>
              <img v-if="thumbs[item.path]" class="thumb-img" :src="thumbs[item.path]" :alt="item.name" />
              <div v-else class="thumb-art" :class="`art-${artIndex(item.name)}`">
                <el-icon class="art-icon"><Film /></el-icon>
                <el-icon v-if="pendingThumbs[item.path]" class="is-loading thumb-spin"><Loading /></el-icon>
              </div>
              <span class="ext-badge">{{ item.ext || '视频' }}</span>
              <span v-if="item.duration" class="duration">{{ formatDuration(item.duration) }}</span>
              <div class="hover-play"><el-icon><VideoPlay /></el-icon></div>
            </template>
          </div>
          <div class="caption">
            <div class="name" :title="item.name">{{ item.name }}</div>
            <div class="meta">
              <template v-if="item.isDir">文件夹</template>
              <template v-else>{{ formatBytes(item.size) }}<template v-if="item.mtime"> · {{ item.mtime.slice(0, 10) }}</template></template>
            </div>
            <div v-if="!item.isDir" class="state" :class="item.state">{{ stateText(item) }}</div>
          </div>
        </article>
      </div>
    </div>

    <el-dialog
      v-model="playerVisible"
      :title="playerItem?.name || '播放器'"
      width="min(1180px, 96vw)"
      :close-on-click-modal="false"
      @opened="observePlayer"
      @close="stopPlayback"
      @closed="onPlayerClosed"
    >
      <div class="player-layout">
        <div
          ref="playerMain"
          class="player-main"
          :class="{ 'pseudo-full': pseudoFull, 'controls-hidden': isFullscreen && !controlsVisible, 'rotated-full': rotatedFull }"
          @pointermove="onPlayerPointerMove"
          @pointerdown="onPlayerPointerMove"
          @pointerup="onPlayerPointerMove"
          @pointerleave="onPlayerPointerLeave"
        >
          <div class="player-frame">
            <div class="player-stage" @click="onStageClick" @dblclick="onStageDblClick" @pointerdown="onStagePointerDown">
              <video
                ref="videoEl"
                class="player-video"
                playsinline
                preload="metadata"
                @loadedmetadata="onLoadedMetadata"
                @resize="onVideoResize"
                @timeupdate="onTimeUpdate"
                @play="onPlay"
                @pause="onPause"
                @ended="onEnded"
                @error="onVideoError"
              />
              <button v-if="!playing && !playError && !wasmLoading" class="stage-toggle" @click.stop="togglePlay" @dblclick.stop>
                <el-icon><VideoPlay /></el-icon>
              </button>
              <span v-if="playError" class="stage-error">无法播放</span>
              <div v-if="wasmLoading" class="stage-loading">
                <el-icon class="is-loading"><Loading /></el-icon>
              </div>
            </div>
            <div class="player-bar">
              <el-button text class="icon-btn" @click="togglePlay">
                <el-icon><VideoPause v-if="playing" /><VideoPlay v-else /></el-icon>
              </el-button>
              <span class="time">{{ formatTime(displayTime) }}</span>
              <div
                ref="progressBar"
                class="player-progress"
                :class="{ dragging: draggingProgress }"
                @pointerdown="onProgressPointerDown"
                @pointermove="onProgressPointerMove"
                @pointerup="onProgressPointerUp"
                @pointercancel="onProgressPointerCancel"
              >
                <span class="player-progress-fill" :style="{ width: `${progressPercent}%` }" />
                <span v-if="duration > 0" class="player-progress-thumb" :style="{ left: `${progressPercent}%` }" />
              </div>
              <span class="time">{{ formatTime(duration) }}</span>
              <div class="volume">
                <el-button text class="icon-btn" :class="{ off: muted || volume === 0 }" @click="toggleMute">
                  <svg class="speaker" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round">
                    <path d="M4 9.5v5a1 1 0 0 0 1 1h3.2l4.3 3.4V5.1L8.2 8.5H5a1 1 0 0 0-1 1z" fill="currentColor" stroke="none" />
                    <g v-if="muted || volume === 0">
                      <path d="M16.4 9.6l5 4.8M21.4 9.6l-5 4.8" />
                    </g>
                    <g v-else>
                      <path d="M16.4 9.3a4 4 0 0 1 0 5.4" />
                      <path v-if="volume >= 55" d="M19 6.9a7.6 7.6 0 0 1 0 10.2" />
                    </g>
                  </svg>
                </el-button>
                <el-slider v-model="volume" class="volume-slider" :show-tooltip="false" />
              </div>
              <el-button text class="icon-btn" title="全屏" @click="toggleFullscreen">
                <el-icon><FullScreen /></el-icon>
              </el-button>
            </div>
          </div>
        </div>

        <aside class="playlist" :style="playlistStyle">
          <div class="playlist-head">
            <span>播放列表</span>
            <el-switch v-model="autoNext" size="small" active-text="连播" />
          </div>
          <div ref="playlistBody" class="playlist-body">
            <button
              v-for="item in playlist"
              :key="item.path"
              class="playlist-item"
              :class="{ active: item.path === playerItem?.path }"
              @click="playItem(item)"
            >
              <span class="pl-ext">{{ item.ext || '视频' }}</span>
              <span class="pl-name" :title="item.name">{{ item.name }}</span>
              <span class="pl-time">{{ formatDuration(item.duration) }}</span>
            </button>
          </div>
          <div class="playlist-foot">
            <el-button text :icon="ArrowLeft" :disabled="!hasPrev" @click="playPrev" />
            <span class="pl-count">{{ playlistPosition }} / {{ playlist.length }}</span>
            <el-button text :icon="ArrowRight" :disabled="!hasNext" @click="playNext" />
          </div>
        </aside>
      </div>
    </el-dialog>

    <div v-if="coreLoading" class="core-mask">
      <div class="core-panel">
        <div class="core-title">正在加载 ffmpeg 内核</div>
        <div class="core-progress">
          <el-progress class="core-bar" :percentage="corePercent" :stroke-width="6" :show-text="false" />
          <span class="core-pct">{{ corePercent }}%</span>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import {
  ArrowLeft,
  ArrowRight,
  Film,
  Folder,
  FullScreen,
  Grid,
  List,
  Loading,
  Refresh,
  Search,
  Top,
  VideoPause,
  VideoPlay,
} from '@element-plus/icons-vue'
import { errorText, failThumbnail, invoke, listDir, mediaUrl, normalizePath, saveProgress, saveThumbnail, thumbnailUrl, type DirListing, type VideoEntry } from './api'
import { coreCached, coreEnv, ffmpegRuntime, onCoreProgress, thumbRuntime, type FrameResult, type MediaInfo } from './soft/ffmpeg'
import { WasmStream } from './soft/wasm-player'

const listing = ref<DirListing | null>(null)
const loading = ref(false)
const error = ref('')
const query = ref('')
const sortBy = ref<'name' | 'mtime' | 'size'>('name')
const viewMode = ref<'grid' | 'list'>('grid')
const selectedPath = ref('')
const history = ref<string[]>([])
const historyIndex = ref(-1)
const playerVisible = ref(false)
const playerItem = ref<VideoEntry | null>(null)
const playerMain = ref<HTMLElement | null>(null)
const playlistBody = ref<HTMLElement | null>(null)
const crumbBar = ref<HTMLElement | null>(null)
const playing = ref(false)
const currentTime = ref(0)
const duration = ref(0)
const playError = ref('')
const volume = ref(80)
const muted = ref(false)
const autoNext = ref(true)
const playerHeight = ref(0)
const thumbs = ref<Record<string, string>>({})
const pendingThumbs = ref<Record<string, boolean>>({})
const videoEl = ref<HTMLVideoElement | null>(null)
const progressBar = ref<HTMLElement | null>(null)
const draggingProgress = ref(false)
const scrubTime = ref<number | null>(null)
const pseudoFull = ref(false)
const rotatedFull = ref(false)
const controlsVisible = ref(true)
const playMode = ref<'native' | 'wasm'>('native')
const wasmLoading = ref(false)
const coreLoading = ref(false)
const corePercent = ref(0)
let wasmStream: WasmStream | null = null
let softTried = false
let softUsed = false
let realFullscreen = false
let controlsTimer: number | null = null
let playerObserver: ResizeObserver | null = null
let lastSavedSecond = -1
let probedVideoSize: { width: number; height: number } | null = null
const MOBILE_UA = /Android|iPhone|iPad|iPod|Mobile|HarmonyOS|OpenHarmony|Windows Phone|BlackBerry|IEMobile|Opera Mini/i
const mobileClient = MOBILE_UA.test(navigator.userAgent)

const entries = computed<VideoEntry[]>(() => listing.value?.entries || [])
const isFullscreen = computed(() => pseudoFull.value)
const selectedEntry = computed<VideoEntry | undefined>(() => entries.value.find((item) => item.path === selectedPath.value))
const crumbs = computed(() => {
  const current = listing.value?.path || ''
  if (!current) return []
  const result: Array<{ name: string; path: string }> = []
  const parts = current.split('/').filter(Boolean)
  let walk = ''
  for (const name of parts) {
    walk = walk ? `${walk}/${name}` : name
    result.push({ name, path: walk })
  }
  return result
})
const visibleEntries = computed(() => {
  const keyword = query.value.trim().toLowerCase()
  const rows = keyword ? entries.value.filter((item) => item.name.toLowerCase().includes(keyword)) : [...entries.value]
  rows.sort((left, right) => {
    if (left.isDir !== right.isDir) return left.isDir ? -1 : 1
    if (sortBy.value === 'size') return right.size - left.size
    if (sortBy.value === 'mtime') return right.mtime.localeCompare(left.mtime)
    return left.name.localeCompare(right.name, 'zh-Hans-CN')
  })
  return rows
})

const playlist = computed(() => visibleEntries.value.filter((item) => !item.isDir))
const currentPlaylistIndex = computed(() => playlist.value.findIndex((item) => item.path === playerItem.value?.path))
const playlistPosition = computed(() => Math.max(0, currentPlaylistIndex.value) + 1)
const hasPrev = computed(() => currentPlaylistIndex.value > 0)
const hasNext = computed(() => currentPlaylistIndex.value >= 0 && currentPlaylistIndex.value < playlist.value.length - 1)
const progressPercent = computed(() => {
  const total = duration.value
  return total ? Math.min(100, Math.max(0, ((scrubTime.value ?? currentTime.value) / total) * 100)) : 0
})
const displayTime = computed(() => scrubTime.value ?? currentTime.value)
const playlistStyle = computed(() =>
  playerHeight.value ? { height: `${playerHeight.value}px` } : undefined,
)

const thumbQueue: string[] = []
let thumbRunning = false

const MSE_VIDEO: Record<string, string> = {
  h264: 'avc1.42E01E',
  hevc: 'hvc1.1.6.L93.B0',
  av1: 'av01.0.05M.08',
  vp9: 'vp09.00.10.08',
  vp8: 'vp8',
}

const MSE_AUDIO: Record<string, string> = {
  aac: 'mp4a.40.2',
  mp3: 'mp4a.40.34',
  opus: 'opus',
}

function artIndex(name: string): number {
  let hash = 0
  for (let index = 0; index < name.length; index += 1) hash = (hash * 31 + name.charCodeAt(index)) >>> 0
  return hash % 6
}

function stateText(item: VideoEntry): string {
  if (item.state === 'finished') return '已看完'
  if (item.state === 'watching') return `上次看到 ${formatTime(item.position)}`
  return '从未观看'
}

function pumpThumbs(): void {
  if (thumbRunning) return
  thumbRunning = true
  void (async () => {
    while (thumbQueue.length) {
      const path = thumbQueue.shift()
      if (!path) continue
      try {
        const url = await thumbnailUrl(path)
        thumbs.value = { ...thumbs.value, [path]: url }
      } catch {
        thumbs.value = { ...thumbs.value, [path]: '' }
      }
    }
    thumbRunning = false
  })()
}

function queueThumbs(items: VideoEntry[]): void {
  for (const item of items) {
    if (item.isDir || !item.hasThumb) continue
    if (item.path in thumbs.value) continue
    if (thumbQueue.includes(item.path)) continue
    thumbQueue.push(item.path)
  }
  pumpThumbs()
}

const genQueue: Array<{ path: string; size: number }> = []
const genTried = new Set<string>()
const genRetry = new Map<string, number>()
let genRunning = false

function queueGenerate(items: VideoEntry[]): void {
  for (const item of items) {
    if (item.isDir || item.hasThumb || item.thumbFailed || !item.size) continue
    if (genTried.has(item.path)) continue
    if (genQueue.some((entry) => entry.path === item.path)) continue
    genQueue.push({ path: item.path, size: item.size })
  }
  void pumpGenerate()
}

async function pumpGenerate(): Promise<void> {
  if (genRunning) return
  genRunning = true
  while (genQueue.length) {
    if (playerVisible.value) {
      await new Promise((resolve) => setTimeout(resolve, 800))
      continue
    }
    const task = genQueue.shift()
    if (!task) continue
    genTried.add(task.path)
    try {
      const outcome = await generateThumb(task.path, task.size)
      if (outcome === 'defer') {
        const tries = (genRetry.get(task.path) || 0) + 1
        genRetry.set(task.path, tries)
        if (tries <= NATIVE_RETRY_MAX) {
          genQueue.push(task)
          await new Promise((resolve) => setTimeout(resolve, NATIVE_RETRY_DELAY))
        } else {
          const native = slowNative.get(task.path)
          void failThumbnail(task.path, 'native-slow', {
            size: task.size,
            code: native ? native.code : 0,
            elapsed: native ? native.elapsed : 0,
            tries,
          }).catch(() => {})
          slowNative.delete(task.path)
          clearPending(task.path)
        }
      }
    } catch (error) {
      clearPending(task.path)
    }
  }
  genRunning = false
}

async function ensureCore(target = ffmpegRuntime): Promise<void> {
  if (target.loaded) return
  const cached = await coreCached()
  let timer: ReturnType<typeof setTimeout> | null = null
  if (!cached) {
    timer = setTimeout(() => {
      if (!target.loaded) {
        coreLoading.value = true
        corePercent.value = 0
      }
    }, 250)
  }
  const off = onCoreProgress((percent) => {
    if (coreLoading.value) corePercent.value = percent
  })
  try {
    await target.load()
  } finally {
    if (timer) clearTimeout(timer)
    off()
    coreLoading.value = false
  }
  if (!cached) {
    const env = coreEnv()
    const stored = await coreCached()
    if (!stored) reportDiag('core-cache-miss', env)
  }
}

const THUMB_TIMEOUT = 60000
const NATIVE_META_TIMEOUT = 45000
const NATIVE_SEEK_TIMEOUT = 45000
const NATIVE_RETRY_MAX = 2
const NATIVE_RETRY_DELAY = 3000

type WaitOutcome = 'ok' | 'timeout' | number

function waitMedia(video: HTMLVideoElement, event: string, timeout: number): Promise<WaitOutcome> {
  return new Promise((resolve) => {
    let settled = false
    const finish = (value: WaitOutcome): void => {
      if (settled) return
      settled = true
      video.removeEventListener(event, onEvent)
      video.removeEventListener('error', onError)
      clearTimeout(timer)
      resolve(value)
    }
    const onEvent = (): void => finish('ok')
    const onError = (): void => finish(video.error ? video.error.code : 0)
    const timer = setTimeout(() => finish('timeout'), timeout)
    video.addEventListener(event, onEvent, { once: true })
    video.addEventListener('error', onError, { once: true })
  })
}

function nextFrame(video: HTMLVideoElement, timeout: number): Promise<void> {
  return new Promise((resolve) => {
    let settled = false
    const finish = (): void => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      resolve()
    }
    const timer = setTimeout(finish, timeout)
    const request = (video as unknown as { requestVideoFrameCallback?: (cb: () => void) => void })
      .requestVideoFrameCallback
    if (typeof request === 'function') request.call(video, finish)
    else setTimeout(finish, 50)
  })
}

interface NativeThumb {
  blob: Blob | null
  reason: 'ok' | 'unsupported' | 'slow'
  code: number
  elapsed: number
}

async function nativeThumb(url: string): Promise<NativeThumb> {
  const began = Date.now()
  const fail = (reason: 'unsupported' | 'slow', code: number): NativeThumb => ({
    blob: null,
    reason,
    code,
    elapsed: Date.now() - began,
  })
  const video = document.createElement('video')
  video.preload = 'metadata'
  video.muted = true
  video.playsInline = true
  video.src = url
  try {
    if (video.readyState < 1) {
      const meta = await waitMedia(video, 'loadedmetadata', NATIVE_META_TIMEOUT)
      if (meta === 'timeout') return fail('slow', 0)
      if (meta !== 'ok') return fail(meta === 2 ? 'slow' : 'unsupported', meta)
    }
    const duration = Number.isFinite(video.duration) ? video.duration : 0
    const targets = duration > 12 ? [Math.min(10, duration * 0.1), 0.5] : [Math.max(0.1, duration * 0.25), 0.5]
    let lastCode = 0
    for (const at of targets) {
      video.currentTime = at
      let seek: WaitOutcome = 'ok'
      if (video.seeking) seek = await waitMedia(video, 'seeked', NATIVE_SEEK_TIMEOUT)
      else if (video.readyState < 2) seek = await waitMedia(video, 'loadeddata', NATIVE_SEEK_TIMEOUT)
      if (seek === 'timeout') {
        lastCode = 0
        continue
      }
      if (seek !== 'ok') return fail(seek === 2 ? 'slow' : 'unsupported', seek)
      await nextFrame(video, 1500)
      if (!video.videoWidth || !video.videoHeight) continue
      const width = 480
      const canvas = document.createElement('canvas')
      canvas.width = width
      canvas.height = Math.max(1, Math.round((video.videoHeight / video.videoWidth) * width))
      const context2d = canvas.getContext('2d')
      if (!context2d) return fail('unsupported', 0)
      context2d.drawImage(video, 0, 0, canvas.width, canvas.height)
      const blob = await new Promise<Blob | null>((resolve) => {
        canvas.toBlob((value) => resolve(value), 'image/jpeg', 0.82)
      })
      if (!blob) return fail('unsupported', 0)
      return { blob, reason: 'ok', code: 0, elapsed: Date.now() - began }
    }
    return fail('slow', lastCode)
  } catch {
    return fail('unsupported', 0)
  } finally {
    video.removeAttribute('src')
    video.load()
  }
}

function reportDiag(kind: string, detail: Record<string, unknown>): void {
  void invoke('report', { kind, detail: JSON.stringify(detail) }).catch(() => {})
}

async function frameWithTimeout(url: string, size: number, at: number): Promise<FrameResult> {
  let timer: ReturnType<typeof setTimeout> | null = null
  const timeout = new Promise<FrameResult>((resolve) => {
    timer = setTimeout(() => {
      resolve({ bytes: null, code: -1, logs: ['THUMB_TIMEOUT'], elapsed: THUMB_TIMEOUT, stats: {} })
    }, THUMB_TIMEOUT)
  })
  const result = await Promise.race([thumbRuntime.frame(url, size, at), timeout])
  if (timer) clearTimeout(timer)
  return result
}

type ThumbOutcome = 'ok' | 'defer' | 'failed'

const slowNative = new Map<string, NativeThumb>()

function clearPending(path: string): void {
  if (!(path in pendingThumbs.value)) return
  const next = { ...pendingThumbs.value }
  delete next[path]
  pendingThumbs.value = next
}

async function generateThumb(path: string, size: number): Promise<ThumbOutcome> {
  const url = mediaUrl(path)
  if (!url) return 'failed'
  pendingThumbs.value = { ...pendingThumbs.value, [path]: true }
  const native = await nativeThumb(url)
  if (native.blob) {
    await saveThumbnail(path, native.blob)
    thumbs.value = { ...thumbs.value, [path]: URL.createObjectURL(native.blob) }
    slowNative.delete(path)
    clearPending(path)
    return 'ok'
  }
  if (native.reason === 'slow') {
    slowNative.set(path, native)
    return 'defer'
  }
  await ensureCore(thumbRuntime)
  const began = Date.now()
  let result = await frameWithTimeout(url, size, 10)
  if (!result.bytes && result.code !== -1) {
    result = await frameWithTimeout(url, size, 0)
  }
  const elapsed = Date.now() - began
  clearPending(path)
  if (!result.bytes) {
    if (result.code === -1) thumbRuntime.abort()
    void failThumbnail(path, 'ffmpeg', {
      size,
      code: result.code,
      elapsed,
      stats: result.stats,
      logs: result.logs.slice(-6),
      nativeCode: native.code,
    }).catch(() => {})
    return 'failed'
  }
  const blob = new Blob([result.bytes], { type: 'image/jpeg' })
  await saveThumbnail(path, blob)
  thumbs.value = { ...thumbs.value, [path]: URL.createObjectURL(blob) }
  if (elapsed > 5000) {
    reportDiag('thumb-slow', { path, size, elapsed, stats: result.stats, native: false })
  }
  return 'ok'
}

async function openPath(path: string, pushHistory = true): Promise<void> {
  const target = normalizePath(path || '')
  loading.value = true
  error.value = ''
  try {
    const result = await listDir(target)
    listing.value = result
    queueGenerate(result.entries)
    selectedPath.value = ''
    query.value = ''
    void nextTick(() => {
      const bar = crumbBar.value
      if (bar) bar.scrollLeft = bar.scrollWidth
    })
    if (pushHistory) {
      const next = history.value.slice(0, historyIndex.value + 1)
      if (next[next.length - 1] !== result.path) next.push(result.path)
      history.value = next
      historyIndex.value = next.length - 1
    }
  } catch (value) {
    error.value = errorText(value)
  } finally {
    loading.value = false
  }
}

async function reload(): Promise<void> {
  await openPath(listing.value?.path || '', false)
}

function goBack(): void {
  if (historyIndex.value <= 0) return
  historyIndex.value -= 1
  void openPath(history.value[historyIndex.value], false)
}

function goForward(): void {
  if (historyIndex.value >= history.value.length - 1) return
  historyIndex.value += 1
  void openPath(history.value[historyIndex.value], false)
}

function goUp(): void {
  const current = listing.value
  if (!current || current.path === '') return
  void openPath(current.parent)
}

function selectItem(item: VideoEntry): void {
  selectedPath.value = item.path
}

function onEntryClick(item: VideoEntry): void {
  selectItem(item)
  if (window.matchMedia('(max-width: 720px)').matches) openItem(item)
}

function openItem(item: VideoEntry): void {
  if (item.isDir) {
    void openPath(item.path)
    return
  }
  playItem(item)
}

function playItem(item: VideoEntry): void {
  if (item.isDir) return
  if (playerItem.value && videoEl.value) {
    void persistProgress()
  }
  destroyWasm()
  softTried = false
  playMode.value = 'native'
  probedVideoSize = null
  playerItem.value = item
  currentTime.value = 0
  duration.value = item.duration || 0
  playing.value = false
  playError.value = ''
  lastSavedSecond = -1
  playerVisible.value = true
  void nextTick(() => {
    const video = videoEl.value
    if (!video) return
    video.volume = volume.value / 100
    video.muted = muted.value
    video.src = mediaUrl(item.path)
    void video.play().catch(() => {
      playing.value = false
    })
  })
}

function destroyWasm(): void {
  wasmStream?.destroy()
  wasmStream = null
  wasmLoading.value = false
  ffmpegRuntime.abort()
}

function stopPlayback(): void {
  const video = videoEl.value
  if (video) {
    try {
      video.pause()
    } catch {
    }
    video.removeAttribute('src')
    video.load()
  }
  destroyWasm()
}

function pickMode(info: MediaInfo): { encode: boolean; mime: string } {
  const videoCodec = info.video ? MSE_VIDEO[info.video.codec] || '' : ''
  const audioCodec = info.audio ? MSE_AUDIO[info.audio.codec] || '' : ''
  if (videoCodec && (!info.audio || audioCodec) && window.MediaSource) {
    const mime = `video/mp4; codecs="${videoCodec}${info.audio ? ',' + audioCodec : ''}"`
    if (MediaSource.isTypeSupported(mime)) return { encode: false, mime }
  }
  return { encode: true, mime: `video/mp4; codecs="avc1.42E01E${info.audio ? ',mp4a.40.2' : ''}"` }
}

function onWasmFailed(): void {
  destroyWasm()
  playMode.value = 'native'
  playError.value = 'failed'
}

async function startWasm(): Promise<void> {
  const item = playerItem.value
  if (!item || wasmStream || wasmLoading.value) return
  wasmLoading.value = true
  playError.value = ''
  playMode.value = 'wasm'
  try {
    await ensureCore()
    if (softUsed) {
      await ffmpegRuntime.restart()
      softUsed = false
    }
    softUsed = true
    const url = mediaUrl(item.path)
    let info = await ffmpegRuntime.probe(url, item.size)
    if (!info.video && (info.duration <= 0)) {
      await ffmpegRuntime.restart()
      info = await ffmpegRuntime.probe(url, item.size)
    }
    if (info.duration > 0) duration.value = info.duration
    probedVideoSize = info.video && info.video.width > 0 && info.video.height > 0 ? { width: info.video.width, height: info.video.height } : null
    updateFullscreenRotation()
    const mode = pickMode(info)
    const video = videoEl.value
    if (!video) throw new Error('NO_VIDEO')
    const stream = new WasmStream({
      url,
      size: item.size,
      info,
      video,
      encode: mode.encode,
      single: !mode.encode,
      mime: mode.mime,
      onError: () => onWasmFailed(),
    })
    wasmStream = stream
    const total = info.duration || item.duration || 0
    const resume = item.state === 'finished' ? 0 : item.position || 0
    const startAt = resume > 2 && total > 0 && resume < total - 3 ? resume : 0
    await stream.start(startAt)
    video.volume = volume.value / 100
    video.muted = muted.value
    await video.play().catch(() => {
      playing.value = false
    })
    if (total > 0 && !item.duration) {
      void saveProgress(item.path, startAt, total)
        .then(() => applyLocalProgress(item.path, startAt, total))
        .catch(() => {})
    }
  } catch (error) {
    onWasmFailed()
  } finally {
    wasmLoading.value = false
  }
}

async function seekWasm(target: number): Promise<void> {
  if (!wasmStream) return
  if (wasmStream.single) {
    const video = videoEl.value
    if (video) video.currentTime = target
    return
  }
  wasmLoading.value = true
  try {
    await wasmStream.seek(target)
    await videoEl.value?.play().catch(() => {
      playing.value = false
    })
  } catch {
    onWasmFailed()
  } finally {
    wasmLoading.value = false
  }
}

function playPrev(): void {
  if (!hasPrev.value) return
  playItem(playlist.value[currentPlaylistIndex.value - 1])
}

function playNext(): void {
  if (!hasNext.value) return
  playItem(playlist.value[currentPlaylistIndex.value + 1])
}

function togglePlay(): void {
  const video = videoEl.value
  if (!video) return
  if (video.paused) void video.play().catch(() => {})
  else video.pause()
}

function toggleMute(): void {
  muted.value = !muted.value
  if (videoEl.value) videoEl.value.muted = muted.value
}

function onLoadedMetadata(): void {
  const video = videoEl.value
  if (!video) return
  const total = Number.isFinite(video.duration) ? video.duration : 0
  if (total > 0) duration.value = total
  updateFullscreenRotation()
  if (playMode.value !== 'native') return
  const entry = playerItem.value
  const start = entry && entry.state === 'finished' ? 0 : entry?.position || 0
  if (start > 2 && duration.value > 0 && start < duration.value - 3) {
    video.currentTime = start
  }
  video.volume = volume.value / 100
  video.muted = muted.value
  if (entry && !entry.duration && duration.value > 0 && entry.position === 0) {
    const path = entry.path
    const totalDuration = duration.value
    void saveProgress(path, 0, totalDuration)
      .then(() => applyLocalProgress(path, 0, totalDuration))
      .catch(() => {})
  }
  void video.play().catch(() => {
    playing.value = false
  })
}

function onVideoResize(): void {
  updateFullscreenRotation()
}

function onTimeUpdate(): void {
  const video = videoEl.value
  if (!video) return
  currentTime.value = video.currentTime
  const second = Math.floor(video.currentTime)
  if (second - lastSavedSecond >= 5) {
    lastSavedSecond = second
    void persistProgress()
  }
}

function onPlay(): void {
  playing.value = true
  playError.value = ''
}

function onPause(): void {
  playing.value = false
  void persistProgress()
}

function onEnded(): void {
  playing.value = false
  currentTime.value = duration.value
  void persistProgress(duration.value)
  if (autoNext.value && hasNext.value) playNext()
}

function onVideoError(): void {
  playing.value = false
  if (playMode.value === 'wasm' || softTried) {
    playError.value = 'failed'
    return
  }
  softTried = true
  void startWasm()
}

function seekTo(target: number): void {
  const total = duration.value
  const clamped = Math.min(total || target, Math.max(0, target))
  currentTime.value = clamped
  if (wasmStream) {
    void seekWasm(clamped)
    return
  }
  const video = videoEl.value
  if (!video) return
  try {
    video.currentTime = clamped
  } catch {
    // 部分浏览器在元数据未就绪时拒绝 seek，忽略即可
  }
}

let progressPointerId: number | null = null

function progressRatio(event: PointerEvent): number {
  const bar = progressBar.value
  if (!bar) return 0
  const rect = bar.getBoundingClientRect()
  if (rect.width <= 0) return 0
  return Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width))
}

function updateScrub(event: PointerEvent): void {
  const total = duration.value
  if (!total) return
  scrubTime.value = progressRatio(event) * total
}

function onProgressPointerDown(event: PointerEvent): void {
  if (!duration.value) return
  if (event.pointerType === 'mouse' && event.button !== 0) return
  const bar = progressBar.value
  if (!bar) return
  event.preventDefault()
  progressPointerId = event.pointerId
  draggingProgress.value = true
  try {
    bar.setPointerCapture(event.pointerId)
  } catch {
    // 指针捕获失败时仍可点击定位
  }
  updateScrub(event)
}

function onProgressPointerMove(event: PointerEvent): void {
  if (!draggingProgress.value || event.pointerId !== progressPointerId) return
  event.preventDefault()
  updateScrub(event)
}

function onProgressPointerUp(event: PointerEvent): void {
  if (!draggingProgress.value || event.pointerId !== progressPointerId) return
  updateScrub(event)
  const target = scrubTime.value
  finishProgressDrag()
  if (target !== null) seekTo(target)
}

function onProgressPointerCancel(event: PointerEvent): void {
  if (event.pointerId !== progressPointerId) return
  finishProgressDrag()
}

function finishProgressDrag(): void {
  const bar = progressBar.value
  if (bar && progressPointerId !== null) {
    try {
      bar.releasePointerCapture(progressPointerId)
    } catch {
      // 未捕获时忽略
    }
  }
  progressPointerId = null
  draggingProgress.value = false
  scrubTime.value = null
}

let stagePointerType = 'mouse'

function onStagePointerDown(event: PointerEvent): void {
  stagePointerType = event.pointerType || 'mouse'
}

function onStageClick(): void {
  if (playError.value || wasmLoading.value || !videoEl.value) return
  togglePlay()
}

function onStageDblClick(): void {
  if (stagePointerType === 'touch') return
  void toggleFullscreen()
}

async function persistProgress(position?: number): Promise<void> {
  const item = playerItem.value
  const video = videoEl.value
  const path = item?.path
  if (!path || !item) return
  const at = position ?? currentTime.value
  const total = duration.value || item.duration || 0
  if (!Number.isFinite(at) || at <= 0) return
  applyLocalProgress(path, at, total)
  try {
    await saveProgress(path, at, total)
  } catch {
    // 进度写盘失败不影响播放
  }
}

function applyLocalProgress(path: string, position: number, total: number): void {
  const target = listing.value?.entries.find((entry) => entry.path === path)
  if (!target) return
  target.position = position
  target.duration = total
  const tail = Math.min(15, total * 0.02)
  if (total > 0 && position >= total - tail) target.state = 'finished'
  else if (position > 0) target.state = 'watching'
}

function clearControlsTimer(): void {
  if (controlsTimer !== null) {
    window.clearTimeout(controlsTimer)
    controlsTimer = null
  }
}

function armControlsTimer(): void {
  clearControlsTimer()
  if (!isFullscreen.value || !playing.value) return
  controlsTimer = window.setTimeout(() => {
    controlsTimer = null
    if (isFullscreen.value && playing.value) controlsVisible.value = false
  }, 2500)
}

function showControls(): void {
  controlsVisible.value = true
  armControlsTimer()
}

function onPlayerPointerMove(): void {
  if (!isFullscreen.value) return
  showControls()
}

function onPlayerPointerLeave(event: PointerEvent): void {
  if (event.pointerType !== 'mouse') return
  if (!isFullscreen.value || !playing.value) return
  controlsVisible.value = false
}

function readVideoSize(): { width: number; height: number } | null {
  const video = videoEl.value
  if (video && video.videoWidth > 0 && video.videoHeight > 0) return { width: video.videoWidth, height: video.videoHeight }
  return probedVideoSize
}

function updateFullscreenRotation(): void {
  if (!pseudoFull.value || !mobileClient) {
    rotatedFull.value = false
    return
  }
  const size = readVideoSize()
  if (!size) {
    rotatedFull.value = false
    return
  }
  const videoLandscape = size.width > size.height
  const viewportLandscape = window.innerWidth > window.innerHeight
  rotatedFull.value = videoLandscape !== viewportLandscape
}

async function toggleFullscreen(): Promise<void> {
  if (pseudoFull.value) {
    pseudoFull.value = false
    rotatedFull.value = false
    if (document.fullscreenElement) void document.exitFullscreen()
    return
  }
  const target = playerMain.value || (document.querySelector('.player-main') as HTMLElement | null)
  if (!target) return
  pseudoFull.value = true
  controlsVisible.value = true
  updateFullscreenRotation()
  try {
    await target.requestFullscreen()
    realFullscreen = true
  } catch {
    realFullscreen = false
  }
  updateFullscreenRotation()
  armControlsTimer()
}

function onFullscreenChange(): void {
  if (!document.fullscreenElement && realFullscreen) {
    realFullscreen = false
    pseudoFull.value = false
    rotatedFull.value = false
  }
  updateFullscreenRotation()
}

function onPlayerClosed(): void {
  finishProgressDrag()
  if (playerItem.value) void persistProgress()
  clearControlsTimer()
  controlsVisible.value = true
  destroyWasm()
  softTried = false
  playMode.value = 'native'
  playing.value = false
  pseudoFull.value = false
  rotatedFull.value = false
  probedVideoSize = null
  currentTime.value = 0
  duration.value = 0
  playError.value = ''
  playerItem.value = null
  playerObserver?.disconnect()
  playerObserver = null
  playerHeight.value = 0
  if (document.fullscreenElement) void document.exitFullscreen()
}

function observePlayer(): void {
  const main = playerMain.value
  if (!main) return
  playerHeight.value = main.offsetHeight
  playerObserver?.disconnect()
  playerObserver = new ResizeObserver(() => {
    playerHeight.value = playerMain.value?.offsetHeight || 0
  })
  playerObserver.observe(main)
  void revealActiveItem()
}

async function revealActiveItem(): Promise<void> {
  await nextTick()
  const body = playlistBody.value
  if (!body) return
  const active = body.querySelector('.playlist-item.active') as HTMLElement | null
  if (!active) return
  const top = active.offsetTop
  const bottom = top + active.offsetHeight
  if (top < body.scrollTop) body.scrollTop = top
  else if (bottom > body.scrollTop + body.clientHeight) body.scrollTop = bottom - body.clientHeight
}

watch(
  () => playerItem.value?.path,
  () => {
    if (playerVisible.value) void revealActiveItem()
  },
)

watch(visibleEntries, (items) => queueThumbs(items), { immediate: true })

watch(isFullscreen, (value) => {
  clearControlsTimer()
  controlsVisible.value = true
  if (value) armControlsTimer()
})

watch(playing, (value) => {
  if (!isFullscreen.value) return
  if (value) {
    armControlsTimer()
    return
  }
  clearControlsTimer()
  controlsVisible.value = true
})

watch(volume, (value) => {
  const video = videoEl.value
  if (video) video.volume = value / 100
  if (value > 0 && muted.value) {
    muted.value = false
    if (video) video.muted = false
  }
})

function formatTime(value: number): string {
  const total = Math.max(0, Math.round(value))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = total % 60
  const mm = String(minutes).padStart(2, '0')
  const ss = String(seconds).padStart(2, '0')
  return hours > 0 ? `${hours}:${mm}:${ss}` : `${mm}:${ss}`
}

function formatBytes(value: number): string {
  if (!value) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let size = value
  let index = 0
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024
    index += 1
  }
  return `${size >= 100 || index === 0 ? Math.round(size) : size.toFixed(1)} ${units[index]}`
}

function formatDuration(value: number): string {
  if (!value) return '--:--'
  const total = Math.max(0, Math.round(value))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = total % 60
  const mm = String(minutes).padStart(2, '0')
  const ss = String(seconds).padStart(2, '0')
  return hours > 0 ? `${hours}:${mm}:${ss}` : `${mm}:${ss}`
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && pseudoFull.value) {
    pseudoFull.value = false
    rotatedFull.value = false
    return
  }
  if (playerVisible.value) return
  const target = event.target as HTMLElement | null
  if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return
  if (event.key === 'Backspace') {
    event.preventDefault()
    goUp()
    return
  }
  if (event.key === 'Enter' && selectedEntry.value) {
    event.preventDefault()
    openItem(selectedEntry.value)
  }
}

onMounted(async () => {
  await openPath('')
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('resize', updateFullscreenRotation)
  window.addEventListener('orientationchange', updateFullscreenRotation)
  document.addEventListener('fullscreenchange', onFullscreenChange)
})

onUnmounted(() => {
  clearControlsTimer()
  finishProgressDrag()
  destroyWasm()
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('resize', updateFullscreenRotation)
  window.removeEventListener('orientationchange', updateFullscreenRotation)
  document.removeEventListener('fullscreenchange', onFullscreenChange)
})
</script>

<style scoped>
.core-mask {
  position: fixed;
  inset: 0;
  z-index: 4000;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.45);
}

.core-panel {
  width: min(360px, 84vw);
  padding: 18px 20px;
  border-radius: 12px;
  background: var(--el-bg-color);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.24);
}

.core-title {
  margin-bottom: 12px;
  font-size: 14px;
  text-align: center;
}

.core-progress {
  display: flex;
  align-items: center;
  gap: 10px;
}

.core-bar {
  flex: 1;
  min-width: 0;
}

.core-pct {
  flex: none;
  width: 36px;
  font-size: 12px;
  text-align: right;
  color: var(--el-text-color-secondary);
}

.videos {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-height: 0;
  height: 100%;
  padding: 16px;
}

.search {
  width: 200px;
  flex: none;
}

.path-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  padding: 8px 10px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 10px;
  background: var(--el-bg-color);
}

.nav-buttons .el-button {
  margin-left: 0;
}

.crumbs {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 160px;
  flex: 1;
  overflow-x: auto;
  scrollbar-width: none;
}

.crumbs::-webkit-scrollbar {
  display: none;
}

.crumb {
  border: none;
  background: transparent;
  color: var(--el-text-color-regular);
  font-size: 13px;
  padding: 4px 8px;
  border-radius: 6px;
  cursor: pointer;
  white-space: nowrap;
}

.crumb:hover {
  background: var(--el-fill-color-light);
}

.crumb.current {
  color: var(--el-text-color-primary);
  font-weight: 600;
}

.crumb-sep {
  color: var(--el-text-color-placeholder);
  font-size: 12px;
}

.sort-select {
  width: 120px;
  flex: none;
}

.error-tip {
  border-radius: 8px;
}

.explorer {
  flex: 1;
  min-height: 280px;
  overflow: auto;
  padding: 2px;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(204px, 1fr));
  gap: 18px;
  align-content: start;
}

.tile {
  border: 1px solid transparent;
  border-radius: 10px;
  padding: 10px;
  touch-action: manipulation;
  cursor: default;
  user-select: none;
}

.tile:hover {
  background: var(--el-fill-color-light);
}

.tile.selected {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}

.thumb {
  position: relative;
  aspect-ratio: 16 / 9;
  border-radius: 7px;
  overflow: hidden;
  background: var(--el-fill-color);
}

.thumb-folder {
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--el-fill-color-lighter);
}

.folder-icon {
  font-size: 54px;
  color: var(--el-color-warning);
}

.thumb-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.thumb-art {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--el-text-color-secondary);
  font-size: 30px;
}

.art-0 {
  background: linear-gradient(135deg, var(--el-color-primary-light-5), var(--el-fill-color-dark));
}

.art-1 {
  background: linear-gradient(135deg, var(--el-color-danger-light-5), var(--el-fill-color-dark));
}

.art-2 {
  background: linear-gradient(135deg, var(--el-color-success-light-5), var(--el-fill-color-dark));
}

.art-3 {
  background: linear-gradient(135deg, var(--el-color-warning-light-5), var(--el-fill-color-dark));
}

.art-4 {
  background: linear-gradient(135deg, var(--el-color-info-light-5), var(--el-fill-color-dark));
}

.art-5 {
  background: linear-gradient(135deg, var(--el-color-primary-light-7), var(--el-color-success-light-8));
}

.art-icon {
  opacity: 0.8;
}

.thumb-spin {
  position: absolute;
  right: 7px;
  top: 7px;
  font-size: 16px;
  color: var(--el-color-primary);
}

.ext-badge {
  position: absolute;
  left: 7px;
  bottom: 7px;
  padding: 1px 5px;
  border-radius: 4px;
  background: rgba(0, 0, 0, 0.62);
  color: #fff;
  font-size: 10px;
  line-height: 16px;
  letter-spacing: 0.02em;
}

.duration {
  position: absolute;
  right: 7px;
  bottom: 7px;
  padding: 1px 5px;
  border-radius: 4px;
  background: rgba(0, 0, 0, 0.62);
  color: #fff;
  font-size: 10px;
  line-height: 16px;
}

.hover-play {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.28);
  color: #fff;
  font-size: 34px;
  opacity: 0;
  transition: opacity 0.15s ease;
}

.thumb-video:hover .hover-play {
  opacity: 1;
}

.caption {
  padding: 9px 4px 5px;
  min-height: 64px;
}

.name {
  font-size: 12px;
  line-height: 1.45;
  color: var(--el-text-color-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.meta {
  margin-top: 3px;
  font-size: 11px;
  color: var(--el-text-color-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state {
  margin-top: 2px;
  font-size: 11px;
  color: var(--el-text-color-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state.watching {
  color: var(--el-color-primary);
}

.state.finished {
  color: var(--el-text-color-placeholder);
}

.rows {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.row {
  display: grid;
  grid-template-columns: 64px minmax(0, 1fr) 54px 84px 90px 58px 76px;
  align-items: center;
  gap: 10px;
  padding: 5px 8px;
  border: 1px solid transparent;
  border-radius: 8px;
  cursor: default;
  user-select: none;
  touch-action: manipulation;
}

.row:hover {
  background: var(--el-fill-color-light);
}

.row.selected {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}

.row-thumb {
  position: relative;
  width: 64px;
  height: 36px;
  border-radius: 5px;
  overflow: hidden;
  background: var(--el-fill-color);
}

.row-folder-icon {
  font-size: 22px;
  color: var(--el-color-warning);
}

.row-name {
  font-size: 12px;
  color: var(--el-text-color-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-ext,
.row-size,
.row-date,
.row-duration {
  font-size: 11px;
  color: var(--el-text-color-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-duration {
  text-align: right;
}

.row-state {
  font-size: 11px;
  color: var(--el-text-color-secondary);
  text-align: right;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-state.watching {
  color: var(--el-color-primary);
}

.row-state.finished {
  color: var(--el-text-color-placeholder);
}

.empty {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 260px;
}

.player-layout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) clamp(200px, 28%, 320px);
  align-items: start;
  gap: 16px;
}

.player-main {
  min-width: 0;
}

.player-main.controls-hidden,
.player-main.controls-hidden * {
  cursor: none;
}

.player-stage {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  aspect-ratio: 16 / 9;
  border-radius: 8px;
  background: #0b0b0c;
  color: #fff;
  overflow: hidden;
  cursor: pointer;
  touch-action: manipulation;
}

.player-video {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  background: #000;
}

.stage-error {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  color: rgba(255, 255, 255, 0.7);
  font-size: 12px;
}

.stage-loading {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: rgba(255, 255, 255, 0.82);
  font-size: 24px;
}

.stage-toggle {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 64px;
  height: 64px;
  border: 1px solid rgba(255, 255, 255, 0.24);
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.12);
  color: #fff;
  cursor: pointer;
  font-size: 28px;
  transition: transform 0.15s ease, background 0.15s ease;
}

.stage-toggle:hover {
  background: rgba(255, 255, 255, 0.2);
  transform: translate(-50%, -50%) scale(1.04);
}

.player-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
  font-size: 11px;
  color: var(--el-text-color-secondary);
  transition: opacity 0.24s ease, transform 0.24s ease;
}

.controls-hidden .player-bar {
  opacity: 0;
  transform: translateY(10px);
  pointer-events: none;
}

.icon-btn {
  padding: 4px;
  color: var(--el-text-color-regular);
  font-size: 16px;
}

.icon-btn.off {
  color: var(--el-text-color-placeholder);
}

.speaker {
  display: block;
  width: 17px;
  height: 17px;
}

.time {
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.player-progress {
  position: relative;
  flex: 1;
  min-width: 60px;
  height: 20px;
  cursor: pointer;
  touch-action: none;
  user-select: none;
}

.player-progress::before {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  top: 50%;
  height: 4px;
  margin-top: -2px;
  border-radius: 2px;
  background: var(--el-fill-color-dark);
}

.player-progress-fill {
  position: absolute;
  left: 0;
  top: 50%;
  height: 4px;
  margin-top: -2px;
  border-radius: 2px;
  background: var(--el-color-primary);
  transition: width 0.1s linear;
  pointer-events: none;
}

.player-progress-thumb {
  position: absolute;
  top: 50%;
  width: 14px;
  height: 14px;
  margin: -7px 0 0 -7px;
  border-radius: 50%;
  background: var(--el-color-primary);
  box-shadow: 0 0 0 2px var(--el-bg-color);
  transition: left 0.1s linear, transform 0.15s ease;
  pointer-events: none;
}

.player-progress.dragging .player-progress-fill,
.player-progress.dragging .player-progress-thumb {
  transition: none;
}

.player-progress.dragging .player-progress-thumb {
  transform: scale(1.2);
}

.volume {
  display: flex;
  align-items: center;
  gap: 2px;
}

.volume-slider {
  width: 72px;
}

.playlist {
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
  border-left: 1px solid var(--el-border-color-lighter);
  padding-left: 14px;
}

.playlist-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-bottom: 8px;
  font-size: 12px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.playlist-body {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  overscroll-behavior: contain;
}

.playlist-item {
  display: grid;
  grid-template-columns: 38px minmax(0, 1fr) auto;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 7px 8px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--el-text-color-regular);
  text-align: left;
  cursor: pointer;
}

.playlist-item:hover {
  background: var(--el-fill-color-light);
}

.playlist-item.active {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}

.pl-ext {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 28px;
  border-radius: 4px;
  background: var(--el-fill-color);
  color: var(--el-text-color-secondary);
  font-size: 9px;
  letter-spacing: 0.02em;
}

.pl-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
}

.pl-time {
  font-size: 10px;
  color: var(--el-text-color-secondary);
  font-variant-numeric: tabular-nums;
}

.playlist-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--el-border-color-lighter);
}

.pl-count {
  font-size: 11px;
  color: var(--el-text-color-secondary);
  font-variant-numeric: tabular-nums;
}

.player-main:fullscreen {
  display: flex;
  flex-direction: column;
  justify-content: center;
  width: 100vw;
  height: 100vh;
  padding: 0;
  background: #000;
}

.player-main:fullscreen .player-stage {
  flex: 1;
  aspect-ratio: auto;
  border-radius: 0;
}

.player-main:fullscreen .player-bar,
.player-main.pseudo-full .player-bar {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 3;
  margin-top: 0;
  padding: 32px 18px 14px;
  background: linear-gradient(to top, rgba(0, 0, 0, 0.8), rgba(0, 0, 0, 0));
  --el-text-color-regular: rgba(255, 255, 255, 0.92);
  --el-text-color-secondary: rgba(255, 255, 255, 0.72);
  --el-slider-runway-bg-color: rgba(255, 255, 255, 0.24);
}

.player-main:fullscreen .player-progress::before,
.player-main.pseudo-full .player-progress::before {
  background: rgba(255, 255, 255, 0.24);
}

.player-main:fullscreen .player-progress-thumb,
.player-main.pseudo-full .player-progress-thumb {
  box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.45);
}

.player-main.pseudo-full {
  position: fixed;
  inset: 0;
  z-index: 3000;
  display: flex;
  flex-direction: column;
  justify-content: center;
  padding: 0;
  background: #000;
}

.player-main.pseudo-full .player-stage {
  flex: 1;
  aspect-ratio: auto;
  border-radius: 0;
}

.player-main:fullscreen .player-frame,
.player-main.pseudo-full .player-frame {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.player-main.rotated-full:fullscreen,
.player-main.rotated-full.pseudo-full {
  display: block;
}

.player-main.rotated-full:fullscreen .player-frame,
.player-main.rotated-full.pseudo-full .player-frame {
  position: absolute;
  top: 50%;
  left: 50%;
  flex: none;
  width: 100vh;
  height: 100vw;
  width: 100dvh;
  height: 100dvw;
  transform: translate(-50%, -50%) rotate(90deg);
  transform-origin: center center;
}

@media (max-width: 900px) {
  .player-layout {
    grid-template-columns: minmax(0, 1fr) clamp(150px, 30%, 240px);
    gap: 10px;
  }

  .playlist {
    padding-left: 10px;
  }

  .pl-time {
    display: none;
  }

  .playlist-item {
    grid-template-columns: 32px minmax(0, 1fr);
    gap: 6px;
    padding: 6px;
  }
}

@media (max-width: 720px) {
  .videos {
    padding: 12px 10px 16px;
    gap: 10px;
  }

  .path-bar {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    padding: 8px;
  }

  .nav-buttons {
    grid-column: 1;
    display: flex;
    width: 100%;
    min-width: 0;
  }

  .nav-buttons .el-button {
    flex: 1;
    margin-left: 0;
    padding: 8px 0;
  }

  .crumbs {
    grid-column: 2 / -1;
    min-width: 0;
    height: 32px;
    padding: 0 4px;
  }

  .search {
    grid-column: 1 / -1;
    width: 100%;
  }

  .refresh-btn {
    grid-column: span 1;
    width: 100%;
    margin-left: 0;
  }

  .sort-select {
    grid-column: span 1;
    width: 100%;
  }

  .view-switch {
    grid-column: span 1;
    display: flex;
    width: 100%;
  }

  .view-switch .el-button {
    flex: 1;
    margin-left: 0;
  }

  .grid {
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 12px;
  }

  .row {
    grid-template-columns: 48px minmax(0, 1fr) auto;
    gap: 8px;
    padding: 6px;
  }

  .row-thumb {
    width: 48px;
    height: 36px;
  }

  .row-ext,
  .row-size,
  .row-duration,
  .row-state {
    display: none;
  }

  .row-name {
    display: block;
    min-width: 0;
    font-size: 13px;
  }

  .row-date {
    text-align: right;
    white-space: nowrap;
  }

  .player-layout {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }

  .player-main {
    width: 100%;
  }

  .player-stage {
    width: 100%;
  }

  .playlist {
    max-height: 180px;
    border-left: none;
    border-top: 1px solid var(--el-border-color-lighter);
    padding: 10px 0 0;
  }

  .player-bar {
    gap: 4px;
    margin-top: 6px;
  }

  .player-bar .icon-btn {
    padding: 2px;
  }

  .volume {
    display: none;
  }

  .player-main:fullscreen .player-bar,
  .player-main.pseudo-full .player-bar {
    padding: 24px 12px 10px;
  }
}

@media (max-width: 480px) {
  .videos {
    padding: 10px 8px 14px;
  }

  .grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .tile {
    padding: 6px;
  }

  .folder-icon {
    font-size: 44px;
  }

  .caption {
    min-height: 56px;
    padding: 7px 2px 3px;
  }
}
</style>
