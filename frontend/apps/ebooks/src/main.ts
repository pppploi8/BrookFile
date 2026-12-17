import { createRouter, createWebHashHistory } from 'vue-router'
import Ebooks from '@/views/categories/Ebooks.vue'
import Reader from '@/views/reader/Reader.vue'
import App from './App.vue'
import { mountApp } from '../../shared/bootstrap'
import { cleanupLegacyEbookCache } from '@/utils/ebookCache'

cleanupLegacyEbookCache()

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', redirect: '/ebooks' },
    { path: '/ebooks', component: Ebooks },
    { path: '/ebooks/read/:id', component: Reader },
  ],
})

mountApp(App, { router, title: '电子书' })
