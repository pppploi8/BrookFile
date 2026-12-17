import { createApp } from 'vue'
import ElementPlus from 'element-plus'
import 'element-plus/dist/index.css'
import 'element-plus/theme-chalk/dark/css-vars.css'
import * as ElementPlusIconsVue from '@element-plus/icons-vue'

import App from './App.vue'
import router from './router'
import pinia from './stores'
import i18n from './i18n'
import './style.css'
import './theme-ink.css'
import { isNotLoggedInError } from './api/system'

document.title = 'Loading'

// 会话失效时封装层会抛出 NotLoggedInError 以中断调用链——提示与跳转已在封装层完成，
// 这里只避免它冒成未捕获异常。其余未捕获错误照常输出，便于排查。
window.addEventListener('unhandledrejection', (event) => {
  if (isNotLoggedInError(event.reason)) {
    event.preventDefault()
  }
})

const app = createApp(App)

for (const [key, component] of Object.entries(ElementPlusIconsVue)) {
  app.component(key, component)
}

app.use(ElementPlus)
app.use(router)
app.use(pinia)
app.use(i18n)

app.mount('#app')

if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('/sw.js').catch((error) => {
      console.warn('Service worker registration failed', error)
    })
  })
}

if (import.meta.env.DEV) {
  fetch('/vue-agent.js').then(r => r.ok ? r.text() : null).then(code => {
    if (code) {
      const s = document.createElement('script')
      s.textContent = code
      document.head.appendChild(s)
    }
  })
}
