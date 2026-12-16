<template>
  <div class="launcher" @click="closeMenu">
    <TransitionGroup
      name="cell"
      tag="div"
      class="grid"
      :class="{ 'grid-drop': dropTarget === 'root' }"
      @dragover.prevent="onRootDragOver"
      @dragleave="onRootDragLeave"
      @drop.prevent="onRootDrop"
    >
      <div v-if="!layoutLoaded" key="grid-loading" class="grid-loading">
        <span class="grid-spinner"></span>
      </div>
      <div
        v-for="entry in entries"
        :key="entryKey(entry)"
        class="cell"
        :class="{ dragging: isDragging(entry), 'cell-drop': isDropTarget(entry) }"
        :data-entry="entryKey(entry)"
        draggable="true"
        @dragstart="onDragStart($event, entry)"
        @dragend="onDragEnd"
        @dragover.prevent="onCellDragOver(entry)"
        @dragleave="onCellDragLeave(entry)"
        @drop.prevent.stop="onCellDrop(entry)"
        @click.stop="onEntryClick(entry)"
        @contextmenu.prevent.stop="openEntryMenu($event, entry)"
        @touchstart="onTouchStart($event, entry)"
      >
        <div v-if="entry.type === 'item'" class="tile">
          <AppIcon v-if="appOfKey(entry.key)" :app="appOfKey(entry.key)!" :size="30" />
          <el-icon v-else-if="sysOf(entry.key)" :size="30"><component :is="sysOf(entry.key)!.icon" /></el-icon>
          <div v-else class="tile-placeholder"></div>
        </div>
        <div v-else class="tile tile-folder">
          <div class="folder-preview">
            <div v-for="slot in 4" :key="slot" class="folder-slot">
              <AppIcon
                v-if="appOfKey(entry.items[slot - 1])"
                :app="appOfKey(entry.items[slot - 1])!"
                :size="15"
              />
              <el-icon v-else-if="sysOf(entry.items[slot - 1])" :size="15">
                <component :is="sysOf(entry.items[slot - 1])!.icon" />
              </el-icon>
            </div>
          </div>
        </div>
        <div class="cell-label">{{ entryLabel(entry) }}</div>
      </div>

      <div v-if="layoutLoaded && !entries.length" key="grid-empty" class="empty">
        <div class="empty-text">{{ t('launcher.noApps') }}</div>
        <el-button type="primary" @click.stop="router.push('/apps/manage')">{{ t('launcher.enableApps') }}</el-button>
      </div>
    </TransitionGroup>

    <Teleport to="body">
      <div
        v-if="touch.active && touch.moved"
        class="drag-ghost"
        :style="{ transform: `translate3d(${touch.x - 32}px, ${touch.y - 42}px, 0)` }"
      >
      <div class="tile">
        <template v-if="touch.mode === 'folder'">
          <AppIcon v-if="appOfKey(touch.key)" :app="appOfKey(touch.key)!" :size="30" />
          <el-icon v-else-if="sysOf(touch.key)" :size="30"><component :is="sysOf(touch.key)!.icon" /></el-icon>
        </template>
        <template v-else-if="ghostEntry">
          <div v-if="ghostEntry.type === 'folder'" class="folder-preview">
            <div v-for="slot in 4" :key="slot" class="folder-slot">
              <AppIcon
                v-if="appOfKey(ghostEntry.items[slot - 1])"
                :app="appOfKey(ghostEntry.items[slot - 1])!"
                :size="15"
              />
              <el-icon v-else-if="sysOf(ghostEntry.items[slot - 1])" :size="15">
                <component :is="sysOf(ghostEntry.items[slot - 1])!.icon" />
              </el-icon>
            </div>
          </div>
          <template v-else>
            <AppIcon v-if="appOfKey(ghostEntry.key)" :app="appOfKey(ghostEntry.key)!" :size="30" />
            <el-icon v-else-if="sysOf(ghostEntry.key)" :size="30"><component :is="sysOf(ghostEntry.key)!.icon" /></el-icon>
          </template>
        </template>
      </div>
      <div v-if="touch.mode === 'folder'" class="cell-label">{{ keyLabel(touch.key) }}</div>
      </div>
    </Teleport>

    <div v-if="menu.visible" class="ctx-mask" @click.stop="closeMenu"></div>

    <transition name="menu-fade">
      <div v-if="menu.visible" class="ctx-menu" :style="{ left: `${menu.x}px`, top: `${menu.y}px` }" @click.stop>
        <template v-if="menu.entry">
          <template v-if="menu.entry.type === 'item'">
            <div v-if="menu.inFolder" class="ctx-item" @click="removeFromFolder((menu.entry as { key: string }).key)">
              {{ t('launcher.moveOut') }}
            </div>
            <div v-else class="ctx-item" @click="createFolderWith((menu.entry as { key: string }).key)">
              {{ t('launcher.newFolder') }}
            </div>
          </template>
          <template v-else>
            <div class="ctx-item" @click="renameFolder(menu.entry)">{{ t('launcher.rename') }}</div>
            <div class="ctx-item ctx-danger" @click="deleteFolder(menu.entry)">{{ t('launcher.deleteFolder') }}</div>
          </template>
        </template>
      </div>
    </transition>

    <el-dialog v-model="folderOpen" :title="activeFolder?.name || ''" width="440px" class="folder-dialog" append-to-body>
      <TransitionGroup name="cell" tag="div" class="folder-grid">
        <div
          v-for="key in activeFolder?.items || []"
          :key="key"
          class="cell"
          :class="{ 'folder-lifted': touch.mode === 'folder' && touch.active && touch.key === key && !touch.moved, 'folder-dragging': folderDragKey === key }"
          :data-folder-key="key"
          draggable="true"
          @dragstart.stop="onFolderDragStart($event, key)"
          @dragover.prevent.stop="onFolderDragOver(key)"
          @dragend="onFolderDragEnd"
          @click="onFolderItemClick(key)"
          @contextmenu.prevent.stop="openFolderItemMenu($event, key)"
          @touchstart="onFolderTouchStart($event, key)"
        >
          <div class="tile">
            <AppIcon v-if="appOfKey(key)" :app="appOfKey(key)!" :size="30" />
            <el-icon v-else-if="sysOf(key)" :size="30"><component :is="sysOf(key)!.icon" /></el-icon>
          </div>
          <div class="cell-label">{{ keyLabel(key) }}</div>
        </div>
      </TransitionGroup>
    </el-dialog>
  </div>
</template>

<script lang="ts">
import { ref as vueRef } from 'vue'

interface ItemEntry {
  type: 'item'
  key: string
}

interface FolderEntry {
  type: 'folder'
  id: string
  name: string
  items: string[]
}

type Entry = ItemEntry | FolderEntry

const launcherEntries = vueRef<Entry[]>([])
const launcherReady = vueRef(false)
</script>

<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch, type Component } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessageBox } from 'element-plus'
import { Delete, Document, Share, Setting } from '@element-plus/icons-vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import { appsState, getLauncherLayout, listApps, prefsState, saveLauncherLayout, type AiApp } from '@/api/ai'
import { useAppTabsStore } from '@/stores/appTabs'
import { useAppRunnerStore } from '@/stores/appRunner'
import { useUserStore } from '@/stores/user'
import { appDisplayName } from '@/utils/appI18n'
import { isMobileClient } from '@/utils/viewport'

interface SysItem {
  id: string
  label: string
  path: string
  icon: Component
}

const { t } = useI18n()
const router = useRouter()
const tabsStore = useAppTabsStore()
const runnerStore = useAppRunnerStore()
const userStore = useUserStore()

const dragKey = ref('')
const dropTarget = ref('')
let dragHoverToken = ''
const folderDragKey = ref('')
let folderDragHoverToken = ''
const folderOpen = ref(false)
const activeFolderId = ref('')
const menu = reactive<{ visible: boolean; x: number; y: number; entry: Entry | null; inFolder: boolean }>({
  visible: false,
  x: 0,
  y: 0,
  entry: null,
  inFolder: false,
})
let saveTimer: ReturnType<typeof setTimeout> | null = null
const entries = launcherEntries
const layoutLoaded = launcherReady

const sysItems = computed<SysItem[]>(() => {
  const items: SysItem[] = [
    { id: 'files', label: t('home.categories.files'), path: '/files', icon: Document },
  ]
  if (userStore.user?.has_shares) {
    items.push({ id: 'shares', label: t('share.title'), path: '/shares', icon: Share })
  }
  if (userStore.user?.recycle_bin_enabled) {
    items.push({ id: 'recycle', label: t('home.categories.recycleBin'), path: '/recycle-bin', icon: Delete })
  }
  items.push({ id: 'manage', label: t('launcher.manageApps'), path: '/apps/manage', icon: Setting })
  return items
})

const enabledApps = computed<AiApp[]>(() => {
  const orderMap = new Map(prefsState.map(pref => [pref.appId, pref.order]))
  return appsState
    .filter(app => app.status === 'active' && app.enabled)
    .slice()
    .sort((a, b) => (orderMap.get(a.id) ?? Number.MAX_SAFE_INTEGER) - (orderMap.get(b.id) ?? Number.MAX_SAFE_INTEGER))
})

const defaultKeys = computed<string[]>(() => [
  'sys:files',
  ...enabledApps.value.map(app => `app:${app.id}`),
  ...sysItems.value.filter(item => item.id !== 'files').map(item => `sys:${item.id}`),
])

const folders = computed(() => entries.value.filter((entry): entry is FolderEntry => entry.type === 'folder'))
const activeFolder = computed(() => folders.value.find(folder => folder.id === activeFolderId.value) || null)

const appOfKey = (key?: string): AiApp | undefined => (key && key.startsWith('app:') ? appsState.find(item => item.id === key.slice(4)) : undefined)
const sysOf = (key?: string): SysItem | undefined => (key && key.startsWith('sys:') ? sysItems.value.find(item => `sys:${item.id}` === key) : undefined)

function keyLabel(key?: string): string {
  const app = appOfKey(key)
  if (app) return appDisplayName(app)
  return sysOf(key)?.label || ''
}

function folderOfItem(key: string): FolderEntry | null {
  return folders.value.find(folder => folder.items.includes(key)) || null
}

function entryKey(entry: Entry): string {
  return entry.type === 'item' ? `item-${entry.key}` : `folder-${entry.id}`
}

function entryLabel(entry: Entry): string {
  if (entry.type === 'folder') return entry.name
  return keyLabel(entry.key)
}

function isDragging(entry: Entry): boolean {
  return dragKey.value === entryKey(entry)
}

function isDropTarget(entry: Entry): boolean {
  return !!dropTarget.value && dropTarget.value === entryKey(entry)
}

function normalize(raw: Entry[]): Entry[] {
  const valid = new Set(defaultKeys.value)
  const used = new Set<string>()
  const result: Entry[] = []
  for (const entry of raw) {
    if (entry.type === 'item') {
      if (!valid.has(entry.key) || used.has(entry.key)) continue
      used.add(entry.key)
      result.push({ type: 'item', key: entry.key })
      continue
    }
    const items = entry.items.filter(key => valid.has(key) && !used.has(key))
    if (!items.length) continue
    items.forEach(key => used.add(key))
    result.push({ type: 'folder', id: entry.id, name: entry.name, items })
  }
  for (const key of defaultKeys.value) {
    if (!used.has(key)) result.push({ type: 'item', key })
  }
  return result
}

function parseLayout(layout: string): Entry[] {
  if (!layout) return []
  try {
    const data = JSON.parse(layout) as { items?: Record<string, unknown>[] }
    if (!Array.isArray(data.items)) return []
    const result: Entry[] = []
    for (const raw of data.items) {
      const type = raw.type
      if (type === 'item' && typeof raw.key === 'string') {
        result.push({ type: 'item', key: raw.key })
        continue
      }
      if (type === 'app' && typeof raw.id === 'string') {
        result.push({ type: 'item', key: `app:${raw.id}` })
        continue
      }
      if (type === 'folder' && typeof raw.id === 'string' && typeof raw.name === 'string') {
        const items = Array.isArray(raw.items)
          ? raw.items.filter((key): key is string => typeof key === 'string')
          : Array.isArray(raw.apps)
            ? (raw.apps as unknown[]).filter((id): id is string => typeof id === 'string').map(id => `app:${id}`)
            : []
        result.push({ type: 'folder', id: raw.id, name: raw.name, items })
      }
    }
    return result
  } catch {
    return []
  }
}

function scheduleSave(): void {
  if (!layoutLoaded.value) return
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    saveLauncherLayout(JSON.stringify({ items: entries.value })).catch(() => {})
  }, 500)
}

function onDragStart(event: DragEvent, entry: Entry): void {
  closeMenu()
  dragHoverToken = ''
  dragKey.value = entryKey(entry)
  event.dataTransfer?.setData('text/plain', dragKey.value)
  if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
}

function onDragEnd(): void {
  dragKey.value = ''
  dragHoverToken = ''
  dropTarget.value = ''
}

function canDropIntoFolder(target: Entry): boolean {
  return target.type === 'folder' && dragKey.value.startsWith('item-')
}

function onCellDragOver(entry: Entry): void {
  const dragged = dragKey.value
  if (!dragged) return
  const key = entryKey(entry)
  if (key === dragged) return
  if (key === dragHoverToken) return
  if (canDropIntoFolder(entry)) {
    dragHoverToken = key
    dropTarget.value = key
    return
  }
  dragHoverToken = key
  dropTarget.value = ''
  moveEntryTo(dragged, key)
}

function onCellDragLeave(entry: Entry): void {
  if (dropTarget.value === entryKey(entry)) dropTarget.value = ''
}

function onCellDrop(entry: Entry): void {
  const dragged = dragKey.value
  const intoFolder = entry.type === 'folder' && dragged.startsWith('item-')
  dropTarget.value = ''
  dragKey.value = ''
  dragHoverToken = ''
  if (!dragged) return
  if (intoFolder) addToFolder(dragged.slice(5), entry.id)
}

function onRootDragOver(event: DragEvent): void {
  if (!dragKey.value) return
  const target = event.target as HTMLElement
  if (target.closest('.cell')) return
  dropTarget.value = 'root'
}

function onRootDragLeave(event: DragEvent): void {
  const related = event.target as HTMLElement | null
  void related
  if (dropTarget.value === 'root') dropTarget.value = ''
}

function takeEntry(token: string): Entry | null {
  if (token.startsWith('item-')) {
    const key = token.slice(5)
    const folder = folderOfItem(key)
    if (folder) {
      folder.items = folder.items.filter(item => item !== key)
      if (!folder.items.length) {
        entries.value = entries.value.filter(entry => entry !== folder)
        if (activeFolderId.value === folder.id) folderOpen.value = false
      }
      return { type: 'item', key }
    }
  }
  const index = entries.value.findIndex(entry => entryKey(entry) === token)
  if (index < 0) return null
  const [removed] = entries.value.splice(index, 1)
  return removed || null
}

function moveEntryTo(sourceToken: string, targetToken: string): void {
  if (!sourceToken || !targetToken || sourceToken === targetToken) return
  const sourceIndex = entries.value.findIndex(entry => entryKey(entry) === sourceToken)
  const targetIndex = entries.value.findIndex(entry => entryKey(entry) === targetToken)
  if (sourceIndex < 0 || targetIndex < 0) return
  const source = takeEntry(sourceToken)
  if (!source) return
  if (source.type === 'folder' && targetToken === `folder-${source.id}`) {
    entries.value.push(source)
    return
  }
  const index = entries.value.findIndex(entry => entryKey(entry) === targetToken)
  if (index < 0) {
    entries.value.push(source)
    scheduleSave()
    return
  }
  entries.value.splice(sourceIndex < targetIndex ? index + 1 : index, 0, source)
  scheduleSave()
}

function moveToEnd(token: string): void {
  const source = takeEntry(token)
  if (!source) return
  entries.value.push(source)
  scheduleSave()
}

function onRootDrop(): void {
  const dragged = dragKey.value
  dropTarget.value = ''
  dragKey.value = ''
  if (!dragged) return
  moveToEnd(dragged)
}

function addToFolder(key: string, folderId: string): void {
  const target = folders.value.find(folder => folder.id === folderId)
  if (!target || target.items.includes(key)) return
  const current = folderOfItem(key)
  if (current) {
    current.items = current.items.filter(item => item !== key)
    if (!current.items.length) entries.value = entries.value.filter(entry => entry !== current)
  }
  entries.value = entries.value.filter(entry => !(entry.type === 'item' && entry.key === key))
  target.items.push(key)
  scheduleSave()
}

function removeFromFolder(key: string): void {
  closeMenu()
  const folder = folderOfItem(key)
  if (!folder) return
  folder.items = folder.items.filter(item => item !== key)
  if (!folder.items.length) {
    entries.value = entries.value.filter(entry => entry !== folder)
    if (activeFolderId.value === folder.id) folderOpen.value = false
  }
  entries.value.push({ type: 'item', key })
  scheduleSave()
}

function onEntryClick(entry: Entry): void {
  if (menuDismissClick) {
    menuDismissClick = false
    return
  }
  if (suppressClick) {
    suppressClick = false
    return
  }
  if (menu.visible) {
    closeMenu()
    return
  }
  closeMenu()
  if (entry.type === 'folder') {
    activeFolderId.value = entry.id
    folderOpen.value = true
    return
  }
  openKey(entry.key)
}

function openKey(key: string): void {
  const app = appOfKey(key)
  if (app) {
    openApp(app)
    return
  }
  const sys = sysOf(key)
  if (!sys) return
  folderOpen.value = false
  router.push(sys.path)
}

function openApp(app: AiApp): void {
  if (app.renderMode === 'fullscreen') {
    runnerStore.openFullscreen(app.id)
    folderOpen.value = false
    return
  }
  if (isMobileClient()) {
    folderOpen.value = false
    router.push(`/apps/${app.id}`)
    return
  }
  tabsStore.open(app.id, appDisplayName(app))
  folderOpen.value = false
  if (router.currentRoute.value.path !== '/apps') router.push('/apps')
}

async function createFolder(key: string): Promise<void> {
  closeMenu()
  let folderName = ''
  try {
    const result = await ElMessageBox.prompt(t('launcher.folderName'), t('launcher.newFolder'), {
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
      inputValue: t('launcher.folderDefault'),
    })
    folderName = ((result as { value?: string }).value || '').trim()
  } catch {
    return
  }
  if (!folderName) return
  const folder: FolderEntry = { type: 'folder', id: `f_${Date.now()}`, name: folderName, items: [key] }
  const current = folderOfItem(key)
  if (current) {
    current.items = current.items.filter(item => item !== key)
    if (!current.items.length) entries.value = entries.value.filter(entry => entry !== current)
  }
  entries.value = entries.value.filter(entry => !(entry.type === 'item' && entry.key === key))
  entries.value.push(folder)
  scheduleSave()
}

function createFolderWith(key: string): void {
  void createFolder(key)
}

async function renameFolder(entry: Entry | null): Promise<void> {
  closeMenu()
  if (!entry || entry.type !== 'folder') return
  try {
    const result = await ElMessageBox.prompt(t('launcher.folderName'), t('launcher.rename'), {
      confirmButtonText: t('common.confirm'),
      cancelButtonText: t('common.cancel'),
      inputValue: entry.name,
    })
    const next = ((result as { value?: string }).value || '').trim()
    if (next) {
      entry.name = next
      scheduleSave()
    }
  } catch {}
}

function deleteFolder(entry: Entry | null): void {
  closeMenu()
  if (!entry || entry.type !== 'folder') return
  entry.items.forEach(key => entries.value.push({ type: 'item', key }))
  entries.value = entries.value.filter(item => item !== entry)
  if (activeFolderId.value === entry.id) folderOpen.value = false
  scheduleSave()
}

function openEntryMenu(event: MouseEvent, entry: Entry): void {
  menu.entry = entry
  menu.inFolder = false
  showMenuAt(event.clientX, event.clientY)
}

function openFolderItemMenu(event: MouseEvent, key: string): void {
  menu.entry = { type: 'item', key }
  menu.inFolder = true
  showMenuAt(event.clientX, event.clientY)
}

function showMenuAt(x: number, y: number): void {
  const width = 168
  const height = 180
  menu.x = Math.min(x, window.innerWidth - width - 8)
  menu.y = Math.min(y, window.innerHeight - height - 8)
  menuDismissClick = false
  menu.visible = true
}

function closeMenu(): void {
  menu.visible = false
  menu.entry = null
  menu.inFolder = false
}

const touch = reactive({
  mode: '' as '' | 'root' | 'folder',
  active: false,
  key: '',
  x: 0,
  y: 0,
  startX: 0,
  startY: 0,
  moved: false,
  target: '',
})

let pressTimer: ReturnType<typeof setTimeout> | null = null
let suppressClick = false
let menuDismissClick = false
let touchIdentifier = -1
let touchBound = false
let touchHoverToken = ''

const ghostEntry = computed(() => entryByCellKey(touch.key))

function clearPressTimer(): void {
  if (pressTimer) {
    clearTimeout(pressTimer)
    pressTimer = null
  }
}

function entryByCellKey(key: string): Entry | undefined {
  return entries.value.find(entry => entryKey(entry) === key)
}

function gestureTouch(list: TouchList): Touch | null {
  for (let i = 0; i < list.length; i += 1) {
    const item = list.item(i)
    if (item && item.identifier === touchIdentifier) return item
  }
  return null
}

function cellKeyAt(x: number, y: number): string {
  const cells = document.querySelectorAll<HTMLElement>('.cell[data-entry]')
  for (const cell of Array.from(cells)) {
    const rect = cell.getBoundingClientRect()
    if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) {
      return cell.dataset.entry || ''
    }
  }
  return ''
}

function folderCellAt(x: number, y: number): string {
  const cells = document.querySelectorAll<HTMLElement>('.folder-grid .cell[data-folder-key]')
  for (const cell of Array.from(cells)) {
    const rect = cell.getBoundingClientRect()
    if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) {
      return cell.dataset.folderKey || ''
    }
  }
  return ''
}

function moveFolderItemTo(sourceKey: string, targetKey: string): void {
  const folder = activeFolder.value
  if (!folder || sourceKey === targetKey) return
  const from = folder.items.indexOf(sourceKey)
  const to = folder.items.indexOf(targetKey)
  if (from < 0 || to < 0) return
  const [moved] = folder.items.splice(from, 1)
  if (!moved) return
  const index = folder.items.indexOf(targetKey)
  if (index < 0) {
    folder.items.push(moved)
  } else {
    folder.items.splice(from < to ? index + 1 : index, 0, moved)
  }
  scheduleSave()
}

function onFolderItemClick(key: string): void {
  if (suppressClick) {
    suppressClick = false
    return
  }
  openKey(key)
}

function onFolderDragStart(event: DragEvent, key: string): void {
  folderDragKey.value = key
  folderDragHoverToken = ''
  closeMenu()
  event.dataTransfer?.setData('text/plain', key)
  if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
}

function onFolderDragOver(key: string): void {
  const source = folderDragKey.value
  if (!source || source === key || key === folderDragHoverToken) return
  folderDragHoverToken = key
  moveFolderItemTo(source, key)
}

function onFolderDragEnd(): void {
  folderDragKey.value = ''
  folderDragHoverToken = ''
}

function bindTouchTracking(): void {
  if (touchBound) return
  touchBound = true
  document.addEventListener('touchmove', onDocTouchMove, { passive: false })
  document.addEventListener('touchend', onDocTouchEnd, true)
  document.addEventListener('touchcancel', onDocTouchCancel, true)
}

function unbindTouchTracking(): void {
  if (!touchBound) return
  touchBound = false
  document.removeEventListener('touchmove', onDocTouchMove)
  document.removeEventListener('touchend', onDocTouchEnd, true)
  document.removeEventListener('touchcancel', onDocTouchCancel, true)
}

function onTouchStart(event: TouchEvent, entry: Entry): void {
  clearPressTimer()
  if (menu.visible) {
    menuDismissClick = true
    window.setTimeout(() => {
      menuDismissClick = false
    }, 800)
  }
  closeMenu()
  const point = event.touches[0]
  if (!point) return
  touchIdentifier = point.identifier
  touch.x = point.clientX
  touch.y = point.clientY
  touch.startX = point.clientX
  touch.startY = point.clientY
  touch.mode = 'root'
  touch.key = entryKey(entry)
  touch.active = false
  touch.moved = false
  touch.target = ''
  touchHoverToken = ''
  dropTarget.value = ''
  bindTouchTracking()
  pressTimer = setTimeout(() => {
    pressTimer = null
    touch.active = true
    touch.moved = false
    touch.target = ''
    dropTarget.value = ''
    const current = entryByCellKey(touch.key)
    if (current) {
      menu.entry = current
      menu.inFolder = false
      showMenuAt(touch.x, touch.y)
    }
    suppressClick = true
    window.setTimeout(() => {
      suppressClick = false
    }, 700)
    if (navigator.vibrate) navigator.vibrate(12)
  }, 380)
}

function onFolderTouchStart(event: TouchEvent, key: string): void {
  clearPressTimer()
  closeMenu()
  const point = event.touches[0]
  if (!point) return
  touchIdentifier = point.identifier
  touch.x = point.clientX
  touch.y = point.clientY
  touch.startX = point.clientX
  touch.startY = point.clientY
  touch.mode = 'folder'
  touch.key = key
  touch.active = false
  touch.moved = false
  touch.target = ''
  touchHoverToken = ''
  bindTouchTracking()
  pressTimer = setTimeout(() => {
    pressTimer = null
    touch.active = true
    touch.moved = false
    touch.target = ''
    menu.entry = { type: 'item', key }
    menu.inFolder = true
    showMenuAt(touch.x, touch.y)
    suppressClick = true
    window.setTimeout(() => {
      suppressClick = false
    }, 700)
    if (navigator.vibrate) navigator.vibrate(12)
  }, 380)
}

function onDocTouchMove(event: TouchEvent): void {
  const point = gestureTouch(event.touches)
  if (!point) return
  const dx = point.clientX - touch.startX
  const dy = point.clientY - touch.startY
  if (!touch.active) {
    if (pressTimer && (Math.abs(dx) > 8 || Math.abs(dy) > 8)) clearPressTimer()
    return
  }
  if (event.cancelable) event.preventDefault()
  if (!touch.moved) {
    if (Math.abs(dx) < 10 && Math.abs(dy) < 10) return
    touch.moved = true
    closeMenu()
  }
  touch.x = point.clientX
  touch.y = point.clientY
  if (touch.mode === 'folder') {
    const folderKey = folderCellAt(touch.x, touch.y)
    if (!folderKey || folderKey === touch.key) {
      touch.target = ''
      touchHoverToken = ''
      return
    }
    if (folderKey === touchHoverToken) return
    touch.target = folderKey
    touchHoverToken = folderKey
    moveFolderItemTo(touch.key, folderKey)
    return
  }
  const key = cellKeyAt(touch.x, touch.y)
  if (!key) {
    touch.target = ''
    touchHoverToken = ''
    dropTarget.value = ''
    return
  }
  if (key === touch.key) return
  const target = entryByCellKey(key)
  if (!target) return
  if (target.type === 'folder' && touch.key.startsWith('item-')) {
    touch.target = key
    touchHoverToken = key
    dropTarget.value = key
    return
  }
  if (key === touchHoverToken) return
  touch.target = key
  touchHoverToken = key
  dropTarget.value = ''
  moveEntryTo(touch.key, key)
}

function endTouchGesture(): void {
  clearPressTimer()
  unbindTouchTracking()
  touchIdentifier = -1
  const active = touch.active
  const moved = touch.moved
  const mode = touch.mode
  const sourceToken = touch.key
  const targetKey = touch.target
  touch.mode = ''
  touch.active = false
  touch.moved = false
  touch.key = ''
  touch.target = ''
  touchHoverToken = ''
  dropTarget.value = ''
  if (!active || !moved) {
    if (active && !moved) {
      suppressClick = true
      window.setTimeout(() => {
        suppressClick = false
      }, 400)
    }
    return
  }
  suppressClick = true
  window.setTimeout(() => {
    suppressClick = false
  }, 500)
  if (mode === 'folder') return
  const target = targetKey ? entryByCellKey(targetKey) : undefined
  if (target?.type === 'folder') {
    if (sourceToken.startsWith('item-')) addToFolder(sourceToken.slice(5), target.id)
    return
  }
  if (target?.type === 'item') return
  moveToEnd(sourceToken)
}

function onDocTouchEnd(event: TouchEvent): void {
  if (touchIdentifier >= 0 && !gestureTouch(event.changedTouches)) return
  endTouchGesture()
}

function onDocTouchCancel(): void {
  endTouchGesture()
}

watch(entries, () => {
  scheduleSave()
}, { deep: true })

watch(defaultKeys, () => {
  if (!layoutLoaded.value) return
  entries.value = normalize(entries.value)
})

onMounted(async () => {
  const [layout] = await Promise.all([
    getLauncherLayout().catch(() => ''),
    listApps().catch(() => []),
  ])
  entries.value = normalize(parseLayout(layout))
  layoutLoaded.value = true
  window.setTimeout(() => {
    void import('@/views/ai/AppOpen.vue').catch(() => {})
  }, 600)
})
</script>

<style scoped>
.launcher {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  padding: 10px 24px 28px;
  background: var(--el-bg-color);
  overflow-y: auto;
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
  gap: 10px 6px;
  align-content: start;
  padding: 10px 4px 40px;
  border-radius: 14px;
  border: 1px dashed transparent;
  min-height: 240px;
}
.grid-drop {
  border-color: var(--el-color-primary-light-5);
  background: var(--el-color-primary-light-9);
}
.cell {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 10px 4px 8px;
  border-radius: 14px;
  cursor: pointer;
  user-select: none;
  transition: background 0.15s ease;
}
.cell:hover {
  background: var(--el-fill-color-light);
}
.cell.dragging {
  opacity: 0.45;
}
.cell.folder-lifted {
  z-index: 2;
  background: var(--el-fill-color-light);
  transform: scale(1.08);
  transition: transform 0.15s ease, background 0.15s ease;
}
.cell.folder-dragging {
  opacity: 0.45;
}
.cell-move {
  transition: transform 0.2s cubic-bezier(0.2, 0.7, 0.3, 1);
}
.cell-drop {
  background: var(--el-color-primary-light-9);
  outline: 1px dashed var(--el-color-primary-light-5);
}
.tile {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 64px;
  height: 64px;
  border-radius: 16px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-primary);
  overflow: hidden;
}
.tile-placeholder {
  width: 32px;
  height: 32px;
  border-radius: 8px;
  background: var(--el-fill-color-dark);
}
.tile-folder {
  background: var(--el-fill-color);
}
.folder-preview {
  display: grid;
  grid-template-columns: repeat(2, 18px);
  grid-template-rows: repeat(2, 18px);
  gap: 4px;
}
.folder-slot {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  border-radius: 6px;
}
.cell-label {
  width: 100%;
  padding: 0 2px;
  font-size: 12px;
  line-height: 16px;
  color: var(--el-text-color-primary);
  text-align: center;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.empty {
  grid-column: 1 / -1;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
  padding: 90px 0;
}
.grid-loading {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 80px 0;
}
.grid-spinner {
  width: 26px;
  height: 26px;
  border: 3px solid var(--el-border-color-lighter);
  border-top-color: var(--el-color-primary);
  border-radius: 50%;
  animation: grid-spin 0.8s linear infinite;
}
@keyframes grid-spin {
  to {
    transform: rotate(360deg);
  }
}
.empty-text {
  color: var(--el-text-color-secondary);
  font-size: 14px;
}
.ctx-mask {
  position: fixed;
  inset: 0;
  z-index: 2990;
}
.ctx-menu {
  position: fixed;
  z-index: 3000;
  min-width: 156px;
  padding: 6px;
  border-radius: 10px;
  background: var(--el-bg-color-overlay);
  border: 1px solid var(--el-border-color-lighter);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.12);
  -webkit-user-select: none;
  user-select: none;
  -webkit-touch-callout: none;
}
.ctx-item {
  padding: 8px 10px;
  border-radius: 6px;
  font-size: 13px;
  color: var(--el-text-color-regular);
  cursor: pointer;
  white-space: nowrap;
}
.ctx-item:hover {
  background: var(--el-fill-color-light);
  color: var(--el-color-primary);
}
.ctx-danger {
  color: var(--el-color-danger);
}
.ctx-danger:hover {
  color: var(--el-color-danger);
  background: var(--el-color-danger-light-9);
}
.folder-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(88px, 1fr));
  gap: 4px;
}
.menu-fade-enter-active,
.menu-fade-leave-active {
  transition: opacity 0.12s ease;
}
.menu-fade-enter-from,
.menu-fade-leave-to {
  opacity: 0;
}
.drag-ghost {
  position: fixed;
  left: 0;
  top: 0;
  z-index: 4000;
  pointer-events: none;
  opacity: 0.9;
  filter: drop-shadow(0 8px 18px rgba(0, 0, 0, 0.22));
}
.drag-ghost .tile {
  background: var(--el-bg-color-overlay);
}
.drag-ghost .cell-label {
  width: 72px;
}
.cell {
  -webkit-touch-callout: none;
}
:global(.folder-dialog) {
  max-width: calc(100vw - 32px);
}
@media (max-width: 768px) {
  .launcher {
    padding: 8px 14px 24px;
  }
  .grid {
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    gap: 6px 2px;
  }
  .tile {
    width: 56px;
    height: 56px;
    border-radius: 14px;
  }
  .folder-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
}
</style>