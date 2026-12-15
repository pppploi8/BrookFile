const FAVICON_SIZE = 180
const FAVICON_PADDING = 12

export async function createFaviconBlob(file: File): Promise<Blob> {
  const objectUrl = URL.createObjectURL(file)
  const image = new Image()

  try {
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve()
      image.onerror = () => reject(new Error('IMAGE_LOAD_FAILED'))
      image.src = objectUrl
    })

    const width = image.naturalWidth || image.width
    const height = image.naturalHeight || image.height
    if (!width || !height) throw new Error('IMAGE_SIZE_INVALID')

    const canvas = document.createElement('canvas')
    canvas.width = FAVICON_SIZE
    canvas.height = FAVICON_SIZE
    const context = canvas.getContext('2d')
    if (!context) throw new Error('CANVAS_UNAVAILABLE')

    const available = FAVICON_SIZE - FAVICON_PADDING * 2
    const scale = Math.min(available / width, available / height)
    const drawWidth = Math.round(width * scale)
    const drawHeight = Math.round(height * scale)
    const x = (FAVICON_SIZE - drawWidth) / 2
    const y = (FAVICON_SIZE - drawHeight) / 2

    context.imageSmoothingEnabled = true
    context.imageSmoothingQuality = 'high'
    context.drawImage(image, x, y, drawWidth, drawHeight)

    const blob = await new Promise<Blob | null>((resolve) => {
      canvas.toBlob(resolve, 'image/png')
    })
    if (!blob) throw new Error('FAVICON_ENCODE_FAILED')
    return blob
  } finally {
    URL.revokeObjectURL(objectUrl)
  }
}
