import { ref } from 'vue'
import type { Ref } from 'vue'

/**
 * Markdown 预览里的图片点击放大。
 *
 * 预览内容是 `v-html` 渲染的字符串，没法给每个 `img` 挂事件，所以在预览容器上做事件委托：
 * 调用方把 `onImageClick` 绑到 `.preview-container` 上即可。
 * 取的是同容器内的全部图片，所以一条笔记里有多张截图时可以在查看器里左右切换。
 */
export function useImageViewer(): {
  viewerOpen: Ref<boolean>
  viewerUrls: Ref<string[]>
  viewerIndex: Ref<number>
  onImageClick: (e: MouseEvent) => boolean
  openViewer: (urls: string[], index?: number) => void
  closeViewer: () => void
} {
  const viewerOpen = ref(false)
  const viewerUrls = ref<string[]>([])
  const viewerIndex = ref(0)

  function openViewer(urls: string[], index = 0): void {
    if (!urls.length) return
    viewerUrls.value = urls
    viewerIndex.value = Math.min(Math.max(0, index), urls.length - 1)
    viewerOpen.value = true
  }

  function onImageClick(e: MouseEvent): boolean {
    if (!(e.target instanceof Element)) return false
    const img = e.target.closest('img')
    if (!(img instanceof HTMLImageElement)) return false
    // 图片可能被链接包着（`[![alt](img)](url)`），拦掉跳转，直接放大更符合预期
    e.preventDefault()
    const root = e.currentTarget instanceof Element ? e.currentTarget : img.parentElement
    const imgs = root ? Array.from(root.querySelectorAll('img')) : [img]
    const urls: string[] = []
    let index = 0
    for (const item of imgs) {
      const url = item.currentSrc || item.src
      if (!url) continue
      if (item === img) index = urls.length
      urls.push(url)
    }
    openViewer(urls, index)
    return true
  }

  function closeViewer(): void {
    viewerOpen.value = false
  }

  return { viewerOpen, viewerUrls, viewerIndex, onImageClick, openViewer, closeViewer }
}
