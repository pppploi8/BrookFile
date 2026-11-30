import { createRouter, createWebHistory } from 'vue-router'
import type { RouteRecordRaw } from 'vue-router'
import { useUserStore } from '@/stores/user'

const routes: RouteRecordRaw[] = [
  {
    path: '/init',
    name: 'Init',
    component: () => import('@/views/Init.vue'),
    meta: { requiresNoInit: true },
  },
  {
    path: '/login',
    name: 'Login',
    component: () => import('@/views/Login.vue'),
    meta: { requiresInit: true, requiresNoLogin: true },
  },
  {
    path: '/',
    name: 'Home',
    component: () => import('@/views/Home.vue'),
    meta: { requiresAuth: true },
    redirect: '/files',
    children: [
      {
        path: 'files',
        name: 'Files',
        component: () => import('@/views/categories/Files.vue'),
      },
      {
        path: 'notes',
        name: 'Notes',
        component: () => import('@/views/categories/Notes.vue'),
      },
      {
        path: 'passwords',
        name: 'Passwords',
        component: () => import('@/views/categories/Passwords.vue'),
      },
      {
        path: 'ebooks',
        name: 'Ebooks',
        component: () => import('@/views/categories/Ebooks.vue'),
      },
      {
        path: 'ai-apps',
        name: 'AiApps',
        component: () => import('@/views/ai/AiApps.vue'),
      },
      {
        path: 'ai-apps/:id',
        name: 'AiAppRunnerEmbedded',
        component: () => import('@/views/ai/AiAppRunner.vue'),
      },
      {
        path: 'notifications',
        name: 'Notifications',
        component: () => import('@/views/ai/Notifications.vue'),
      },
      {
        path: 'ai/guide',
        name: 'AiGuide',
        component: () => import('@/views/ai/AiGuide.vue'),
      },
      {
        path: 'ai/connections',
        name: 'AiConnections',
        component: () => import('@/views/ai/AiConnections.vue'),
      },
      {
        path: 'ai/admin',
        name: 'AiAppsAdmin',
        component: () => import('@/views/ai/AiAppsAdmin.vue'),
      },
      {
        path: 'ai/manage',
        name: 'AiManage',
        component: () => import('@/views/ai/AiManage.vue'),
      },
      {
        path: 'recycle-bin',
        name: 'RecycleBin',
        component: () => import('@/views/categories/RecycleBin.vue'),
      },
      {
        path: 'shares',
        name: 'Shares',
        component: () => import('@/views/categories/Shares.vue'),
      },
      {
        path: 'account-management',
        name: 'AccountManagement',
        component: () => import('@/views/AccountManagement.vue'),
      },
      {
        path: 'profile',
        name: 'ProfileCenter',
        component: () => import('@/views/ProfileCenter.vue'),
      },
      {
        path: 'settings',
        name: 'Settings',
        component: () => import('@/views/Settings.vue'),
      },
    ],
  },
  {
    path: '/s/:code',
    name: 'SharePage',
    component: () => import('@/views/SharePage.vue'),
    meta: { public: true },
  },
  {
    path: '/ebooks/read/:id',
    name: 'EbookReader',
    component: () => import('@/views/reader/Reader.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/ai/app/:id',
    name: 'AiAppRunnerFullscreen',
    component: () => import('@/views/ai/AiAppRunner.vue'),
    props: { fullscreen: true },
    meta: { requiresAuth: true },
  },
  {
    path: '/ai/authorize',
    name: 'Authorize',
    component: () => import('@/views/ai/Authorize.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/ai/skill',
    name: 'SkillDoc',
    component: () => import('@/views/ai/SkillDoc.vue'),
  },
  { path: '/:pathMatch(.*)*', redirect: '/' },
]

const router = createRouter({
  history: createWebHistory(),
  routes,
})

router.beforeEach((to) => {
  const userStore = useUserStore()

  if (!userStore.systemInfoLoaded) {
    return
  }

  if (to.meta.requiresInit && !userStore.initialized) {
    return { path: '/init', replace: true }
  }

  if (to.meta.requiresNoInit && userStore.initialized) {
    return { path: '/', replace: true }
  }

  if (to.meta.requiresAuth && !userStore.loggedIn) {
    return { path: '/login', replace: true }
  }

  // 电子书模块按需显示：未设置存储目录（未启用）时禁止访问
  if (to.path.startsWith('/ebooks') && !userStore.user?.ebook_enabled) {
    return { path: '/', replace: true }
  }

  if (to.meta.requiresNoLogin && userStore.loggedIn) {
    return { path: '/', replace: true }
  }
})

export default router
