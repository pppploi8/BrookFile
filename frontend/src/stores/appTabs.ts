import { defineStore } from 'pinia'
import { computed, ref } from 'vue'

export type AppTabKind = 'app' | 'builtin'

export interface AppTab {
  appId: string
  title: string
  kind: AppTabKind
  builtinKey?: string
  titleKey?: string
}

export interface BuiltinTabDef {
  key: string
  path: string
  titleKey: string
}

export const BUILTIN_TABS: BuiltinTabDef[] = [
  { key: 'files', path: '/files', titleKey: 'home.categories.files' },
  { key: 'manage', path: '/apps/manage', titleKey: 'launcher.manageApps' },
  { key: 'settings', path: '/settings', titleKey: 'home.settings' },
  { key: 'recycle', path: '/recycle-bin', titleKey: 'home.categories.recycleBin' },
]

export function builtinTabByPath(path: string): BuiltinTabDef | undefined {
  return BUILTIN_TABS.find(item => path === item.path || path.startsWith(`${item.path}/`))
}

export const useAppTabsStore = defineStore('appTabs', () => {
  const tabs = ref<AppTab[]>([])
  const activeId = ref('')
  const activeTab = computed(() => tabs.value.find(tab => tab.appId === activeId.value) || null)

  function open(appId: string, title: string): void {
    const existing = tabs.value.find(tab => tab.appId === appId)
    if (existing) {
      if (title) existing.title = title
      activeId.value = appId
      return
    }
    tabs.value.push({ appId, title, kind: 'app' })
    activeId.value = appId
  }

  function openBuiltin(key: string, titleKey: string): void {
    const appId = `builtin:${key}`
    const existing = tabs.value.find(tab => tab.appId === appId)
    if (existing) {
      existing.titleKey = titleKey
      activeId.value = appId
      return
    }
    tabs.value.push({ appId, title: '', kind: 'builtin', builtinKey: key, titleKey })
    activeId.value = appId
  }

  function close(appId: string): void {
    const index = tabs.value.findIndex(tab => tab.appId === appId)
    if (index < 0) return
    tabs.value.splice(index, 1)
    if (activeId.value !== appId) return
    const next = tabs.value[index] || tabs.value[index - 1] || null
    activeId.value = next ? next.appId : ''
  }

  function activate(appId: string): void {
    if (tabs.value.some(tab => tab.appId === appId)) activeId.value = appId
  }

  function setTitle(appId: string, title: string): void {
    const tab = tabs.value.find(item => item.appId === appId)
    if (tab && tab.kind === 'app' && title) tab.title = title
  }

  function reset(): void {
    tabs.value = []
    activeId.value = ''
  }

  return { tabs, activeId, activeTab, open, openBuiltin, close, activate, setTitle, reset }
})