import { createRouter, createWebHistory } from 'vue-router'
import type { RouteRecordRaw } from 'vue-router'
import { useUserStore } from '@/stores/user'
import { builtinTabByPath, useAppTabsStore } from '@/stores/appTabs'
import { isMobileClient } from '@/utils/viewport'
import { navState } from '@/utils/navState'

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
    component: () => {
      if (isMobileClient()) return import('@/views/home/HomeMobile.vue')
      return import('@/views/home/HomeDesktop.vue')
    },
    meta: { requiresAuth: true },
    redirect: '/home',
    children: [
      {
        path: 'home',
        name: 'HomeLauncher',
        component: () => import('@/views/Launcher.vue'),
      },
      {
        path: 'files',
        name: 'Files',
        component: () => import('@/views/categories/Files.vue'),
      },
      {
        path: 'apps',
        name: 'AppWorkspace',
        component: () => import('@/views/ai/AppWorkspace.vue'),
      },
      {
        path: 'apps/manage',
        name: 'Apps',
        component: () => import('@/views/ai/AiApps.vue'),
      },
      {
        path: 'apps/admin',
        name: 'AppsAdmin',
        component: () => import('@/views/ai/AiAppsAdmin.vue'),
      },
      {
        path: 'apps/:id/full',
        name: 'AppRunnerFullscreen',
        component: () => import('@/views/ai/AiAppRunner.vue'),
        props: { fullscreen: true },
      },
      {
        path: 'apps/:id',
        name: 'AppOpen',
        component: () => import('@/views/ai/AppOpen.vue'),
      },
      {
        path: 'ai/dev/:id',
        name: 'AiDevPreview',
        component: () => import('@/views/ai/AiDevPreview.vue'),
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
      {
        path: 'skins',
        name: 'SkinCenter',
        component: () => import('@/views/skins/SkinCenter.vue'),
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
    path: '/ai/dev-full/:id',
    name: 'AiDevPreviewFullscreen',
    component: () => import('@/views/ai/AiDevPreview.vue'),
    props: { fullscreen: true },
    meta: { requiresAuth: true },
  },
  {
    path: '/skins/preview/:id',
    name: 'SkinPreview',
    component: () => import('@/views/skins/SkinPreview.vue'),
    meta: { requiresAuth: true },
  },
  {
    path: '/skin-render/desktop',
    name: 'SkinRenderDesktop',
    component: () => import('@/views/home/HomeDesktop.vue'),
    meta: { requiresAuth: true, skinRender: true, skinHome: true },
    children: [
      {
        path: 'components',
        name: 'SkinRenderDesktopComponents',
        component: () => import('@/views/skins/SkinComponentShowcase.vue'),
        meta: { requiresAuth: true, skinRender: true, skinHome: false, skinPageTitle: 'skin.previewComponents' },
      },
      {
        path: 'settings',
        name: 'SkinRenderDesktopSettings',
        component: () => import('@/views/skins/SkinSettingsShowcase.vue'),
        meta: { requiresAuth: true, skinRender: true, skinHome: false, skinPageTitle: 'skin.previewSettings', skinContentFull: true },
      },
    ],
  },
  {
    path: '/skin-render/mobile',
    component: () => import('@/views/home/HomeMobile.vue'),
    meta: { requiresAuth: true, skinRender: true },
    children: [
      {
        path: 'home',
        name: 'SkinRenderMobileHome',
        component: () => import('@/views/Launcher.vue'),
        props: { platform: 'mobile' },
        meta: { requiresAuth: true, skinRender: true, skinHome: true },
      },
    ],
  },
  {
    path: '/ai/authorize',
    name: 'Authorize',
    component: () => import('@/views/ai/Authorize.vue'),
    meta: { requiresAuth: true },
  },
  { path: '/:pathMatch(.*)*', redirect: '/' },
]

const router = createRouter({
  history: createWebHistory(),
  routes,
})

router.beforeEach((to, from) => {
  if (to.fullPath !== from.fullPath) {
    navState.pending = true
    navState.target = to.fullPath
  }
})

router.afterEach(() => {
  navState.pending = false
  navState.target = ''
})

router.onError(() => {
  navState.pending = false
  navState.target = ''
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
    return { path: '/login', query: { redirect: to.fullPath }, replace: true }
  }

  if (to.meta.requiresNoLogin && userStore.loggedIn) {
    return { path: '/', replace: true }
  }
})

router.beforeEach((to) => {
  if (isMobileClient()) return
  const userStore = useUserStore()
  if (!userStore.loggedIn) return
  const builtin = builtinTabByPath(to.path)
  if (!builtin) return
  useAppTabsStore().openBuiltin(builtin.key, builtin.titleKey)
  return { path: '/apps' }
})

router.beforeEach((to, from) => {
  if (from.meta.skinRender && !to.meta.skinRender) return false
})

export default router
