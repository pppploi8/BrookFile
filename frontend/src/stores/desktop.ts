import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import {
  deleteLauncherBackground,
  deleteLauncherIcon,
  getLauncherBackground,
  getLauncherIcons,
  getLauncherSettings,
  saveLauncherBackground,
  saveLauncherIcon,
  saveLauncherSettings,
  uploadLauncherBackground,
  uploadLauncherIcon,
  type DesktopAppearance,
  type DesktopOpenMode,
} from '@/api/ai'

export const useDesktopStore = defineStore('desktop', () => {
  const backgroundImage = ref('')
  const backgroundImages = ref<string[]>([])
  const openMode = ref<DesktopOpenMode>('double')
  const savedAppearance = ref<DesktopAppearance>('windows')
  const previewAppearance = ref<DesktopAppearance | null>(null)
  const appearance = computed(() => previewAppearance.value ?? savedAppearance.value)
  const iconLibrary = ref<string[]>([])
  const iconOverrides = ref<Record<string, string>>({})
  let loadPromise: Promise<void> | null = null
  let settingsPromise: Promise<void> | null = null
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

  async function fetchSettings(clear: boolean): Promise<void> {
    if (settingsPromise) return settingsPromise
    if (clear) {
      openMode.value = 'double'
      savedAppearance.value = 'windows'
    }
    settingsPromise = getLauncherSettings()
      .then(state => {
        openMode.value = state.openMode
        savedAppearance.value = state.appearance
      })
      .catch(() => {})
      .finally(() => {
        settingsPromise = null
      })
    return settingsPromise
  }

  async function loadSettings(): Promise<void> {
    return fetchSettings(true)
  }

  async function refreshSettings(): Promise<void> {
    return fetchSettings(false)
  }

  async function saveDesktopSettings(nextOpenMode: DesktopOpenMode, nextAppearance: DesktopAppearance): Promise<void> {
    await saveLauncherSettings({ openMode: nextOpenMode, appearance: nextAppearance })
    openMode.value = nextOpenMode
    savedAppearance.value = nextAppearance
  }

  function setPreviewAppearance(nextAppearance: DesktopAppearance | null): void {
    previewAppearance.value = nextAppearance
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
    openMode,
    appearance,
    iconLibrary,
    iconOverrides,
    loadBackground,
    refreshBackground,
    addBackground,
    removeBackground,
    selectBackground,
    loadSettings,
    refreshSettings,
    saveDesktopSettings,
    setPreviewAppearance,
    loadIcons,
    refreshIcons,
    addIcon,
    removeIcon,
    selectIcon,
    iconFor,
  }
})