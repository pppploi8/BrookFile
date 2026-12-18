import { defineStore } from 'pinia'
import { computed, ref } from 'vue'

export type Theme = 'light' | 'dark' | 'ink'

const isTheme = (value: string | null): value is Theme => value === 'light' || value === 'dark' || value === 'ink'

const getInitialTheme = (): Theme => {
  const saved = localStorage.getItem('theme')
  return isTheme(saved) ? saved : 'dark'
}

const initialTheme = getInitialTheme()

const applyThemeToDom = (newTheme: Theme) => {
  const root = document.documentElement
  root.classList.toggle('dark', newTheme === 'dark')
  root.classList.toggle('ink', newTheme === 'ink')
  root.dataset.theme = newTheme
  root.style.colorScheme = newTheme === 'dark' ? 'dark' : 'light'
  updateThemeColor()
}

const updateThemeColor = () => {
  if (typeof document === 'undefined' || !document.head) return
  const primary = getComputedStyle(document.documentElement).getPropertyValue('--el-color-primary').trim()
  if (!primary) return
  let meta = document.head.querySelector<HTMLMetaElement>('meta[name="theme-color"]')
  if (!meta) {
    meta = document.createElement('meta')
    meta.name = 'theme-color'
    document.head.appendChild(meta)
  }
  meta.content = primary
}

if (typeof document !== 'undefined') {
  applyThemeToDom(initialTheme)
}

export const useThemeStore = defineStore('theme', () => {
  const theme = ref<Theme>(initialTheme)
  const isDark = computed(() => theme.value === 'dark')
  const isInk = computed(() => theme.value === 'ink')

  const applyTheme = (newTheme: Theme) => {
    applyThemeToDom(newTheme)
  }

  const previewTheme = (newTheme: Theme) => {
    if (!isTheme(newTheme)) return
    theme.value = newTheme
    applyThemeToDom(newTheme)
  }

  const setTheme = (newTheme: Theme) => {
    if (!isTheme(newTheme)) return
    theme.value = newTheme
    applyTheme(newTheme)
    localStorage.setItem('theme', newTheme)
  }

  const toggleTheme = () => {
    const order: Theme[] = ['light', 'dark', 'ink']
    const nextIndex = (order.indexOf(theme.value) + 1) % order.length
    setTheme(order[nextIndex] ?? 'dark')
  }

  const resetToLight = () => {
    theme.value = 'light'
    applyThemeToDom('light')
  }

  const initTheme = () => {
    const savedTheme = localStorage.getItem('theme')
    const targetTheme = isTheme(savedTheme) ? savedTheme : 'dark'
    theme.value = targetTheme
    applyThemeToDom(targetTheme)
  }

  return {
    theme,
    isDark,
    isInk,
    previewTheme,
    setTheme,
    toggleTheme,
    initTheme,
    resetToLight
  }
})
