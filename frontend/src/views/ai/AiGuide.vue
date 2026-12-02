<template>
  <div class="guide-page" :class="{ embedded }">
    <div class="guide-lead">{{ t('aiOpen.guideLead') }}</div>

    <div class="guide-section">
      <div class="section-label">{{ t('aiOpen.guideSteps') }}</div>
      <ol class="step-list">
        <li>{{ t('aiOpen.guideStep1') }}</li>
        <li>{{ t('aiOpen.guideStep2') }}</li>
        <li>{{ t('aiOpen.guideStep3') }}</li>
      </ol>
    </div>

    <div class="guide-section">
      <div class="section-label">{{ t('aiOpen.installChoice') }}</div>
      <div class="install-grid">
        <div class="install-card">
          <div class="install-title">{{ t('aiOpen.installOnline') }}</div>
          <div class="install-desc">{{ t('aiOpen.installOnlineDesc') }}</div>
          <el-button type="primary" @click="copyInstall">{{ t('aiOpen.copyInstall') }}</el-button>
        </div>
        <div class="install-card">
          <div class="install-title">{{ t('aiOpen.installOffline') }}</div>
          <div class="install-desc">{{ t('aiOpen.installOfflineDesc') }}</div>
          <el-button @click="downloadPackage">{{ t('aiOpen.downloadPackage') }}</el-button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { fetchDoc } from '@/api/ai'

defineProps<{ embedded?: boolean }>()

const { t } = useI18n()

function docUrl(): string {
  return `${window.location.origin}/ai/skill`
}

async function copyInstall(): Promise<void> {
  const text = t('aiOpen.installCopyText', { url: docUrl() })
  try {
    await navigator.clipboard.writeText(text)
    ElMessage.success(t('aiOpen.copyInstall'))
  } catch {
    ElMessage.warning(t('aiOpen.copyInstall'))
  }
}

function download(name: string, data: Uint8Array<ArrayBuffer>, type: string): void {
  const url = URL.createObjectURL(new Blob([data], { type }))
  const a = document.createElement('a')
  a.href = url
  a.download = name
  a.click()
  URL.revokeObjectURL(url)
}

async function downloadPackage(): Promise<void> {
  try {
    const [installDoc, skillDoc, cliDoc] = await Promise.all([
      fetchDoc('install'),
      fetchDoc('skill'),
      fetchDoc('cli'),
    ])
    const files = [
      ['INSTALL.md', installDoc],
      ['SKILL.md', skillDoc],
      ['cli.py', cliDoc],
    ].map(([name, content]) => ({ name: String(name), content: String(content) }))
    download('brookfile-ai-skill.zip', zipFiles(files), 'application/zip')
  } catch {}
}

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff
  for (const byte of bytes) {
    crc ^= byte
    for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0)
  }
  return (crc ^ 0xffffffff) >>> 0
}

function zipFiles(files: { name: string; content: string }[]): Uint8Array<ArrayBuffer> {
  const encoder = new TextEncoder()
  const locals: Uint8Array<ArrayBuffer>[] = []
  const centrals: Uint8Array<ArrayBuffer>[] = []
  let offset = 0

  for (const file of files) {
    const nameBytes = encoder.encode(file.name)
    const fileBytes = encoder.encode(file.content)
    const crc = crc32(fileBytes)

    const local = new Uint8Array(30 + nameBytes.length + fileBytes.length)
    const lv = new DataView(local.buffer)
    lv.setUint32(0, 0x04034b50, true)
    lv.setUint16(4, 20, true)
    lv.setUint32(14, crc, true)
    lv.setUint32(18, fileBytes.length, true)
    lv.setUint32(22, fileBytes.length, true)
    lv.setUint16(26, nameBytes.length, true)
    local.set(nameBytes, 30)
    local.set(fileBytes, 30 + nameBytes.length)
    locals.push(local)

    const central = new Uint8Array(46 + nameBytes.length)
    const cv = new DataView(central.buffer)
    cv.setUint32(0, 0x02014b50, true)
    cv.setUint16(4, 20, true)
    cv.setUint16(6, 20, true)
    cv.setUint32(16, crc, true)
    cv.setUint32(20, fileBytes.length, true)
    cv.setUint32(24, fileBytes.length, true)
    cv.setUint16(28, nameBytes.length, true)
    cv.setUint32(42, offset, true)
    central.set(nameBytes, 46)
    centrals.push(central)

    offset += local.length
  }

  const centralSize = centrals.reduce((sum, c) => sum + c.length, 0)
  const end = new Uint8Array(22)
  const ev = new DataView(end.buffer)
  ev.setUint32(0, 0x06054b50, true)
  ev.setUint16(8, files.length, true)
  ev.setUint16(10, files.length, true)
  ev.setUint32(12, centralSize, true)
  ev.setUint32(16, offset, true)

  const total = offset + centralSize + end.length
  const out = new Uint8Array(total)
  let cursor = 0
  for (const part of [...locals, ...centrals, end]) {
    out.set(part, cursor)
    cursor += part.length
  }
  return out
}
</script>

<style scoped>
.guide-page {
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 20px;
  padding: 20px 24px;
  box-sizing: border-box;
  overflow-y: auto;
}
.guide-page.embedded {
  height: auto;
  padding: 0;
  overflow: visible;
}
.guide-lead {
  font-size: 14px;
  color: var(--el-text-color-regular);
}
.guide-section {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 16px;
}
.section-label {
  font-size: 14px;
  font-weight: 600;
  margin-bottom: 12px;
}
.step-list {
  margin: 0;
  padding-left: 20px;
  line-height: 2;
  font-size: 13px;
}
.install-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
  gap: 12px;
}
.install-card {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 10px;
  padding: 16px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 12px;
}
.install-title {
  font-size: 15px;
  font-weight: 600;
}
.install-desc {
  font-size: 13px;
  color: var(--el-text-color-regular);
  line-height: 1.7;
}
@media (max-width: 768px) {
  .guide-page {
    padding: 12px;
    gap: 14px;
  }
  .guide-page.embedded {
    padding: 0;
  }
  .install-grid {
    grid-template-columns: 1fr;
  }
  .install-card {
    padding: 14px;
  }
}
</style>
