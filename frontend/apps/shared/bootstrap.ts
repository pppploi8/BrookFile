import { createApp, type Component } from 'vue'
import type { Router } from 'vue-router'
import ElementPlus from 'element-plus'
import 'element-plus/dist/index.css'
import 'element-plus/theme-chalk/dark/css-vars.css'
import * as ElementPlusIconsVue from '@element-plus/icons-vue'

import '@/style.css'
import '@/theme-ink.css'
import pinia from '@/stores'
import i18n from '@/i18n'
import { useUserStore } from '@/stores/user'
import { useThemeStore } from '@/stores/theme'
import AppShell from './AppShell.vue'

function applyEnvironment(): void {
  const params = new URLSearchParams(window.location.search)
  const requestedLocale = params.get('locale')
  if (requestedLocale === 'zh' || requestedLocale === 'en') {
    i18n.global.locale.value = requestedLocale
    localStorage.setItem('locale', requestedLocale)
  }
  const themeStore = useThemeStore()
  const requestedTheme = params.get('theme')
  if (requestedTheme === 'light' || requestedTheme === 'dark' || requestedTheme === 'ink') {
    themeStore.setTheme(requestedTheme)
  } else {
    themeStore.initTheme()
  }
  const userStore = useUserStore()
  userStore.setLoggedIn(true, {
    id: 'app',
    username: 'app',
    nickname: 'app',
    role: 'user',
    recycle_bin_enabled: true,
  } as any)
}

export function mountApp(view: Component, options?: { router?: Router; title?: string }): void {
  const app = createApp(AppShell, { view })
  for (const [key, component] of Object.entries(ElementPlusIconsVue)) {
    app.component(key, component)
  }
  app.use(ElementPlus)
  app.use(pinia)
  app.use(i18n)
  if (options && options.router) app.use(options.router)
  applyEnvironment()
  const bf = (window as any).bf
  if (bf && bf.theme && bf.theme.onTheme) {
    bf.theme.onTheme((theme: string) => {
      if (theme === 'light' || theme === 'dark' || theme === 'ink') {
        useThemeStore().setTheme(theme)
      }
    })
  }
  if (bf && bf.chrome && options && options.title) {
    bf.chrome.setTitle(options.title)
  }
  app.mount('#app')
}
