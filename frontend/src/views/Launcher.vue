<template>
  <div
      class="launcher"
      :class="{
        'launcher--pc': launcherPlatform === 'pc',
        'launcher--mac': launcherPlatform === 'pc' && desktopStore.appearance === 'mac',
      }"
      @click="onLauncherClick"
      @contextmenu.prevent="onBlankContextMenu"
      @pointerdown="onLauncherPointerDown"
      @touchstart="onBlankTouchStart"
    >
    <div ref="stageRef" class="launcher-stage">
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
        v-for="entry in visibleEntries"
        :key="entryKey(entry)"
        class="cell"
        :class="{
          dragging: isDragging(entry),
          'cell-drop': isDropTarget(entry),
          selected: selectedKeys.includes(entryKey(entry)),
          'cell-widget': entry.type === 'widget',
        }"
        :style="entry.type === 'widget' ? entryGridStyle(entry) : undefined"
        :data-entry="entryKey(entry)"
        :draggable="entry.type !== 'widget'"
        @dragstart="onDragStart($event, entry)"
        @dragend="onDragEnd"
        @dragover.prevent="onCellDragOver(entry)"
        @dragleave="onCellDragLeave(entry)"
        @drop.prevent.stop="onCellDrop(entry)"
        @click.stop="onEntryClick(entry, $event)"
        @dblclick.stop="onEntryDoubleClick(entry)"
        @contextmenu.prevent.stop="onEntryContextMenu($event, entry)"
        @touchstart="onTouchStart($event, entry)"
      >
        <div
          v-if="entry.type === 'widget'"
          class="widget-shell widget-shell--mobile"
          :class="{
            'widget-dragging': widgetGesture.active && widgetGesture.id === entry.id,
            'widget-pressing': widgetGesture.pending && widgetGesture.id === entry.id,
          }"
        >
          <WidgetFrame
            :widget="widgetDefFor(entry)"
            :title="widgetTitle(entry)"
            :refresh-key="widgetRefreshKeys[entry.id] || 0"
          />
          <div
            class="widget-drag-area"
            role="button"
            :title="t('launcher.moveWidget')"
            :aria-label="t('launcher.moveWidget')"
            @pointerdown.stop="onWidgetDragStart($event, entry)"
            @click.stop
            @contextmenu.prevent.stop="onWidgetContextMenu($event, entry)"
          >
            <span class="widget-drag-grip" aria-hidden="true"><i></i><i></i><i></i></span>
          </div>
          <button
            type="button"
            class="widget-more"
            :title="t('launcher.widgetMenu')"
            :aria-label="t('launcher.widgetMenu')"
            @pointerdown.stop
            @click.stop="openWidgetMenu($event, entry)"
          >
            <el-icon><MoreFilled /></el-icon>
          </button>
        </div>
        <template v-else>
        <div v-if="entry.type === 'item'" class="tile">
          <AppIcon v-if="appOfKey(entry.key)" :app="appOfKey(entry.key)!" :icon-url="customIcon(entry.key)" :size="launcherPlatform === 'pc' ? 26 : 30" fill />
          <AppIcon v-else-if="sysOf(entry.key) && customIcon(entry.key)" :app="{ name: keyLabel(entry.key) }" :icon-url="customIcon(entry.key)" :size="launcherPlatform === 'pc' ? 26 : 30" fill />
          <el-icon v-else-if="sysOf(entry.key)" :size="launcherPlatform === 'pc' ? 26 : 30"><component :is="sysOf(entry.key)!.icon" /></el-icon>
          <div v-else class="tile-placeholder"></div>
        </div>
        <div v-else class="tile tile-folder">
          <div class="folder-preview">
            <div v-for="slot in 4" :key="slot" class="folder-slot">
              <AppIcon
                v-if="appOfKey(entry.items[slot - 1])"
                :app="appOfKey(entry.items[slot - 1])!"
                :icon-url="customIcon(entry.items[slot - 1])"
                :size="folderIconSize"
                fill
              />
              <AppIcon
                v-else-if="sysOf(entry.items[slot - 1]) && customIcon(entry.items[slot - 1])"
                :app="{ name: keyLabel(entry.items[slot - 1]) }"
                :icon-url="customIcon(entry.items[slot - 1])"
                :size="folderIconSize"
                fill
              />
              <el-icon v-else-if="sysOf(entry.items[slot - 1])" :size="folderIconSize">
                <component :is="sysOf(entry.items[slot - 1])!.icon" />
              </el-icon>
            </div>
          </div>
        </div>
        <div class="cell-label">{{ entryLabel(entry) }}</div>
        </template>
      </div>

      <div v-if="layoutLoaded && !entries.length" key="grid-empty" class="empty">
        <div class="empty-text">{{ t('launcher.noApps') }}</div>
        <el-button type="primary" @click.stop="router.push('/apps/manage')">{{ t('launcher.enableApps') }}</el-button>
      </div>
    </TransitionGroup>

    <div v-if="launcherPlatform === 'pc'" class="widget-layer">
      <div
        v-for="entry in pcWidgets"
        :key="entry.id"
        class="widget-shell widget-shell--pc"
        :class="{
          selected: selectedWidgetId === entry.id,
          'widget-dragging': widgetGesture.active && widgetGesture.id === entry.id,
          'widget-pressing': widgetGesture.pending && widgetGesture.id === entry.id,
        }"
        :style="pcWidgetStyle(entry)"
        @pointerdown.stop="selectedWidgetId = entry.id"
        @contextmenu.prevent.stop="openWidgetMenu($event, entry)"
      >
        <WidgetFrame
          :widget="widgetDefFor(entry)"
          :title="widgetTitle(entry)"
          :refresh-key="widgetRefreshKeys[entry.id] || 0"
        />
        <button
          type="button"
          class="widget-control widget-remove"
          :title="t('launcher.removeWidget')"
          :aria-label="t('launcher.removeWidget')"
          @pointerdown.stop
          @click.stop="removeWidget(entry)"
        >
          <el-icon><Close /></el-icon>
        </button>
        <div
          class="widget-drag-area"
          role="button"
          :title="t('launcher.moveWidget')"
          :aria-label="t('launcher.moveWidget')"
          @pointerdown.stop="onWidgetDragStart($event, entry)"
          @click.stop
          @contextmenu.prevent.stop="onWidgetContextMenu($event, entry)"
        >
          <span class="widget-drag-grip" aria-hidden="true"><i></i><i></i><i></i></span>
        </div>
        <span
          class="widget-resize-handle"
          :title="t('launcher.resizeWidget')"
          @pointerdown.stop.prevent="onWidgetResizeStart($event, entry)"
        ></span>
      </div>
    </div>
    </div>

    <Teleport to="body">
      <div
        v-if="touch.active && touch.moved"
        class="drag-ghost"
        :style="{ transform: `translate3d(${touch.x - 32}px, ${touch.y - 42}px, 0)` }"
      >
      <div class="tile">
        <template v-if="touch.mode === 'folder'">
          <AppIcon v-if="appOfKey(touch.key)" :app="appOfKey(touch.key)!" :icon-url="customIcon(touch.key)" :size="30" fill />
          <AppIcon v-else-if="sysOf(touch.key) && customIcon(touch.key)" :app="{ name: keyLabel(touch.key) }" :icon-url="customIcon(touch.key)" :size="30" fill />
          <el-icon v-else-if="sysOf(touch.key)" :size="30"><component :is="sysOf(touch.key)!.icon" /></el-icon>
        </template>
        <template v-else-if="ghostEntry">
          <div v-if="ghostEntry.type === 'folder'" class="folder-preview">
            <div v-for="slot in 4" :key="slot" class="folder-slot">
              <AppIcon
                v-if="appOfKey(ghostEntry.items[slot - 1])"
                :app="appOfKey(ghostEntry.items[slot - 1])!"
                :icon-url="customIcon(ghostEntry.items[slot - 1])"
                :size="folderIconSize"
                fill
              />
              <AppIcon
                v-else-if="sysOf(ghostEntry.items[slot - 1]) && customIcon(ghostEntry.items[slot - 1])"
                :app="{ name: keyLabel(ghostEntry.items[slot - 1]) }"
                :icon-url="customIcon(ghostEntry.items[slot - 1])"
                :size="folderIconSize"
                fill
              />
              <el-icon v-else-if="sysOf(ghostEntry.items[slot - 1])" :size="folderIconSize">
                <component :is="sysOf(ghostEntry.items[slot - 1])!.icon" />
              </el-icon>
            </div>
          </div>
          <template v-else>
            <AppIcon v-if="appOfKey(ghostEntry.key)" :app="appOfKey(ghostEntry.key)!" :icon-url="customIcon(ghostEntry.key)" :size="30" fill />
            <AppIcon v-else-if="sysOf(ghostEntry.key) && customIcon(ghostEntry.key)" :app="{ name: keyLabel(ghostEntry.key) }" :icon-url="customIcon(ghostEntry.key)" :size="30" fill />
            <el-icon v-else-if="sysOf(ghostEntry.key)" :size="30"><component :is="sysOf(ghostEntry.key)!.icon" /></el-icon>
          </template>
        </template>
      </div>
      <div v-if="touch.mode === 'folder'" class="cell-label">{{ keyLabel(touch.key) }}</div>
      </div>
      <div
        v-if="widgetGesture.active"
        class="widget-drag-capture"
      ></div>
    </Teleport>

    <Teleport to="body">
      <div
        v-if="selectionBox.dragging"
        class="selection-capture"
      ></div>
      <div
        v-if="selectionBox.active"
        class="selection-box"
        :style="{
          left: `${selectionBox.x}px`,
          top: `${selectionBox.y}px`,
          width: `${selectionBox.width}px`,
          height: `${selectionBox.height}px`,
        }"
      ></div>
    </Teleport>

    <div v-if="menu.visible" class="ctx-mask" @click.stop="onLauncherClick" @contextmenu.prevent.stop></div>

    <transition name="menu-fade">
      <div v-if="menu.visible" class="ctx-menu" :style="{ left: `${menu.x}px`, top: `${menu.y}px` }" @click.stop @contextmenu.prevent.stop>
        <template v-if="menu.entry">
          <template v-if="menu.inFolder">
            <div class="ctx-item" @click="openIconDialogForKey((menu.entry as { key: string }).key)">
              {{ t('launcher.changeIcon') }}
            </div>
            <div class="ctx-item" @click="removeFromFolder((menu.entry as { key: string }).key)">
              {{ t('launcher.moveOut') }}
            </div>
          </template>
          <template v-else-if="menu.entry.type === 'widget'">
            <div v-if="widgetDefFor(menu.entry)?.settingsUrl" class="ctx-item" @click="openWidgetSettings(menu.entry)">
              {{ t('launcher.widgetSettings') }}
            </div>
            <div class="ctx-item" @click="resizeWidget(menu.entry, 1, 0)">
              {{ t('launcher.enlargeWidget') }}
            </div>
            <div class="ctx-item" @click="resizeWidget(menu.entry, 0, 1)">
              {{ t('launcher.enlargeWidgetHeight') }}
            </div>
            <div class="ctx-item" @click="resizeWidget(menu.entry, -1, 0)">
              {{ t('launcher.shrinkWidget') }}
            </div>
            <div class="ctx-item" @click="resizeWidget(menu.entry, 0, -1)">
              {{ t('launcher.shrinkWidgetHeight') }}
            </div>
            <div class="ctx-item ctx-danger" @click="removeWidget(menu.entry)">
              {{ t('launcher.removeWidget') }}
            </div>
          </template>
          <template v-else-if="menu.keys.length > 1">
            <div class="ctx-item" @click="createFolder(menu.keys)">
              {{ t('launcher.newFolder') }}
            </div>
          </template>
          <template v-else-if="menu.entry.type === 'item'">
            <div class="ctx-item" @click="openIconDialogForKey((menu.entry as { key: string }).key)">
              {{ t('launcher.changeIcon') }}
            </div>
            <div class="ctx-item" @click="createFolderWith(menu.entry as Entry)">
              {{ t('launcher.newFolder') }}
            </div>
          </template>
          <template v-else>
            <div class="ctx-item" @click="renameFolder(menu.entry)">{{ t('launcher.rename') }}</div>
            <div class="ctx-item ctx-danger" @click="deleteFolder(menu.entry)">{{ t('launcher.deleteFolder') }}</div>
          </template>
        </template>
        <template v-else>
          <div v-if="launcherPlatform === 'pc'" class="ctx-item" @click="openDesktopSettings">
            {{ t('launcher.desktopSettings') }}
          </div>
          <div class="ctx-item" @click="openWidgetDialog">
            {{ t('launcher.addWidget') }}
          </div>
        </template>
      </div>
    </transition>

    <input
      ref="backgroundInput"
      class="background-file-input"
      type="file"
      accept="image/*"
      multiple
      @change="onBackgroundFileChange"
    />

    <input
      ref="iconInput"
      class="background-file-input"
      type="file"
      accept=".svg,.png,.jpg,.jpeg,.webp,.gif,image/svg+xml,image/png,image/jpeg,image/webp,image/gif"
      multiple
      @change="onIconFileChange"
    />

    <el-dialog v-model="backgroundDialogOpen" :title="t('launcher.desktopSettings')" width="620px" class="background-dialog desktop-settings-dialog" append-to-body>
      <div class="background-dialog-body desktop-settings-body">
        <section class="desktop-setting-section">
          <div class="desktop-setting-head">
            <div class="desktop-setting-title">{{ t('launcher.openMode') }}</div>
            <div class="desktop-setting-hint">{{ t('launcher.openModeHint') }}</div>
          </div>
          <div class="open-mode-options">
            <button
              type="button"
              class="open-mode-option"
              :class="{ active: desktopSettingsForm.openMode === 'double' }"
              @click="desktopSettingsForm.openMode = 'double'"
            >
              <span class="open-mode-radio"></span>
              <span>{{ t('launcher.openModeDouble') }}</span>
            </button>
            <button
              type="button"
              class="open-mode-option"
              :class="{ active: desktopSettingsForm.openMode === 'single' }"
              @click="desktopSettingsForm.openMode = 'single'"
            >
              <span class="open-mode-radio"></span>
              <span>{{ t('launcher.openModeSingle') }}</span>
            </button>
          </div>
        </section>

        <section class="desktop-setting-section">
          <div class="desktop-setting-head">
            <div class="desktop-setting-title">{{ t('launcher.appearance') }}</div>
            <div class="desktop-setting-hint">{{ t('launcher.appearanceHint') }}</div>
          </div>
          <div class="appearance-options">
            <button
              type="button"
              class="appearance-option"
              :class="{ active: desktopSettingsForm.appearance === 'windows' }"
              @click="desktopSettingsForm.appearance = 'windows'"
            >
              <div class="appearance-preview appearance-preview--windows" aria-hidden="true">
                <span class="preview-tile t1"></span>
                <span class="preview-tile t2"></span>
                <span class="preview-tile t3"></span>
                <span class="preview-taskbar"><i></i><i></i><i></i></span>
              </div>
              <div class="appearance-option-info">
                <div class="appearance-option-name">{{ t('launcher.appearanceWindows') }}</div>
                <div class="appearance-option-desc">{{ t('launcher.appearanceWindowsHint') }}</div>
              </div>
              <span v-if="desktopSettingsForm.appearance === 'windows'" class="background-check appearance-option-check">
                <el-icon><Check /></el-icon>
              </span>
            </button>
            <button
              type="button"
              class="appearance-option"
              :class="{ active: desktopSettingsForm.appearance === 'mac' }"
              @click="desktopSettingsForm.appearance = 'mac'"
            >
              <div class="appearance-preview appearance-preview--mac" aria-hidden="true">
                <span class="preview-tile t1"></span>
                <span class="preview-tile t2"></span>
                <span class="preview-dock"><i></i><i></i><i></i></span>
              </div>
              <div class="appearance-option-info">
                <div class="appearance-option-name">{{ t('launcher.appearanceMac') }}</div>
                <div class="appearance-option-desc">{{ t('launcher.appearanceMacHint') }}</div>
              </div>
              <span v-if="desktopSettingsForm.appearance === 'mac'" class="background-check appearance-option-check">
                <el-icon><Check /></el-icon>
              </span>
            </button>
          </div>
        </section>

        <section class="desktop-setting-section">
          <div class="desktop-setting-head">
            <div class="desktop-setting-title">{{ t('launcher.backgroundSettings') }}</div>
          </div>
          <div class="background-dialog-toolbar">
            <el-button type="primary" :icon="Upload" :loading="backgroundUploading" @click="openBackgroundPicker">
              {{ t('launcher.uploadBackground') }}
            </el-button>
            <span class="background-dialog-hint">{{ t('launcher.uploadBackgroundHint') }}</span>
          </div>
          <div class="background-grid">
            <button
              type="button"
              class="background-card background-default"
              :class="{ active: !desktopStore.backgroundImage }"
              @click="useDefaultBackground"
            >
              <span class="background-default-label">{{ t('launcher.defaultBackground') }}</span>
              <span v-if="!desktopStore.backgroundImage" class="background-check">
                <el-icon><Check /></el-icon>
              </span>
            </button>
            <div v-for="(image, index) in desktopStore.backgroundImages" :key="index" class="background-card-wrap">
              <button
                type="button"
                class="background-card"
                :class="{ active: desktopStore.backgroundImage === image }"
                @click="useBackgroundImage(image)"
              >
                <img :src="image" alt="" />
                <span v-if="desktopStore.backgroundImage === image" class="background-check">
                  <el-icon><Check /></el-icon>
                </span>
              </button>
              <button
                type="button"
                class="background-delete"
                :title="t('launcher.deleteBackground')"
                :aria-label="t('launcher.deleteBackground')"
                @click.stop="removeBackgroundImage(image)"
              >
                <el-icon><Delete /></el-icon>
              </button>
            </div>
          </div>
        </section>
      </div>
      <template #footer>
        <div class="desktop-settings-footer">
          <el-button @click="backgroundDialogOpen = false">{{ t('common.cancel') }}</el-button>
          <el-button type="primary" :loading="desktopSettingsSaving" @click="saveDesktopSettings">
            {{ t('common.save') }}
          </el-button>
        </div>
      </template>
    </el-dialog>

    <el-dialog v-model="iconDialogOpen" :title="iconDialogTitle" width="520px" class="icon-dialog" append-to-body>
      <div class="background-dialog-body">
        <div class="background-dialog-toolbar">
          <el-button type="primary" :icon="Upload" :loading="iconUploading" @click="openIconPicker">
            {{ t('launcher.uploadIcon') }}
          </el-button>
          <span class="background-dialog-hint">{{ t('launcher.uploadIconHint') }}</span>
        </div>
        <div class="icon-grid">
          <button
            type="button"
            class="icon-card icon-card-default"
            :class="{ active: !iconTargetValue }"
            @click="useDefaultIcon"
          >
            <span class="icon-default-preview">
              <AppIcon v-if="iconTargetApp" :app="iconTargetApp" :size="40" />
              <el-icon v-else-if="iconTargetSys" :size="32"><component :is="iconTargetSys.icon" /></el-icon>
            </span>
            <span class="icon-default-label">{{ t('launcher.defaultIcon') }}</span>
            <span v-if="!iconTargetValue" class="background-check">
              <el-icon><Check /></el-icon>
            </span>
          </button>
          <div v-for="(icon, index) in desktopStore.iconLibrary" :key="index" class="icon-card-wrap">
            <button
              type="button"
              class="icon-card"
              :class="{ active: iconTargetValue === icon }"
              @click="useCustomIcon(icon)"
            >
              <img :src="icon" alt="" />
              <span v-if="iconTargetValue === icon" class="background-check">
                <el-icon><Check /></el-icon>
              </span>
            </button>
            <button
              type="button"
              class="background-delete"
              :title="t('launcher.deleteIcon')"
              :aria-label="t('launcher.deleteIcon')"
              @click.stop="removeIconImage(icon)"
            >
              <el-icon><Delete /></el-icon>
            </button>
          </div>
        </div>
      </div>
    </el-dialog>

    <el-dialog v-model="widgetDialogOpen" :title="t('launcher.addWidget')" width="520px" class="widget-dialog" append-to-body>
      <div class="widget-dialog-body">
        <div v-if="widgetDialogLoading" class="widget-dialog-state">{{ t('launcher.widgetLoading') }}</div>
        <div v-else-if="!widgetCatalog.length" class="widget-dialog-empty">
          <div class="widget-dialog-empty-title">{{ t('launcher.widgetEmpty') }}</div>
          <div class="widget-dialog-empty-hint">{{ t('launcher.widgetEmptyHint') }}</div>
        </div>
        <div v-else class="widget-catalog">
          <div v-for="widget in widgetCatalog" :key="widget.id" class="widget-catalog-card">
            <div class="widget-catalog-icon">
              <AppIcon :app="{ name: widget.appName, iconUrl: widget.iconUrl }" :size="38" fill />
            </div>
            <div class="widget-catalog-info">
              <div class="widget-catalog-name">{{ widgetDisplayName(widget) }}</div>
              <div class="widget-catalog-app">{{ widget.appName }}</div>
              <div class="widget-catalog-desc">{{ widgetDisplayDescription(widget) }}</div>
              <div class="widget-catalog-meta">{{ t('launcher.widgetSize', { w: widget.width, h: widget.height }) }}</div>
            </div>
            <el-button type="primary" :icon="Plus" @click="addWidget(widget)">{{ t('launcher.add') }}</el-button>
          </div>
        </div>
      </div>
    </el-dialog>

    <el-dialog v-model="widgetSettingsOpen" :title="widgetSettingsTitle" width="580px" class="widget-settings-dialog" append-to-body align-center destroy-on-close @closed="onWidgetSettingsClosed">
      <iframe
        v-if="widgetSettingsUrl"
        ref="widgetSettingsFrameRef"
        :key="widgetSettingsUrl"
        class="widget-settings-frame"
        :src="widgetSettingsUrl"
        :title="widgetSettingsTitle"
        sandbox="allow-scripts allow-same-origin"
        @load="onWidgetSettingsFrameLoad"
      ></iframe>
      <template #footer>
        <el-button :disabled="widgetSettingsSaving" @click="widgetSettingsOpen = false">{{ t('launcher.widgetSettingsCancel') }}</el-button>
        <el-button type="primary" :loading="widgetSettingsSaving" :disabled="!widgetSettingsReady" @click="saveWidgetSettings">{{ t('launcher.widgetSettingsSave') }}</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="folderOpen" :title="activeFolder?.name || ''" width="440px" class="folder-dialog" append-to-body>
      <div class="folder-dialog-body" @contextmenu.prevent>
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
          @contextmenu.prevent.stop="onFolderItemContextMenu($event, key)"
          @touchstart="onFolderTouchStart($event, key)"
        >
          <div class="tile">
            <AppIcon v-if="appOfKey(key)" :app="appOfKey(key)!" :icon-url="customIcon(key)" :size="30" fill />
            <AppIcon v-else-if="sysOf(key) && customIcon(key)" :app="{ name: keyLabel(key) }" :icon-url="customIcon(key)" :size="30" fill />
            <el-icon v-else-if="sysOf(key)" :size="30"><component :is="sysOf(key)!.icon" /></el-icon>
          </div>
          <div class="cell-label">{{ keyLabel(key) }}</div>
        </div>
      </TransitionGroup>
      </div>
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

interface WidgetEntry {
  type: 'widget'
  id: string
  appId: string
  widgetId: string
  w: number
  h: number
  x?: number
  y?: number
}

type Entry = ItemEntry | FolderEntry | WidgetEntry

const launcherEntries = vueRef<Entry[]>([])
const launcherReady = vueRef(false)
</script>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch, type Component } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessageBox } from 'element-plus'
import { Check, Close, Delete, Document, MoreFilled, Plus, Share, Setting, Upload } from '@element-plus/icons-vue'
import AppIcon from '@/components/ai/AppIcon.vue'
import WidgetFrame from '@/components/ai/WidgetFrame.vue'
import { appsState, getLauncherLayout, getLauncherWidgets, listApps, prefsState, saveLauncherLayout, type AiApp, type LauncherPlatform, type LauncherWidget } from '@/api/ai'
import { useAppTabsStore } from '@/stores/appTabs'
import { useAppRunnerStore } from '@/stores/appRunner'
import { useUserStore } from '@/stores/user'
import { useThemeStore } from '@/stores/theme'
import { useDesktopStore } from '@/stores/desktop'
import { ElMessage } from '@/utils/message'
import { appDisplayName } from '@/utils/appI18n'
import { isMobileClient } from '@/utils/viewport'
import { closeWidgetBridge, registerWidgetSource, unregisterWidgetSource } from '@/utils/widgetBridge'
import { useFrameSkin } from '@/utils/frameSkin'

interface SysItem {
  id: string
  label: string
  path: string
  icon: Component
}

const props = defineProps<{ platform?: LauncherPlatform }>()

const { t, te, locale } = useI18n()
const router = useRouter()
const themeStore = useThemeStore()
const tabsStore = useAppTabsStore()
const runnerStore = useAppRunnerStore()
const userStore = useUserStore()
const desktopStore = useDesktopStore()
const backgroundInput = ref<HTMLInputElement | null>(null)
const backgroundDialogOpen = ref(false)
const backgroundUploading = ref(false)
const desktopSettingsForm = reactive<{ openMode: 'double' | 'single'; appearance: 'windows' | 'mac' }>({
  openMode: 'double',
  appearance: 'windows',
})
const desktopSettingsSaving = ref(false)
const iconInput = ref<HTMLInputElement | null>(null)
const iconDialogOpen = ref(false)
const iconUploading = ref(false)
const iconTargetKey = ref('')
const stageRef = ref<HTMLElement | null>(null)
const widgetCatalog = ref<LauncherWidget[]>([])
const widgetDialogOpen = ref(false)
const widgetDialogLoading = ref(false)
const widgetSettingsOpen = ref(false)
const widgetSettingsEntry = ref<WidgetEntry | null>(null)
const widgetSettingsFrameRef = ref<HTMLIFrameElement | null>(null)
const syncWidgetSettingsFrameSkin = useFrameSkin(widgetSettingsFrameRef)
let widgetSettingsWindow: Window | null = null
const widgetSettingsSaving = ref(false)
const widgetSettingsReady = ref(false)
const widgetRefreshKeys = reactive<Record<string, number>>({})
const selectedWidgetId = ref('')
const blankMenuPoint = reactive({ x: 0, y: 0 })
const PC_CELL_W = 88
const PC_CELL_H = 78
const PC_GRID_GAP = 4
const PC_PITCH_X = PC_CELL_W + PC_GRID_GAP
const PC_PITCH_Y = PC_CELL_H + PC_GRID_GAP
const launcherPlatform: LauncherPlatform = props.platform ?? (isMobileClient() ? 'mobile' : 'pc')
const folderIconSize = launcherPlatform === 'pc' ? 12 : 15

const dragKey = ref('')
const dropTarget = ref('')
let dragHoverToken = ''
const folderDragKey = ref('')
let folderDragHoverToken = ''
const folderOpen = ref(false)
const activeFolderId = ref('')
const selectedKeys = ref<string[]>([])
const selectionAnchorKey = ref('')
const selectionBox = reactive({
  active: false,
  dragging: false,
  startX: 0,
  startY: 0,
  x: 0,
  y: 0,
  width: 0,
  height: 0,
  base: [] as string[],
})
let selectionPointerId = -1
let selectionJustFinished = false
const menu = reactive<{ visible: boolean; x: number; y: number; entry: Entry | null; keys: string[]; inFolder: boolean }>({
  visible: false,
  x: 0,
  y: 0,
  entry: null,
  keys: [],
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
  const prefMap = new Map(prefsState.map(pref => [pref.appId, pref]))
  const orderMap = new Map(prefsState.map(pref => [pref.appId, pref.order]))
  return appsState
    .filter(app => {
      if (app.status !== 'active') return false
      const pref = prefMap.get(app.id)
      return pref ? pref.enabled : app.enabled
    })
    .slice()
    .sort((a, b) => (orderMap.get(a.id) ?? Number.MAX_SAFE_INTEGER) - (orderMap.get(b.id) ?? Number.MAX_SAFE_INTEGER))
})
const enabledAppIds = computed(() => new Set(enabledApps.value.map(app => app.id)))

const defaultKeys = computed<string[]>(() => [
  'sys:files',
  ...enabledApps.value.map(app => `app:${app.id}`),
  ...sysItems.value.filter(item => item.id !== 'files').map(item => `sys:${item.id}`),
])

const folders = computed(() => entries.value.filter((entry): entry is FolderEntry => entry.type === 'folder'))
const activeFolder = computed(() => folders.value.find(folder => folder.id === activeFolderId.value) || null)
const visibleEntries = computed<Entry[]>(() =>
  entries.value.filter(entry => {
    if (entry.type !== 'widget') return true
    if (!enabledAppIds.value.has(entry.appId)) return false
    return launcherPlatform !== 'pc'
  })
)
const pcWidgets = computed<WidgetEntry[]>(() =>
  entries.value.filter((entry): entry is WidgetEntry =>
    entry.type === 'widget' && enabledAppIds.value.has(entry.appId)
  )
)

function widgetDefFor(entry: { appId: string; widgetId: string }): LauncherWidget | undefined {
  return widgetCatalog.value.find(item => item.appId === entry.appId && item.widgetId === entry.widgetId)
}

function widgetDisplayName(widget: LauncherWidget): string {
  const key = `launcher.widgets.${widget.appId}_${widget.widgetId}.name`
  return te(key) ? t(key) : widget.name
}

function widgetDisplayDescription(widget: LauncherWidget): string {
  const key = `launcher.widgets.${widget.appId}_${widget.widgetId}.description`
  return te(key) ? t(key) : widget.description
}

function widgetTitle(entry: WidgetEntry): string {
  const def = widgetDefFor(entry)
  return def ? widgetDisplayName(def) : t('launcher.widgetUnavailable')
}

const widgetSettingsUrl = computed(() => {
  const def = widgetSettingsEntry.value ? widgetDefFor(widgetSettingsEntry.value) : undefined
  if (!def?.settingsUrl) return ''
  const separator = def.settingsUrl.includes('?') ? '&' : '?'
  return `${def.settingsUrl}${separator}lang=${encodeURIComponent(String(locale.value))}&theme=${encodeURIComponent(themeStore.theme)}`
})

const widgetSettingsTitle = computed(() => {
  if (!widgetSettingsEntry.value) return t('launcher.widgetSettings')
  return t('launcher.widgetSettingsTitle', { name: widgetTitle(widgetSettingsEntry.value) })
})

function widgetBounds(entry: { appId: string; widgetId: string }): { minW: number; minH: number; maxW: number; maxH: number } {
  const def = widgetDefFor(entry)
  return {
    minW: def?.minWidth ?? 1,
    minH: def?.minHeight ?? 1,
    maxW: launcherPlatform === 'pc' ? 64 : Math.min(def?.maxWidth ?? 8, 4),
    maxH: def?.maxHeight ?? 8,
  }
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value))
}

function entryGridStyle(entry: Entry): Record<string, string> | undefined {
  if (launcherPlatform !== 'mobile' || entry.type !== 'widget') return undefined
  return {
    gridColumn: `span ${entry.w}`,
    gridRow: `span ${entry.h}`,
  }
}

function pcWidgetStyle(entry: WidgetEntry): Record<string, string> {
  const x = entry.x ?? 0
  const y = entry.y ?? 0
  return {
    left: `${x * PC_PITCH_X}px`,
    top: `${y * PC_PITCH_Y}px`,
    width: `${entry.w * PC_CELL_W + (entry.w - 1) * PC_GRID_GAP}px`,
    height: `${entry.h * PC_CELL_H + (entry.h - 1) * PC_GRID_GAP}px`,
  }
}

const appOfKey = (key?: string): AiApp | undefined => (key && key.startsWith('app:') ? appsState.find(item => item.id === key.slice(4)) : undefined)
const sysOf = (key?: string): SysItem | undefined => (key && key.startsWith('sys:') ? sysItems.value.find(item => `sys:${item.id}` === key) : undefined)

function keyLabel(key?: string): string {
  const app = appOfKey(key)
  if (app) return appDisplayName(app)
  return sysOf(key)?.label || ''
}

function customIcon(key?: string): string | undefined {
  const icon = key ? desktopStore.iconFor(key) : ''
  return icon || undefined
}

const iconTargetApp = computed(() => appOfKey(iconTargetKey.value))
const iconTargetSys = computed(() => sysOf(iconTargetKey.value))
const iconTargetValue = computed(() => desktopStore.iconFor(iconTargetKey.value))
const iconDialogTitle = computed(() => t('launcher.changeIconTitle', { name: keyLabel(iconTargetKey.value) }))

function folderOfItem(key: string): FolderEntry | null {
  return folders.value.find(folder => folder.items.includes(key)) || null
}

function entryKey(entry: Entry): string {
  if (entry.type === 'item') return `item-${entry.key}`
  if (entry.type === 'folder') return `folder-${entry.id}`
  return `widget-${entry.id}`
}

function entryLabel(entry: Entry): string {
  if (entry.type === 'folder') return entry.name
  if (entry.type === 'widget') return widgetTitle(entry)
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
  const widgetIds = new Set<string>()
  const result: Entry[] = []
  for (const entry of raw) {
    if (entry.type === 'widget') {
      if (!entry.id || !entry.appId || !entry.widgetId || widgetIds.has(entry.id)) continue
      widgetIds.add(entry.id)
      const bounds = widgetBounds(entry)
      const maxW = bounds.maxW
      const w = clamp(Math.round(Number(entry.w) || 1), Math.min(bounds.minW, maxW), maxW)
      const h = clamp(Math.round(Number(entry.h) || 1), bounds.minH, bounds.maxH)
      if (launcherPlatform === 'pc') {
        result.push({
          type: 'widget',
          id: entry.id,
          appId: entry.appId,
          widgetId: entry.widgetId,
          w,
          h,
          x: Math.max(0, Math.round(Number(entry.x) || 0)),
          y: Math.max(0, Math.round(Number(entry.y) || 0)),
        })
      } else {
        result.push({ type: 'widget', id: entry.id, appId: entry.appId, widgetId: entry.widgetId, w, h })
      }
      continue
    }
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
      if (type === 'widget' && typeof raw.id === 'string' && typeof raw.appId === 'string' && typeof raw.widgetId === 'string') {
        result.push({
          type: 'widget',
          id: raw.id,
          appId: raw.appId,
          widgetId: raw.widgetId,
          w: Number(raw.w) || 1,
          h: Number(raw.h) || 1,
          x: typeof raw.x === 'number' ? raw.x : undefined,
          y: typeof raw.y === 'number' ? raw.y : undefined,
        })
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
    saveLauncherLayout(launcherPlatform, JSON.stringify({ items: entries.value })).catch(() => {})
  }, 500)
}

function onDragStart(event: DragEvent, entry: Entry): void {
  if (entry.type === 'widget') {
    event.preventDefault()
    return
  }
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
  if (entry.type === 'widget') return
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
  if (entry.type === 'widget') return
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

function toggleSelected(key: string): void {
  if (selectedKeys.value.includes(key)) {
    selectedKeys.value = selectedKeys.value.filter(item => item !== key)
  } else {
    selectedKeys.value = [...selectedKeys.value, key]
  }
  selectionAnchorKey.value = key
}

function selectRange(targetKey: string): void {
  const keys = entries.value.map(entryKey)
  const anchor = selectionAnchorKey.value && keys.includes(selectionAnchorKey.value) ? selectionAnchorKey.value : targetKey
  const from = keys.indexOf(anchor)
  const to = keys.indexOf(targetKey)
  if (from < 0 || to < 0) return
  const start = Math.min(from, to)
  const end = Math.max(from, to)
  selectedKeys.value = keys.slice(start, end + 1)
}

function openEntry(entry: Entry): void {
  if (entry.type === 'widget') return
  if (entry.type === 'folder') {
    activeFolderId.value = entry.id
    folderOpen.value = true
    return
  }
  openKey(entry.key)
}

function onEntryClick(entry: Entry, event?: MouseEvent): void {
  if (entry.type === 'widget') return
  if (ignoreNextMenuClick) {
    ignoreNextMenuClick = false
    return
  }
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
  const key = entryKey(entry)
  if (launcherPlatform === 'pc') {
    if (event && (event.ctrlKey || event.metaKey)) {
      toggleSelected(key)
      return
    }
    if (event?.shiftKey) {
      if (!selectionAnchorKey.value) selectionAnchorKey.value = key
      selectRange(key)
      return
    }
    if (entry.type === 'folder') {
      selectedKeys.value = []
      selectionAnchorKey.value = key
      openEntry(entry)
      return
    }
    if (desktopStore.openMode === 'single') {
      closeMenu()
      selectedKeys.value = []
      selectionAnchorKey.value = ''
      openEntry(entry)
      return
    }
    selectedKeys.value = [key]
    selectionAnchorKey.value = key
    return
  }
  selectedKeys.value = []
  selectionAnchorKey.value = key
  openEntry(entry)
}

function onEntryDoubleClick(entry: Entry): void {
  if (launcherPlatform !== 'pc' || entry.type !== 'item') return
  if (desktopStore.openMode !== 'double') return
  selectedKeys.value = []
  selectionAnchorKey.value = ''
  openEntry(entry)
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
  if (launcherPlatform === 'mobile') {
    folderOpen.value = false
    router.push(`/apps/${app.id}`)
    return
  }
  tabsStore.open(app.id, appDisplayName(app))
  folderOpen.value = false
  if (router.currentRoute.value.path !== '/apps') router.push('/apps')
}

async function createFolder(entryKeys: string[]): Promise<void> {
  closeMenu()
  const selectedSet = new Set(entryKeys)
  const picked = entries.value.filter(entry => entry.type !== 'widget' && selectedSet.has(entryKey(entry)))
  if (!picked.length) return
  const keys: string[] = []
  const seen = new Set<string>()
  for (const entry of picked) {
    if (entry.type === 'widget') continue
    const list = entry.type === 'item' ? [entry.key] : entry.items
    for (const key of list) {
      if (seen.has(key)) continue
      seen.add(key)
      keys.push(key)
    }
  }
  if (!keys.length) return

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
  const folder: FolderEntry = { type: 'folder', id: `f_${Date.now()}`, name: folderName, items: keys }
  entries.value = entries.value.filter(entry => !selectedSet.has(entryKey(entry)))
  entries.value.push(folder)
  selectedKeys.value = []
  selectionAnchorKey.value = ''
  scheduleSave()
}

function createFolderWith(entry: Entry): void {
  void createFolder([entryKey(entry)])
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
  const key = entryKey(entry)
  selectedKeys.value = selectedKeys.value.filter(item => item !== key)
  if (selectionAnchorKey.value === key) selectionAnchorKey.value = ''
  if (activeFolderId.value === entry.id) folderOpen.value = false
  scheduleSave()
}

function onEntryContextMenu(event: MouseEvent, entry: Entry): void {
  if (launcherPlatform !== 'pc') return
  if (entry.type === 'widget') openWidgetMenu(event, entry)
  else openEntryMenu(event, entry)
}

function openEntryMenu(event: MouseEvent, entry: Entry): void {
  if (entry.type === 'widget') {
    openWidgetMenu(event, entry)
    return
  }
  const key = entryKey(entry)
  if (launcherPlatform === 'pc') {
    if (!selectedKeys.value.includes(key)) {
      selectedKeys.value = [key]
      selectionAnchorKey.value = key
    }
    menu.keys = selectedKeys.value.length ? [...selectedKeys.value] : [key]
  } else {
    menu.keys = [key]
  }
  menu.entry = entry
  menu.inFolder = false
  showMenuAt(event.clientX, event.clientY)
}

function openFolderItemMenu(event: MouseEvent, key: string): void {
  menu.entry = { type: 'item', key }
  menu.keys = [key]
  menu.inFolder = true
  showMenuAt(event.clientX, event.clientY)
}

function onFolderItemContextMenu(event: MouseEvent, key: string): void {
  if (launcherPlatform !== 'pc') return
  openFolderItemMenu(event, key)
}

function showMenuAt(x: number, y: number, height = 180): void {
  const width = 168
  menu.x = Math.min(x, window.innerWidth - width - 8)
  menu.y = Math.max(8, Math.min(y, window.innerHeight - height - 8))
  menuDismissClick = false
  menu.visible = true
}

function closeMenu(): void {
  menu.visible = false
  menu.entry = null
  menu.keys = []
  menu.inFolder = false
}

function onBlankContextMenu(event: MouseEvent): void {
  if (launcherPlatform !== 'pc') return
  closeMenu()
  selectedKeys.value = []
  selectionAnchorKey.value = ''
  selectedWidgetId.value = ''
  blankMenuPoint.x = event.clientX
  blankMenuPoint.y = event.clientY
  menu.entry = null
  menu.keys = []
  menu.inFolder = false
  showMenuAt(event.clientX, event.clientY, 92)
}

function openDesktopSettings(): void {
  closeMenu()
  desktopSettingsForm.openMode = desktopStore.openMode
  desktopSettingsForm.appearance = desktopStore.appearance
  backgroundDialogOpen.value = true
  void desktopStore.refreshBackground()
  void desktopStore.refreshSettings()
}

async function saveDesktopSettings(): Promise<void> {
  if (desktopSettingsSaving.value) return
  desktopSettingsSaving.value = true
  try {
    await desktopStore.saveDesktopSettings(desktopSettingsForm.openMode, desktopSettingsForm.appearance)
    backgroundDialogOpen.value = false
    ElMessage.success({ __key: 'launcher.desktopSettingsSaved' })
  } catch {
  } finally {
    desktopSettingsSaving.value = false
  }
}

async function refreshWidgetCatalog(): Promise<void> {
  widgetDialogLoading.value = true
  try {
    widgetCatalog.value = await getLauncherWidgets()
  } catch {
  } finally {
    widgetDialogLoading.value = false
  }
}

function openWidgetDialog(): void {
  closeMenu()
  widgetDialogOpen.value = true
  void refreshWidgetCatalog()
}

function pcWidgetArea(): { cols: number; rows: number } {
  const rect = stageRef.value?.getBoundingClientRect()
  if (!rect) return { cols: 8, rows: 8 }
  return {
    cols: Math.max(1, Math.floor((rect.width + PC_GRID_GAP) / PC_PITCH_X)),
    rows: Math.max(1, Math.floor((rect.height + PC_GRID_GAP) / PC_PITCH_Y)),
  }
}

function addWidget(widget: LauncherWidget): void {
  const id = `w_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`
  const w = launcherPlatform === 'mobile' ? Math.min(widget.width, 4) : widget.width
  const entry: WidgetEntry = {
    type: 'widget',
    id,
    appId: widget.appId,
    widgetId: widget.widgetId,
    w,
    h: widget.height,
  }
  if (launcherPlatform === 'pc') {
    const rect = stageRef.value?.getBoundingClientRect()
    const area = pcWidgetArea()
    const rawX = rect ? Math.round((blankMenuPoint.x - rect.left) / PC_PITCH_X) : 2
    const rawY = rect ? Math.round((blankMenuPoint.y - rect.top) / PC_PITCH_Y) : 0
    entry.x = clamp(rawX, 0, Math.max(0, area.cols - entry.w))
    entry.y = clamp(rawY, 0, Math.max(0, area.rows - entry.h))
    selectedWidgetId.value = id
  }
  entries.value.push(entry)
  widgetDialogOpen.value = false
  scheduleSave()
}

function removeWidget(entry: WidgetEntry): void {
  closeMenu()
  entries.value = entries.value.filter(item => item !== entry)
  if (selectedWidgetId.value === entry.id) selectedWidgetId.value = ''
  scheduleSave()
}

function resizeWidget(entry: WidgetEntry, dw: number, dh: number): void {
  const bounds = widgetBounds(entry)
  const area = launcherPlatform === 'pc' ? pcWidgetArea() : null
  const maxW = area ? Math.max(bounds.minW, Math.min(bounds.maxW, area.cols - (entry.x ?? 0))) : bounds.maxW
  const nextW = clamp(entry.w + dw, Math.min(bounds.minW, maxW), maxW)
  const nextH = clamp(entry.h + dh, bounds.minH, bounds.maxH)
  entry.w = nextW
  entry.h = nextH
  if (area) {
    entry.x = clamp(entry.x ?? 0, 0, Math.max(0, area.cols - entry.w))
    entry.y = clamp(entry.y ?? 0, 0, Math.max(0, area.rows - entry.h))
  }
  closeMenu()
  scheduleSave()
}

function openWidgetSettings(entry: WidgetEntry): void {
  closeMenu()
  const def = widgetDefFor(entry)
  if (!def?.settingsUrl) return
  widgetSettingsEntry.value = entry
  widgetSettingsSaving.value = false
  widgetSettingsReady.value = false
  widgetSettingsOpen.value = true
}

function saveWidgetSettings(): void {
  if (widgetSettingsSaving.value || !widgetSettingsReady.value) return
  const target = widgetSettingsFrameRef.value?.contentWindow
  if (!target) return
  widgetSettingsSaving.value = true
  target.postMessage({ type: 'bf-widget-settings-save' }, window.location.origin)
}

function onWidgetSettingsMessage(event: MessageEvent): void {
  if (event.origin !== window.location.origin) return
  if (event.source !== widgetSettingsFrameRef.value?.contentWindow) return
  const data = event.data as { type?: string; ok?: boolean } | null
  if (!data || typeof data !== 'object') return
  if (data.type === 'bf-widget-settings-ready') {
    widgetSettingsReady.value = true
  } else if (data.type === 'bf-widget-settings-saved') {
    widgetSettingsSaving.value = false
    if (data.ok) widgetSettingsOpen.value = false
  }
}

function onWidgetSettingsFrameLoad(): void {
  syncWidgetSettingsFrameSkin()
  if (widgetSettingsWindow) unregisterWidgetSource(widgetSettingsWindow)
  widgetSettingsWindow = widgetSettingsFrameRef.value?.contentWindow || null
  registerWidgetSource(widgetSettingsWindow)
}

function onWidgetSettingsClosed(): void {
  if (widgetSettingsWindow) {
    unregisterWidgetSource(widgetSettingsWindow)
    widgetSettingsWindow = null
  }
  const entry = widgetSettingsEntry.value
  if (entry) refreshWidgetFrames(entry.appId, entry.widgetId)
  widgetSettingsEntry.value = null
  widgetSettingsSaving.value = false
  widgetSettingsReady.value = false
}

function refreshWidgetFrames(appId: string, widgetId: string): void {
  for (const entry of entries.value) {
    if (entry.type !== 'widget' || entry.appId !== appId || entry.widgetId !== widgetId) continue
    widgetRefreshKeys[entry.id] = (widgetRefreshKeys[entry.id] || 0) + 1
  }
}

function openWidgetMenu(event: MouseEvent, entry: WidgetEntry): void {
  closeMenu()
  if (launcherPlatform === 'pc') selectedWidgetId.value = entry.id
  menu.entry = entry
  menu.keys = [entryKey(entry)]
  menu.inFolder = false
  let x = event.clientX
  let y = event.clientY
  if (!x && !y) {
    const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect()
    if (rect) {
      x = rect.right
      y = rect.bottom
    }
  }
  showMenuAt(x, y, 220)
}

const WIDGET_LONG_PRESS_MS = 280
const widgetGesture = reactive({
  active: false,
  pending: false,
  mode: '' as '' | 'move' | 'resize',
  id: '',
  pointerId: -1,
  startX: 0,
  startY: 0,
  baseX: 0,
  baseY: 0,
  baseW: 0,
  baseH: 0,
  overToken: '',
})
let widgetPressTimer: number | null = null
let widgetCaptureEl: HTMLElement | null = null
let widgetGrabOffsetX = 0
let widgetGrabOffsetY = 0
let widgetGridMetrics: MobileGridMetrics | null = null

interface MobileGridMetrics {
  left: number
  top: number
  cols: number
  colWidth: number
  rowHeight: number
  colGap: number
  rowGap: number
}

function readMobileGridMetrics(): MobileGridMetrics | null {
  const grid = document.querySelector<HTMLElement>('.grid')
  if (!grid) return null
  const style = getComputedStyle(grid)
  const rect = grid.getBoundingClientRect()
  const columnWidths = style.gridTemplateColumns
    .split(/\s+/)
    .filter(Boolean)
    .map(value => parseFloat(value))
    .filter(value => Number.isFinite(value))
  if (!columnWidths.length) return null
  const colWidth = columnWidths[0]
  if (!colWidth) return null
  const rowHeight = parseFloat(style.gridAutoRows)
  if (!Number.isFinite(rowHeight)) return null
  return {
    left: rect.left + grid.clientLeft + (parseFloat(style.paddingLeft) || 0),
    top: rect.top + grid.clientTop + (parseFloat(style.paddingTop) || 0),
    cols: columnWidths.length,
    colWidth,
    rowHeight,
    colGap: parseFloat(style.columnGap) || 0,
    rowGap: parseFloat(style.rowGap) || 0,
  }
}

function mobileWidgetPlacement(
  remaining: Entry[],
  source: WidgetEntry,
  insertIndex: number,
  cols: number
): { row: number; col: number; holesBefore: number } {
  const occupied = new Set<number>()
  let cursorRow = 0
  let cursorCol = 0
  let placement = { row: 0, col: 0, holesBefore: 0 }
  const total = remaining.length + 1
  for (let i = 0; i < total; i += 1) {
    const isSource = i === insertIndex
    const entry = isSource ? source : remaining[i < insertIndex ? i : i - 1]
    if (!entry) continue
    const w = entry.type === 'widget' ? clamp(entry.w, 1, cols) : 1
    const h = entry.type === 'widget' ? Math.max(1, entry.h) : 1
    let row = cursorRow
    let col = cursorCol
    while (true) {
      if (col + w > cols) {
        row += 1
        col = 0
        continue
      }
      let fits = true
      for (let r = row; r < row + h && fits; r += 1) {
        for (let c = col; c < col + w; c += 1) {
          if (occupied.has(r * cols + c)) {
            fits = false
            break
          }
        }
      }
      if (fits) break
      col += 1
    }
    for (let r = row; r < row + h; r += 1) {
      for (let c = col; c < col + w; c += 1) occupied.add(r * cols + c)
    }
    if (isSource) {
      const limit = row * cols
      let occupiedBefore = 0
      occupied.forEach(key => {
        if (key < limit) occupiedBefore += 1
      })
      placement = { row, col, holesBefore: limit - occupiedBefore }
    }
    cursorRow = row
    cursorCol = col + 1
  }
  return placement
}

function findMobileWidgetIndex(
  entry: WidgetEntry,
  desiredRow: number,
  desiredCol: number,
  cols: number
): number {
  const remaining = entries.value.filter(item => item !== entry)
  const currentIndex = entries.value.findIndex(item => item === entry)
  let bestIndex = Math.max(0, currentIndex)
  let bestDistance = Number.POSITIVE_INFINITY
  let bestHoles = Number.POSITIVE_INFINITY
  let bestMove = Number.POSITIVE_INFINITY
  for (let i = 0; i <= remaining.length; i += 1) {
    const placement = mobileWidgetPlacement(remaining, entry, i, cols)
    const distance = Math.abs(placement.row - desiredRow) + Math.abs(placement.col - desiredCol)
    const move = Math.abs(i - currentIndex)
    if (
      distance < bestDistance ||
      (distance === bestDistance && placement.holesBefore < bestHoles) ||
      (distance === bestDistance && placement.holesBefore === bestHoles && move < bestMove)
    ) {
      bestIndex = i
      bestDistance = distance
      bestHoles = placement.holesBefore
      bestMove = move
    }
  }
  return bestIndex
}

function widgetEntryById(id: string): WidgetEntry | undefined {
  return entries.value.find((entry): entry is WidgetEntry => entry.type === 'widget' && entry.id === id)
}

function clearWidgetPressTimer(): void {
  if (widgetPressTimer !== null) {
    window.clearTimeout(widgetPressTimer)
    widgetPressTimer = null
  }
}

function bindWidgetGesture(): void {
  window.addEventListener('pointermove', onWidgetPointerMove, { passive: false })
  window.addEventListener('pointerup', onWidgetPointerEnd)
  window.addEventListener('pointercancel', onWidgetPointerEnd)
}

function unbindWidgetGesture(): void {
  window.removeEventListener('pointermove', onWidgetPointerMove)
  window.removeEventListener('pointerup', onWidgetPointerEnd)
  window.removeEventListener('pointercancel', onWidgetPointerEnd)
}

function resetWidgetGesture(): void {
  clearWidgetPressTimer()
  if (widgetCaptureEl && widgetGesture.pointerId >= 0 && widgetCaptureEl.hasPointerCapture(widgetGesture.pointerId)) {
    widgetCaptureEl.releasePointerCapture(widgetGesture.pointerId)
  }
  widgetCaptureEl = null
  widgetGesture.active = false
  widgetGesture.pending = false
  widgetGesture.mode = ''
  widgetGesture.id = ''
  widgetGesture.pointerId = -1
  widgetGesture.overToken = ''
  widgetGrabOffsetX = 0
  widgetGrabOffsetY = 0
  widgetGridMetrics = null
  unbindWidgetGesture()
}

function onWidgetDragStart(event: PointerEvent, entry: WidgetEntry): void {
  if (event.pointerType === 'mouse' && event.button !== 0) return
  event.preventDefault()
  event.stopPropagation()
  resetWidgetGesture()
  closeMenu()
  if (launcherPlatform === 'pc') selectedWidgetId.value = entry.id
  widgetGesture.mode = 'move'
  widgetGesture.id = entry.id
  widgetGesture.pointerId = event.pointerId
  const captureEl = event.currentTarget as HTMLElement | null
  if (captureEl?.setPointerCapture) {
    try {
      captureEl.setPointerCapture(event.pointerId)
      widgetCaptureEl = captureEl
    } catch {
    }
  }
  widgetGesture.startX = event.clientX
  widgetGesture.startY = event.clientY
  widgetGesture.baseX = entry.x ?? 0
  widgetGesture.baseY = entry.y ?? 0
  widgetGesture.baseW = entry.w
  widgetGesture.baseH = entry.h
  if (launcherPlatform === 'mobile') {
    const cell = (event.currentTarget as HTMLElement | null)?.closest('.cell')
    const rect = cell?.getBoundingClientRect()
    if (rect) {
      widgetGrabOffsetX = event.clientX - rect.left
      widgetGrabOffsetY = event.clientY - rect.top
    }
    widgetGridMetrics = readMobileGridMetrics()
  }
  bindWidgetGesture()
  if (event.pointerType === 'mouse') {
    widgetGesture.active = true
    return
  }
  widgetGesture.pending = true
  widgetPressTimer = window.setTimeout(() => {
    widgetPressTimer = null
    if (!widgetGesture.pending || widgetGesture.pointerId !== event.pointerId) return
    widgetGesture.pending = false
    widgetGesture.active = true
    navigator.vibrate?.(10)
  }, WIDGET_LONG_PRESS_MS)
}

function onWidgetResizeStart(event: PointerEvent, entry: WidgetEntry): void {
  if (launcherPlatform !== 'pc' || (event.pointerType === 'mouse' && event.button !== 0)) return
  event.preventDefault()
  event.stopPropagation()
  resetWidgetGesture()
  closeMenu()
  selectedWidgetId.value = entry.id
  widgetGesture.active = true
  widgetGesture.mode = 'resize'
  widgetGesture.id = entry.id
  widgetGesture.pointerId = event.pointerId
  widgetGesture.startX = event.clientX
  widgetGesture.startY = event.clientY
  widgetGesture.baseX = entry.x ?? 0
  widgetGesture.baseY = entry.y ?? 0
  widgetGesture.baseW = entry.w
  widgetGesture.baseH = entry.h
  bindWidgetGesture()
}

function onWidgetPointerMove(event: PointerEvent): void {
  if (widgetGesture.pointerId !== event.pointerId || (!widgetGesture.pending && !widgetGesture.active)) return
  const dx = event.clientX - widgetGesture.startX
  const dy = event.clientY - widgetGesture.startY
  if (widgetGesture.pending) {
    if (Math.abs(dx) > 6 || Math.abs(dy) > 6) resetWidgetGesture()
    return
  }
  const entry = widgetEntryById(widgetGesture.id)
  if (!entry) return
  if (event.cancelable) event.preventDefault()
  if (launcherPlatform === 'mobile') {
    if (widgetGesture.mode !== 'move') return
    const metrics = widgetGridMetrics
    if (!metrics) return
    const virtualX = event.clientX - widgetGrabOffsetX
    const virtualY = event.clientY - widgetGrabOffsetY
    const colPitch = metrics.colWidth + metrics.colGap
    const rowPitch = metrics.rowHeight + metrics.rowGap
    if (colPitch <= 0 || rowPitch <= 0) return
    const width = clamp(entry.w, 1, metrics.cols)
    const desiredCol = clamp(Math.floor((virtualX - metrics.left + 0.5) / colPitch), 0, metrics.cols - width)
    const desiredRow = Math.max(0, Math.floor((virtualY - metrics.top + 0.5) / rowPitch))
    const targetCell = `${desiredRow}:${desiredCol}`
    if (targetCell === widgetGesture.overToken) return
    widgetGesture.overToken = targetCell
    const currentIndex = entries.value.findIndex(item => item === entry)
    const targetIndex = findMobileWidgetIndex(entry, desiredRow, desiredCol, metrics.cols)
    if (targetIndex === currentIndex) return
    entries.value.splice(currentIndex, 1)
    entries.value.splice(targetIndex, 0, entry)
    return
  }
  const area = pcWidgetArea()
  if (widgetGesture.mode === 'move') {
    entry.x = clamp(widgetGesture.baseX + Math.round(dx / PC_PITCH_X), 0, Math.max(0, area.cols - entry.w))
    entry.y = clamp(widgetGesture.baseY + Math.round(dy / PC_PITCH_Y), 0, Math.max(0, area.rows - entry.h))
    return
  }
  const bounds = widgetBounds(entry)
  const x = entry.x ?? 0
  const y = entry.y ?? 0
  const maxW = Math.min(bounds.maxW, Math.max(bounds.minW, area.cols - x))
  const maxH = Math.min(bounds.maxH, Math.max(bounds.minH, area.rows - y))
  entry.w = clamp(widgetGesture.baseW + Math.round(dx / PC_PITCH_X), bounds.minW, maxW)
  entry.h = clamp(widgetGesture.baseH + Math.round(dy / PC_PITCH_Y), bounds.minH, maxH)
}

function onWidgetPointerEnd(event?: PointerEvent): void {
  if (event && widgetGesture.pointerId >= 0 && event.pointerId !== widgetGesture.pointerId) return
  const wasActive = widgetGesture.active
  resetWidgetGesture()
  if (wasActive) scheduleSave()
}

function onWidgetContextMenu(event: MouseEvent, entry: WidgetEntry): void {
  if (launcherPlatform === 'mobile') return
  openWidgetMenu(event, entry)
}

function openIconDialogForKey(key: string): void {
  closeMenu()
  iconTargetKey.value = key
  iconDialogOpen.value = true
  void desktopStore.refreshIcons()
}

function openIconPicker(): void {
  if (iconUploading.value) return
  iconInput.value?.click()
}

async function useCustomIcon(icon: string): Promise<void> {
  try {
    await desktopStore.selectIcon(iconTargetKey.value, icon)
  } catch {
  }
}

function useDefaultIcon(): void {
  void useCustomIcon('')
}

async function removeIconImage(icon: string): Promise<void> {
  try {
    await desktopStore.removeIcon(icon)
  } catch {
  }
}

function iconMimeOf(file: File): string | null {
  const name = file.name.toLowerCase()
  if (name.endsWith('.svg') || file.type === 'image/svg+xml') return 'image/svg+xml'
  if (name.endsWith('.png') || file.type === 'image/png') return 'image/png'
  if (name.endsWith('.jpg') || name.endsWith('.jpeg') || file.type === 'image/jpeg' || file.type === 'image/jpg') return 'image/jpeg'
  if (name.endsWith('.webp') || file.type === 'image/webp') return 'image/webp'
  if (name.endsWith('.gif') || file.type === 'image/gif') return 'image/gif'
  return null
}

function readIconFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result || ''))
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })
}

async function onIconFileChange(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files || [])
  input.value = ''
  if (!files.length) return
  iconUploading.value = true
  try {
    for (const file of files) {
      const mime = iconMimeOf(file)
      if (!mime) {
        ElMessage.error({ __key: 'launcher.iconInvalid' })
        continue
      }
      let dataUrl = ''
      try {
        dataUrl = await readIconFileAsDataUrl(file)
      } catch {
        ElMessage.error({ __key: 'launcher.iconLoadFailed' })
        continue
      }
      const payload = dataUrl.split(',')[1] || ''
      try {
        await desktopStore.addIcon(`data:${mime};base64,${payload}`)
      } catch {
      }
    }
  } finally {
    iconUploading.value = false
  }
}

function openBackgroundPicker(): void {
  if (backgroundUploading.value) return
  backgroundInput.value?.click()
}

async function useBackgroundImage(image: string): Promise<void> {
  try {
    await desktopStore.selectBackground(image)
  } catch {
  }
}

function useDefaultBackground(): void {
  void useBackgroundImage('')
}

async function removeBackgroundImage(image: string): Promise<void> {
  try {
    await desktopStore.removeBackground(image)
  } catch {
  }
}

function loadBackgroundImage(file: File): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file)
    const image = new Image()
    image.onload = () => {
      URL.revokeObjectURL(url)
      resolve(image)
    }
    image.onerror = () => {
      URL.revokeObjectURL(url)
      reject(new Error('IMAGE_LOAD_FAILED'))
    }
    image.src = url
  })
}

async function optimizeBackgroundImage(file: File): Promise<string> {
  const image = await loadBackgroundImage(file)
  const maxLength = 1_500_000
  const attempts = [
    { maxSide: 1920, quality: 0.85 },
    { maxSide: 1600, quality: 0.8 },
    { maxSide: 1280, quality: 0.75 },
    { maxSide: 1024, quality: 0.7 },
  ]
  let result = ''
  for (const attempt of attempts) {
    const scale = Math.min(1, attempt.maxSide / Math.max(image.naturalWidth, image.naturalHeight))
    const width = Math.max(1, Math.round(image.naturalWidth * scale))
    const height = Math.max(1, Math.round(image.naturalHeight * scale))
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    const ctx = canvas.getContext('2d')
    if (!ctx) throw new Error('CANVAS_UNAVAILABLE')
    ctx.fillStyle = '#ffffff'
    ctx.fillRect(0, 0, width, height)
    ctx.drawImage(image, 0, 0, width, height)
    result = canvas.toDataURL('image/jpeg', attempt.quality)
    if (result.length <= maxLength) return result
  }
  throw new Error('IMAGE_TOO_LARGE')
}

async function onBackgroundFileChange(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files || [])
  input.value = ''
  if (!files.length) return
  backgroundUploading.value = true
  try {
    for (const file of files) {
      if (!file.type.startsWith('image/')) {
        ElMessage.error({ __key: 'launcher.backgroundInvalid' })
        continue
      }
      let image = ''
      try {
        image = await optimizeBackgroundImage(file)
      } catch {
        ElMessage.error({ __key: 'launcher.backgroundLoadFailed' })
        continue
      }
      try {
        await desktopStore.addBackground(image)
      } catch {
      }
    }
  } finally {
    backgroundUploading.value = false
  }
}

function onLauncherClick(): void {
  if (ignoreNextMenuClick) {
    ignoreNextMenuClick = false
    return
  }
  if (selectionJustFinished) {
    selectionJustFinished = false
    return
  }
  if (suppressClick) {
    suppressClick = false
    return
  }
  closeMenu()
  selectedKeys.value = []
  selectedWidgetId.value = ''
}

function cleanupSelectionPointer(): void {
  window.removeEventListener('pointermove', onSelectionPointerMove)
  window.removeEventListener('pointerup', onSelectionPointerEnd)
  window.removeEventListener('pointercancel', onSelectionPointerEnd)
  selectionPointerId = -1
  selectionBox.dragging = false
}

function onLauncherPointerDown(event: PointerEvent): void {
  ignoreNextMenuClick = false
  if (launcherPlatform !== 'pc' || event.button !== 0) return
  const target = event.target as HTMLElement | null
  if (!target || target.closest('.cell, .ctx-menu, .ctx-mask, button, .el-dialog, .widget-shell, .widget-layer')) return
  if (menu.visible) closeMenu()
  const additive = event.ctrlKey || event.metaKey
  if (!additive) selectedKeys.value = []
  selectionPointerId = event.pointerId
  selectionBox.dragging = true
  selectionBox.active = false
  selectionBox.startX = event.clientX
  selectionBox.startY = event.clientY
  selectionBox.x = event.clientX
  selectionBox.y = event.clientY
  selectionBox.width = 0
  selectionBox.height = 0
  selectionBox.base = additive ? [...selectedKeys.value] : []
  window.addEventListener('pointermove', onSelectionPointerMove)
  window.addEventListener('pointerup', onSelectionPointerEnd)
  window.addEventListener('pointercancel', onSelectionPointerEnd)
}

function onSelectionPointerMove(event: PointerEvent): void {
  if (!selectionBox.dragging || event.pointerId !== selectionPointerId) return
  const dx = event.clientX - selectionBox.startX
  const dy = event.clientY - selectionBox.startY
  if (!selectionBox.active && Math.abs(dx) < 4 && Math.abs(dy) < 4) return
  selectionBox.active = true
  const left = Math.min(selectionBox.startX, event.clientX)
  const top = Math.min(selectionBox.startY, event.clientY)
  const right = Math.max(selectionBox.startX, event.clientX)
  const bottom = Math.max(selectionBox.startY, event.clientY)
  selectionBox.x = left
  selectionBox.y = top
  selectionBox.width = right - left
  selectionBox.height = bottom - top
  const hits = new Set(selectionBox.base)
  document.querySelectorAll<HTMLElement>('.launcher .cell[data-entry]').forEach(cell => {
    const rect = cell.getBoundingClientRect()
    if (rect.right < left || rect.left > right || rect.bottom < top || rect.top > bottom) return
    const key = cell.dataset.entry
    if (key) hits.add(key)
  })
  selectedKeys.value = Array.from(hits)
}

function onSelectionPointerEnd(event?: PointerEvent): void {
  if (event && selectionPointerId >= 0 && event.pointerId !== selectionPointerId) return
  const wasActive = selectionBox.active
  selectionBox.active = false
  cleanupSelectionPointer()
  if (wasActive) {
    selectionJustFinished = true
    window.setTimeout(() => {
      selectionJustFinished = false
    }, 120)
  }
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
let ignoreNextMenuClick = false
let touchIdentifier = -1
let touchBound = false
let touchHoverToken = ''

const ghostEntry = computed<ItemEntry | FolderEntry | undefined>(() => {
  const entry = entryByCellKey(touch.key)
  return entry && entry.type !== 'widget' ? entry : undefined
})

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
  if (ignoreNextMenuClick) {
    ignoreNextMenuClick = false
    return
  }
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
  document.addEventListener('touchend', onDocTouchEnd, { capture: true, passive: false })
  document.addEventListener('touchcancel', onDocTouchCancel, { capture: true, passive: false })
}

function unbindTouchTracking(): void {
  if (!touchBound) return
  touchBound = false
  document.removeEventListener('touchmove', onDocTouchMove)
  document.removeEventListener('touchend', onDocTouchEnd, true)
  document.removeEventListener('touchcancel', onDocTouchCancel, true)
}

function onTouchStart(event: TouchEvent, entry: Entry): void {
  if (entry.type === 'widget') return
  cancelBlankPress()
  clearPressTimer()
  ignoreNextMenuClick = false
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
      menu.keys = [entryKey(current)]
      menu.inFolder = false
      showMenuAt(touch.x, touch.y)
      ignoreNextMenuClick = true
    }
    suppressClick = true
    window.setTimeout(() => {
      suppressClick = false
    }, 700)
    if (navigator.vibrate) navigator.vibrate(12)
  }, 380)
}

function onFolderTouchStart(event: TouchEvent, key: string): void {
  cancelBlankPress()
  clearPressTimer()
  ignoreNextMenuClick = false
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
    menu.keys = [key]
    menu.inFolder = true
    showMenuAt(touch.x, touch.y)
    ignoreNextMenuClick = true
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
  if (touch.active && !touch.moved && event.cancelable) event.preventDefault()
  endTouchGesture()
}

function onDocTouchCancel(): void {
  endTouchGesture()
}

let blankPressTimer: ReturnType<typeof setTimeout> | null = null
let blankTouchIdentifier = -1
let blankTouchX = 0
let blankTouchY = 0
let blankPressX = 0
let blankPressY = 0
let blankTouchBound = false
let blankPressOpened = false

function clearBlankPress(): void {
  if (blankPressTimer) {
    clearTimeout(blankPressTimer)
    blankPressTimer = null
  }
}

function unbindBlankTouch(): void {
  if (!blankTouchBound) return
  blankTouchBound = false
  document.removeEventListener('touchmove', onBlankTouchMove)
  document.removeEventListener('touchend', onBlankTouchEnd, true)
  document.removeEventListener('touchcancel', onBlankTouchCancel, true)
}

function cancelBlankPress(): void {
  clearBlankPress()
  unbindBlankTouch()
  blankTouchIdentifier = -1
  blankPressOpened = false
}

function blankGestureTouch(list: TouchList): Touch | null {
  for (let i = 0; i < list.length; i += 1) {
    const item = list.item(i)
    if (item && item.identifier === blankTouchIdentifier) return item
  }
  return null
}

function onBlankTouchStart(event: TouchEvent): void {
  if (launcherPlatform !== 'mobile') return
  ignoreNextMenuClick = false
  const target = event.target as HTMLElement | null
  if (!target || target.closest('.cell, .widget-shell, .ctx-menu, .ctx-mask, button, .el-dialog, input, textarea')) {
    cancelBlankPress()
    return
  }
  if (menu.visible) return
  const point = event.touches[0]
  if (!point) return
  cancelBlankPress()
  blankTouchIdentifier = point.identifier
  blankTouchX = point.clientX
  blankTouchY = point.clientY
  blankPressX = point.clientX
  blankPressY = point.clientY
  if (!blankTouchBound) {
    blankTouchBound = true
    document.addEventListener('touchmove', onBlankTouchMove, { passive: true })
    document.addEventListener('touchend', onBlankTouchEnd, { capture: true, passive: false })
    document.addEventListener('touchcancel', onBlankTouchCancel, { capture: true, passive: false })
  }
  blankPressTimer = setTimeout(() => {
    blankPressTimer = null
    blankPressOpened = true
    closeMenu()
    selectedKeys.value = []
    selectedWidgetId.value = ''
    menu.entry = null
    menu.keys = []
    menu.inFolder = false
    showMenuAt(blankPressX, blankPressY, 56)
    ignoreNextMenuClick = true
    suppressClick = true
    window.setTimeout(() => {
      suppressClick = false
    }, 700)
    if (navigator.vibrate) navigator.vibrate(12)
  }, 480)
}

function onBlankTouchMove(event: TouchEvent): void {
  const point = blankGestureTouch(event.touches)
  if (!point) return
  blankTouchX = point.clientX
  blankTouchY = point.clientY
  if (Math.abs(blankTouchX - blankPressX) > 8 || Math.abs(blankTouchY - blankPressY) > 8) {
    cancelBlankPress()
  }
}

function onBlankTouchEnd(event: TouchEvent): void {
  if (blankTouchIdentifier >= 0 && !blankGestureTouch(event.changedTouches)) return
  if (blankPressOpened && event.cancelable) event.preventDefault()
  cancelBlankPress()
}

function onBlankTouchCancel(): void {
  cancelBlankPress()
}

const appStateKey = computed(() => {
  const apps = appsState
    .map(app => `${app.id}:${app.status}:${app.enabled}:${app.name}:${app.iconUrl}:${app.dirReady}:${app.settingsReady}`)
    .join('|')
  const prefs = prefsState
    .map(pref => `${pref.appId}:${pref.enabled}:${pref.order}`)
    .join('|')
  return `${apps}||${prefs}`
})
let widgetCatalogKey = ''

watch(appStateKey, async (key) => {
  if (!layoutLoaded.value || key === widgetCatalogKey) return
  widgetCatalogKey = key
  try {
    widgetCatalog.value = await getLauncherWidgets()
  } catch {
  }
})

watch(entries, () => {
  scheduleSave()
}, { deep: true })

watch(defaultKeys, () => {
  if (!layoutLoaded.value) return
  entries.value = normalize(entries.value)
  const validEntries = new Set(entries.value.map(entryKey))
  selectedKeys.value = selectedKeys.value.filter(key => validEntries.has(key))
})

onUnmounted(() => {
  cleanupSelectionPointer()
  cancelBlankPress()
  onWidgetPointerEnd()
  window.removeEventListener('message', onWidgetSettingsMessage)
  closeWidgetBridge()
})

onMounted(async () => {
  window.addEventListener('message', onWidgetSettingsMessage)
  const [layout, , widgets] = await Promise.all([
    getLauncherLayout(launcherPlatform).catch(() => ''),
    listApps().catch(() => []),
    getLauncherWidgets().catch(() => []),
  ])
  widgetCatalog.value = widgets
  widgetCatalogKey = appStateKey.value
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
.launcher-stage {
  position: relative;
  width: 100%;
}
.grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  grid-auto-rows: 106px;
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
.launcher--pc {
  background: transparent;
  padding: 16px 20px;
  user-select: none;
  overflow: auto;
}
.launcher--pc .launcher-stage {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
}
.launcher--pc .folder-preview {
  grid-template-columns: repeat(2, 14px);
  grid-template-rows: repeat(2, 14px);
  gap: 3px;
}
.launcher--pc .folder-slot {
  width: 14px;
  height: 14px;
  border-radius: 5px;
}
.launcher--pc .grid {
  display: grid;
  flex: 1 1 auto;
  grid-auto-flow: column;
  grid-template-columns: none;
  grid-template-rows: repeat(auto-fill, 78px);
  grid-auto-columns: 88px;
  align-content: start;
  justify-content: start;
  gap: 4px 4px;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  padding: 0;
  border: none;
  border-radius: 0;
}
.launcher--pc .empty {
  grid-column: auto;
  grid-row: 1 / span 4;
}
.launcher--pc .grid-drop {
  border: 1px dashed var(--el-color-primary-light-5);
  border-radius: 12px;
  padding: 8px;
  background: var(--el-color-primary-light-9);
}
.launcher--pc .cell {
  width: 88px;
  padding: 6px 4px 4px;
  gap: 4px;
  border-radius: 10px;
}
.launcher--pc .tile {
  width: 48px;
  height: 48px;
  border-radius: 12px;
}
.launcher--pc .empty {
  align-items: flex-start;
  padding: 40px 0;
}
.launcher--pc .grid-loading {
  position: absolute;
  inset: 0;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0;
  pointer-events: none;
}
.cell.cell-widget {
  padding: 0;
  gap: 0;
  overflow: hidden;
  border-radius: 16px;
  cursor: default;
  align-self: stretch;
  justify-self: stretch;
  min-width: 0;
  min-height: 0;
}
.cell.cell-widget:hover {
  background: transparent;
  box-shadow: none;
}
.cell.cell-widget.selected {
  background: transparent;
  box-shadow: none;
}
.widget-shell {
  position: relative;
  overflow: hidden;
  border-radius: 16px;
  background: var(--el-bg-color-overlay);
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.14), inset 0 0 0 1px var(--el-border-color-lighter);
}
.widget-shell--mobile {
  width: 100%;
  height: 100%;
}
.widget-more {
  position: absolute;
  right: 4px;
  bottom: 4px;
  z-index: 5;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: rgba(0, 0, 0, 0.34);
  color: #ffffff;
  font-size: 12px;
  cursor: pointer;
  opacity: 0.65;
}
.widget-more:hover,
.widget-more:active {
  opacity: 1;
}
.widget-layer {
  position: absolute;
  inset: 0;
  z-index: 20;
  pointer-events: none;
}
.widget-shell--pc {
  position: absolute;
  pointer-events: auto;
  transition: box-shadow 0.15s ease;
}
.widget-shell--pc:hover,
.widget-shell--pc.selected {
  z-index: 21;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.2), 0 0 0 1.5px var(--el-color-primary);
}
.widget-shell.widget-dragging {
  z-index: 30;
  opacity: 0.84;
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.28), 0 0 0 1.5px var(--el-color-primary);
}
.widget-drag-capture {
  position: fixed;
  inset: 0;
  z-index: 90;
  cursor: grabbing;
  touch-action: none;
}
.widget-shell.widget-pressing .widget-drag-grip {
  opacity: 1;
}
.widget-drag-area {
  position: absolute;
  top: 0;
  right: 0;
  left: 0;
  z-index: 4;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  height: 26px;
  padding-top: 5px;
  cursor: grab;
  touch-action: none;
  user-select: none;
  -webkit-user-select: none;
  -webkit-touch-callout: none;
}
.widget-drag-area:active,
.widget-dragging .widget-drag-area {
  cursor: grabbing;
}
.widget-drag-grip {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 15px;
  gap: 3px;
  border-radius: 999px;
  background: rgba(0, 0, 0, 0.34);
  opacity: 0.72;
  transition: opacity 0.15s ease, background 0.15s ease;
}
.widget-drag-area:hover .widget-drag-grip,
.widget-drag-area:active .widget-drag-grip,
.widget-dragging .widget-drag-grip {
  background: rgba(0, 0, 0, 0.52);
  opacity: 1;
}
.widget-drag-grip i {
  display: block;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: #ffffff;
}
.widget-control {
  position: absolute;
  z-index: 5;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0;
  border: none;
  color: #ffffff;
  cursor: pointer;
  opacity: 0;
  transition: opacity 0.12s ease, background 0.12s ease;
}
.widget-shell--pc:hover .widget-control,
.widget-shell--pc.selected .widget-control,
.widget-shell--pc:hover .widget-resize-handle,
.widget-shell--pc.selected .widget-resize-handle {
  opacity: 1;
}
.widget-remove {
  top: 5px;
  right: 5px;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: rgba(0, 0, 0, 0.45);
  font-size: 12px;
}
.widget-remove:hover {
  background: var(--el-color-danger);
}
.widget-resize-handle {
  position: absolute;
  right: 2px;
  bottom: 2px;
  z-index: 5;
  width: 18px;
  height: 18px;
  border-bottom-right-radius: 13px;
  background: linear-gradient(135deg, transparent 46%, var(--el-text-color-secondary) 46%, var(--el-text-color-secondary) 54%, transparent 54%, transparent 68%, var(--el-text-color-secondary) 68%, var(--el-text-color-secondary) 76%, transparent 76%);
  cursor: nwse-resize;
  opacity: 0;
  transition: opacity 0.12s ease;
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
  background: var(--cell-hover-bg, var(--el-fill-color-dark));
  box-shadow: inset 0 0 0 1px var(--cell-hover-ring, transparent);
}
.cell.dragging {
  opacity: 0.45;
}
.cell.folder-lifted {
  z-index: 2;
  background: var(--el-fill-color-dark);
  transform: scale(1.08);
  transition: transform 0.15s ease, background 0.15s ease;
}
.cell.folder-dragging {
  opacity: 0.45;
}
.cell.selected,
.cell.selected:hover {
  background: color-mix(in srgb, var(--el-color-primary) 24%, transparent);
  box-shadow: inset 0 0 0 1.5px var(--el-color-primary);
}
.cell.selected .tile {
  background: var(--el-bg-color);
  box-shadow: 0 2px 6px rgba(0, 0, 0, 0.1);
}
.home-container.dark .cell.selected .tile {
  background: var(--el-fill-color-light);
  box-shadow: none;
}
.home-container.dark .cell.selected,
.home-container.dark .cell.selected:hover {
  background: color-mix(in srgb, #2563eb 42%, transparent);
  box-shadow: inset 0 0 0 1.5px #60a5fa;
}
.selection-capture {
  position: fixed;
  inset: 0;
  z-index: 90;
  touch-action: none;
}
.selection-box {
  position: fixed;
  z-index: 45;
  border: 1px solid var(--el-color-primary);
  background: rgba(64, 158, 255, 0.14);
  background: color-mix(in srgb, var(--el-color-primary) 14%, transparent);
  border-radius: 3px;
  pointer-events: none;
}
.background-file-input {
  display: none;
}
.background-dialog-body {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.background-dialog-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.background-dialog-hint {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.background-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
  gap: 12px;
  max-height: 380px;
  overflow-y: auto;
  padding: 2px;
}
.background-card {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 10;
  padding: 0;
  border: 2px solid transparent;
  border-radius: 10px;
  overflow: hidden;
  background: var(--el-fill-color-light);
  cursor: pointer;
  transition: border-color 0.15s ease, box-shadow 0.15s ease;
}
.background-card-wrap {
  position: relative;
}
.background-delete {
  position: absolute;
  top: 6px;
  left: 6px;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  border-radius: 50%;
  background: rgba(0, 0, 0, 0.55);
  color: #fff;
  font-size: 13px;
  cursor: pointer;
  transition: background 0.15s ease;
}
.background-delete:hover {
  background: var(--el-color-danger);
}
.background-card:hover {
  border-color: var(--el-color-primary-light-5);
}
.background-card.active {
  border-color: var(--el-color-primary);
  box-shadow: 0 0 0 2px var(--el-color-primary-light-7);
}
.background-card img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.background-default {
  background: radial-gradient(circle at 18% 18%, #e6f1ff 0%, transparent 42%), linear-gradient(135deg, #a9c4e2 0%, #d0e0f0 100%);
}
.background-default-label {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  padding: 3px 10px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.78);
  color: #1f2937;
  font-size: 13px;
  font-weight: 600;
  white-space: nowrap;
}
.background-check {
  position: absolute;
  top: 6px;
  right: 6px;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  background: var(--el-color-primary);
  color: #fff;
  font-size: 13px;
}
.desktop-settings-body {
  max-height: min(70vh, 680px);
  overflow-y: auto;
  padding-right: 4px;
}
.desktop-setting-section {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-bottom: 16px;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
.desktop-setting-section:last-child {
  padding-bottom: 0;
  border-bottom: none;
}
.desktop-setting-head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  flex-wrap: wrap;
}
.desktop-setting-title {
  color: var(--el-text-color-primary);
  font-size: 14px;
  font-weight: 600;
}
.desktop-setting-hint {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.open-mode-options {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
}
.open-mode-option {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 38px;
  padding: 0 16px;
  border: 1px solid var(--el-border-color);
  border-radius: 10px;
  background: var(--el-fill-color-lighter);
  color: var(--el-text-color-regular);
  font-size: 13px;
  cursor: pointer;
  transition: border-color 0.15s ease, background 0.15s ease, color 0.15s ease;
}
.open-mode-option:hover {
  border-color: var(--el-color-primary-light-5);
}
.open-mode-option.active {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
  color: var(--el-color-primary);
  font-weight: 600;
}
.open-mode-radio {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  border: 1.5px solid var(--el-text-color-placeholder);
  box-sizing: border-box;
  transition: border-color 0.15s ease, border-width 0.15s ease;
}
.open-mode-option.active .open-mode-radio {
  border: 4px solid var(--el-color-primary);
}
.appearance-options {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}
.appearance-option {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  border: 1.5px solid var(--el-border-color);
  border-radius: 12px;
  background: var(--el-fill-color-lighter);
  text-align: left;
  cursor: pointer;
  transition: border-color 0.15s ease, background 0.15s ease, box-shadow 0.15s ease;
}
.appearance-option:hover {
  border-color: var(--el-color-primary-light-5);
}
.appearance-option.active {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
  box-shadow: 0 0 0 2px var(--el-color-primary-light-8);
}
.appearance-preview {
  position: relative;
  height: 96px;
  border-radius: 8px;
  overflow: hidden;
  background: radial-gradient(circle at 18% 18%, #e6f1ff 0%, transparent 42%), linear-gradient(135deg, #a9c4e2 0%, #d0e0f0 100%);
}
.appearance-preview--mac {
  background: linear-gradient(135deg, #7c3aed 0%, #3b82f6 48%, #ec4899 100%);
}
.preview-tile {
  position: absolute;
  width: 22px;
  height: 22px;
  border-radius: 6px;
  background: rgba(255, 255, 255, 0.84);
  box-shadow: 0 2px 5px rgba(15, 23, 42, 0.18);
}
.preview-tile.t1 {
  left: 12px;
  top: 12px;
}
.preview-tile.t2 {
  left: 40px;
  top: 12px;
}
.preview-tile.t3 {
  left: 12px;
  top: 40px;
}
.preview-taskbar {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 16px;
  background: rgba(255, 255, 255, 0.68);
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 0 8px;
}
.preview-taskbar i {
  width: 18px;
  height: 6px;
  border-radius: 2px;
  background: rgba(30, 64, 175, 0.28);
}
.preview-dock {
  position: absolute;
  left: 50%;
  bottom: 8px;
  transform: translateX(-50%);
  display: flex;
  gap: 5px;
  padding: 5px 8px;
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.28);
  border: 1px solid rgba(255, 255, 255, 0.42);
  backdrop-filter: blur(6px);
  box-shadow: 0 4px 10px rgba(15, 23, 42, 0.2);
}
.preview-dock i {
  width: 18px;
  height: 18px;
  border-radius: 5px;
  background: rgba(255, 255, 255, 0.92);
}
.appearance-option-info {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.appearance-option-name {
  color: var(--el-text-color-primary);
  font-size: 14px;
  font-weight: 600;
}
.appearance-option-desc {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.appearance-option-check {
  top: 14px;
  right: 14px;
  width: 20px;
  height: 20px;
}
.desktop-settings-body .background-grid {
  max-height: 220px;
}
.desktop-settings-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.launcher--pc.launcher--mac .tile {
  background: rgba(255, 255, 255, 0.24);
  border: 1px solid rgba(255, 255, 255, 0.4);
  backdrop-filter: blur(14px);
  box-shadow: 0 6px 18px rgba(15, 23, 42, 0.16);
}
.launcher--pc.launcher--mac .cell-label {
  color: #fff;
  text-shadow: 0 1px 3px rgba(0, 0, 0, 0.6);
}
.home-container.ink .launcher--pc.launcher--mac .tile {
  background: var(--el-fill-color-light);
  border-color: var(--el-border-color-lighter);
  box-shadow: none;
}
.home-container.ink .launcher--pc.launcher--mac .cell-label {
  color: var(--el-text-color-primary);
  text-shadow: none;
}
:global(.background-dialog) {
  max-width: calc(100vw - 32px);
}
:global(.background-dialog .el-dialog__body) {
  padding-top: 8px;
}
.icon-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
  gap: 12px;
  max-height: 380px;
  overflow-y: auto;
  padding: 2px;
}
.icon-card {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  aspect-ratio: 1 / 1;
  padding: 0;
  border: 2px solid transparent;
  border-radius: 12px;
  overflow: hidden;
  background: var(--el-fill-color-light);
  cursor: pointer;
  transition: border-color 0.15s ease, box-shadow 0.15s ease;
}
.icon-card:hover {
  border-color: var(--el-color-primary-light-5);
}
.icon-card.active {
  border-color: var(--el-color-primary);
  box-shadow: 0 0 0 2px var(--el-color-primary-light-7);
}
.icon-card img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.icon-card-default {
  flex-direction: column;
  gap: 8px;
  padding: 10px;
}
.icon-default-preview {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 48px;
  height: 48px;
  color: var(--el-text-color-primary);
}
.icon-default-label {
  font-size: 12px;
  color: var(--el-text-color-regular);
  text-align: center;
}
.icon-card-wrap {
  position: relative;
}
:global(.icon-dialog) {
  max-width: calc(100vw - 32px);
}
:global(.icon-dialog .el-dialog__body) {
  padding-top: 8px;
}
.widget-dialog-body {
  min-height: 84px;
}
.widget-dialog-state {
  padding: 24px 0;
  color: var(--el-text-color-secondary);
  font-size: 13px;
  text-align: center;
}
.widget-dialog-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 26px 12px;
  text-align: center;
}
.widget-dialog-empty-title {
  color: var(--el-text-color-primary);
  font-size: 14px;
  font-weight: 600;
}
.widget-dialog-empty-hint {
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.5;
}
.widget-catalog {
  display: flex;
  flex-direction: column;
  gap: 10px;
  max-height: 420px;
  overflow-y: auto;
}
.widget-catalog-card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  background: var(--el-fill-color-lighter);
}
.widget-catalog-icon {
  flex: 0 0 44px;
  width: 44px;
  height: 44px;
  overflow: hidden;
  border-radius: 12px;
}
.widget-catalog-info {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.widget-catalog-name {
  color: var(--el-text-color-primary);
  font-size: 14px;
  font-weight: 600;
}
.widget-catalog-app {
  color: var(--el-text-color-secondary);
  font-size: 11px;
}
.widget-catalog-desc {
  color: var(--el-text-color-regular);
  font-size: 12px;
  line-height: 1.45;
}
.widget-catalog-meta {
  color: var(--el-text-color-secondary);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
:global(.widget-dialog) {
  max-width: calc(100vw - 32px);
}
:global(.widget-dialog .el-dialog__body) {
  padding-top: 8px;
}
.widget-settings-frame {
  display: block;
  width: 100%;
  height: min(430px, 62vh);
  border: 0;
  border-radius: 10px;
  background: var(--el-fill-color-lighter);
}
:global(.widget-settings-dialog) {
  max-width: calc(100vw - 32px);
}
:global(.widget-settings-dialog .el-dialog__body) {
  padding-top: 8px;
  padding-bottom: 8px;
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
    grid-auto-rows: 98px;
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