import { defineStore } from 'pinia'
import { ref } from 'vue'
import {
  deleteLauncherBackground,
  deleteLauncherIcon,
  getLauncherBackground,
  getLauncherIcons,
  saveLauncherBackground,
  saveLauncherIcon,
  uploadLauncherBackground,
  uploadLauncherIcon,
} from '@/api/ai'

export const useDesktopStore = defineStore('desktop', () => {
  const backgroundImage = ref('')
  const backgroundImages = ref<string[]>([])
  const iconLibrary = ref<string[]>([])
  const iconOverrides = ref<Record<string, string>>({})
  let loadPromise: Promise<void> | null = null
  let iconsPromise: Promise<void> | null = null

  async function fetchBackground(clear: boolean): Promise<void> {
    if (loadPromise) return loadPromise
    if (clear) {
      backgroundImage.value = ''
      backgroundImages.value = []
    }
    loadPromise = getLauncherBackground()
      .then(state => {
        backgroundImage.value = state.image
        backgroundImages.value = state.images
      })
      .catch(() => {})
      .finally(() => {
        loadPromise = null
      })
    return loadPromise
  }

  async function loadBackground(): Promise<void> {
    return fetchBackground(true)
  }

  async function refreshBackground(): Promise<void> {
    return fetchBackground(false)
  }

  async function addBackground(image: string): Promise<void> {
    backgroundImages.value = await uploadLauncherBackground(image)
  }

  async function removeBackground(image: string): Promise<void> {
    const state = await deleteLauncherBackground(image)
    backgroundImage.value = state.image
    backgroundImages.value = state.images
  }

  async function selectBackground(image: string): Promise<void> {
    await saveLauncherBackground(image)
    backgroundImage.value = image
  }

  async function fetchIcons(clear: boolean): Promise<void> {
    if (iconsPromise) return iconsPromise
    if (clear) {
      iconLibrary.value = []
      iconOverrides.value = {}
    }
    iconsPromise = getLauncherIcons()
      .then(state => {
        iconLibrary.value = state.icons
        iconOverrides.value = state.overrides
      })
      .catch(() => {})
      .finally(() => {
        iconsPromise = null
      })
    return iconsPromise
  }

  async function loadIcons(): Promise<void> {
    return fetchIcons(true)
  }

  async function refreshIcons(): Promise<void> {
    return fetchIcons(false)
  }

  async function addIcon(icon: string): Promise<void> {
    iconLibrary.value = await uploadLauncherIcon(icon)
  }

  async function removeIcon(icon: string): Promise<void> {
    const state = await deleteLauncherIcon(icon)
    iconLibrary.value = state.icons
    iconOverrides.value = state.overrides
  }

  async function selectIcon(appKey: string, icon: string): Promise<void> {
    await saveLauncherIcon(appKey, icon)
    const next = { ...iconOverrides.value }
    if (icon) next[appKey] = icon
    else delete next[appKey]
    iconOverrides.value = next
  }

  function iconFor(appKey: string): string {
    return iconOverrides.value[appKey] || ''
  }

  return {
    backgroundImage,
    backgroundImages,
    iconLibrary,
    iconOverrides,
    loadBackground,
    refreshBackground,
    addBackground,
    removeBackground,
    selectBackground,
    loadIcons,
    refreshIcons,
    addIcon,
    removeIcon,
    selectIcon,
    iconFor,
  }
})