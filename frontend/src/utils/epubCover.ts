import type { BookSource } from '@/reader/source'
import { RangeReader } from '@/reader/rangeReader'
import { LazyZip } from '@/reader/lazyZip'

interface ManifestItem {
  id: string
  href: string
  mediaType: string
  properties: string
}

function decodeText(bytes: Uint8Array): string {
  return new TextDecoder('utf-8').decode(bytes)
}

function dirOf(path: string): string {
  const index = path.lastIndexOf('/')
  return index < 0 ? '' : path.slice(0, index + 1)
}

function resolvePath(baseFile: string, href: string): string {
  const clean = (href.split('#')[0] || '').split('?')[0] || ''
  if (!clean) return ''
  if (clean.startsWith('/')) return clean.replace(/^\/+/, '')
  const raw = dirOf(baseFile) + clean
  const parts: string[] = []
  for (const part of raw.replace(/\\/g, '/').split('/')) {
    if (!part || part === '.') continue
    if (part === '..') parts.pop()
    else parts.push(part)
  }
  return parts.join('/')
}

function parseXml(text: string, mime: DOMParserSupportedType = 'application/xml'): Document {
  const doc = new DOMParser().parseFromString(text, mime)
  if (doc.getElementsByTagName('parsererror').length) {
    const fallback = new DOMParser().parseFromString(text, 'text/html')
    if (fallback.getElementsByTagName('parsererror').length) throw new Error('EPUB_XML_INVALID')
    return fallback
  }
  return doc
}

function coverMime(name: string): string {
  const lower = name.toLowerCase()
  if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg'
  if (lower.endsWith('.png')) return 'image/png'
  if (lower.endsWith('.webp')) return 'image/webp'
  if (lower.endsWith('.gif')) return 'image/gif'
  if (lower.endsWith('.svg')) return 'image/svg+xml'
  return ''
}

function findManifestItem(items: ManifestItem[], hrefOrId: string, opfPath: string): ManifestItem | null {
  const target = String(hrefOrId || '').trim()
  if (!target) return null
  const byId = items.find(i => i.id === target)
  if (byId) return byId
  const resolved = resolvePath(opfPath, target)
  return items.find(i => i.href === target || resolvePath(opfPath, i.href) === resolved) || null
}

function findCoverItem(opf: Document, opfPath: string, items: ManifestItem[]): { item?: ManifestItem; guideCover?: string } {
  const coverImage = items.find(i => i.properties.split(/\s+/).includes('cover-image'))
  if (coverImage) return { item: coverImage }

  const meta = Array.from(opf.getElementsByTagName('meta')).find(m => m.getAttribute('name') === 'cover')
  if (meta) {
    const item = findManifestItem(items, meta.getAttribute('content') || '', opfPath)
    if (item && item.mediaType.startsWith('image/')) return { item }
    if (item) return { guideCover: item.href }
  }

  const guideRef = Array.from(opf.getElementsByTagName('reference')).find(r => (r.getAttribute('type') || '').toLowerCase() === 'cover')
  if (guideRef) {
    const href = guideRef.getAttribute('href') || ''
    const item = findManifestItem(items, href, opfPath)
    if (item && item.mediaType.startsWith('image/')) return { item }
    if (item) return { guideCover: item.href }
    if (coverMime(href)) return { guideCover: href }
  }

  const fallback = items.find(i => i.mediaType.startsWith('image/') && /cover/i.test(i.id + ' ' + i.href))
  return fallback ? { item: fallback } : {}
}

async function readGuideImage(zip: LazyZip, opfPath: string, guideHref: string): Promise<{ bytes: Uint8Array; mime: string } | null> {
  const guidePath = resolvePath(opfPath, guideHref)
  const guideMime = coverMime(guidePath)
  if (guideMime) return { bytes: await zip.readEntry(guidePath), mime: guideMime }
  if (!/\.(x?html?|htm)$/i.test(guidePath)) return null
  const html = decodeText(await zip.readEntry(guidePath))
  const doc = parseXml(html, 'text/html')
  const img = doc.querySelector('img') || doc.querySelector('image')
  const src = img?.getAttribute('src') || img?.getAttribute('xlink:href') || img?.getAttribute('href') || ''
  if (!src) return null
  const imagePath = resolvePath(guidePath, src)
  return { bytes: await zip.readEntry(imagePath), mime: coverMime(imagePath) || 'image/jpeg' }
}

async function extractCoverBytes(source: BookSource): Promise<{ bytes: Uint8Array; mime: string } | null> {
  const reader = new RangeReader(source, 16)
  const zip = new LazyZip(reader)
  try {
    await zip.init()
    const containerBytes = await zip.readEntry('META-INF/container.xml')
    const container = parseXml(decodeText(containerBytes))
    const rootfile = container.getElementsByTagName('rootfile')[0]
    const opfPath = rootfile?.getAttribute('full-path')
    if (!opfPath) return null
    const opf = parseXml(decodeText(await zip.readEntry(opfPath)))
    const items: ManifestItem[] = Array.from(opf.getElementsByTagName('item')).map(el => ({
      id: el.getAttribute('id') || '',
      href: el.getAttribute('href') || '',
      mediaType: el.getAttribute('media-type') || '',
      properties: el.getAttribute('properties') || '',
    })).filter(item => item.href)
    const found = findCoverItem(opf, opfPath, items)
    let entryPath = ''
    if (found.item) entryPath = resolvePath(opfPath, found.item.href)
    if (!entryPath && found.guideCover) {
      return await readGuideImage(zip, opfPath, found.guideCover)
    }
    if (!entryPath) return null
    const bytes = await zip.readEntry(entryPath)
    const mime = coverMime(entryPath) || found.item?.mediaType || 'image/jpeg'
    return { bytes, mime }
  } finally {
    zip.destroy()
  }
}

async function normalizeCoverBlob(bytes: Uint8Array, mime: string): Promise<Blob> {
  const copy = new Uint8Array(bytes.byteLength)
  copy.set(bytes)
  const raw = new Blob([copy.buffer], { type: mime })
  const url = URL.createObjectURL(raw)
  try {
    const img = new Image()
    img.src = url
    await img.decode()
    const maxW = 600
    const maxH = 900
    const scale = Math.min(1, maxW / Math.max(1, img.naturalWidth), maxH / Math.max(1, img.naturalHeight))
    const w = Math.max(1, Math.round(img.naturalWidth * scale))
    const h = Math.max(1, Math.round(img.naturalHeight * scale))
    const canvas = document.createElement('canvas')
    canvas.width = w
    canvas.height = h
    const ctx = canvas.getContext('2d')
    if (!ctx) throw new Error('COVER_CANVAS_UNAVAILABLE')
    ctx.fillStyle = '#ffffff'
    ctx.fillRect(0, 0, w, h)
    ctx.drawImage(img, 0, 0, w, h)
    const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/jpeg', 0.84))
    if (!blob) throw new Error('COVER_ENCODE_FAILED')
    return blob
  } finally {
    URL.revokeObjectURL(url)
  }
}

export async function renderEpubCover(source: BookSource): Promise<Blob | null> {
  const cover = await extractCoverBytes(source)
  if (!cover || !cover.bytes.byteLength) return null
  return normalizeCoverBlob(cover.bytes, cover.mime)
}