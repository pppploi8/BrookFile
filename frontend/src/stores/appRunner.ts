import { defineStore } from 'pinia'
import { ref } from 'vue'

export interface RunnerAction {
  id: string
  label: string
  icon?: string
}

export const useAppRunnerStore = defineStore('appRunner', () => {
  const title = ref('')
  const actions = ref<RunnerAction[]>([])
  const fullscreenAppId = ref<string | null>(null)
  const titleVisible = ref(true)
  let closeHandler: (() => void) | null = null
  let refreshHandler: (() => void) | null = null
  let actionHandler: ((id: string) => void) | null = null

  function activate(handlers: {
    close: () => void
    refresh: () => void
    action: (id: string) => void
  }) {
    closeHandler = handlers.close
    refreshHandler = handlers.refresh
    actionHandler = handlers.action
  }

  function deactivate() {
    title.value = ''
    actions.value = []
    titleVisible.value = true
    closeHandler = null
    refreshHandler = null
    actionHandler = null
  }

  function setTitle(value: string) {
    title.value = value
  }

  function setTitleVisible(value: boolean) {
    titleVisible.value = value !== false
  }

  function setActions(value: RunnerAction[]) {
    actions.value = value
  }

  function close() {
    closeHandler?.()
  }

  function refresh() {
    refreshHandler?.()
  }

  function runAction(id: string) {
    actionHandler?.(id)
  }

  function openFullscreen(id: string) {
    fullscreenAppId.value = id
  }

  function closeFullscreen() {
    fullscreenAppId.value = null
  }

  return { title, actions, fullscreenAppId, titleVisible, activate, deactivate, setTitle, setTitleVisible, setActions, close, refresh, runAction, openFullscreen, closeFullscreen }
})
