import type { Component } from 'vue'
import {
  Back,
  Refresh,
  FolderOpened,
  Star,
  Setting,
  FullScreen,
  Notebook,
  List,
  CollectionTag,
  Document,
  Plus,
  Edit,
  Delete,
  Lock,
  Key,
  Search,
} from '@element-plus/icons-vue'

const iconMap: Record<string, Component> = {
  back: Back,
  refresh: Refresh,
  folder: FolderOpened,
  star: Star,
  bookmark: CollectionTag,
  toc: List,
  fullscreen: FullScreen,
  notes: Notebook,
  settings: Setting,
  document: Document,
  plus: Plus,
  edit: Edit,
  delete: Delete,
  lock: Lock,
  key: Key,
  search: Search,
}

export function getChromeActionIcon(name?: string): Component | null {
  return name ? iconMap[name] ?? null : null
}
