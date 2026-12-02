<template>
  <div class="doc-page">
    <div class="doc-card">
      <h2>{{ t('aiOpen.skillDocTitle') }}</h2>

      <section class="doc-section">
        <h3>{{ t('aiOpen.skillDocPurpose') }}</h3>
        <p>{{ t('aiOpen.skillDocPurposeText') }}</p>
      </section>

      <section class="doc-section">
        <h3>{{ t('aiOpen.skillDocFeatures') }}</h3>
        <ul>
          <li>{{ t('aiOpen.skillDocFeature1') }}</li>
          <li>{{ t('aiOpen.skillDocFeature2') }}</li>
          <li>{{ t('aiOpen.skillDocFeature3') }}</li>
          <li>{{ t('aiOpen.skillDocFeature4') }}</li>
        </ul>
      </section>

      <section class="doc-section">
        <h3>{{ t('aiOpen.skillDocDeps') }}</h3>
        <p>{{ t('aiOpen.skillDocDepsText') }}</p>
      </section>

      <section class="doc-section">
        <h3>{{ t('aiOpen.skillDocFiles') }}</h3>
        <div class="file-row">
          <span>cli.py — {{ t('aiOpen.skillDocScript') }}</span>
          <el-button size="small" @click="download('cli.py', 'cli')">{{ t('aiOpen.skillDocDownload') }}</el-button>
        </div>
        <div class="file-row">
          <span>SKILL.md — {{ t('aiOpen.skillDocSkillMd') }}</span>
          <el-button size="small" @click="download('SKILL.md', 'skill')">{{ t('aiOpen.skillDocDownload') }}</el-button>
        </div>
      </section>

      <section class="doc-section">
        <h3>{{ t('aiOpen.skillDocSteps') }}</h3>
        <ol>
          <li>{{ t('aiOpen.skillDocStep1') }}</li>
          <li>{{ t('aiOpen.skillDocStep2') }}</li>
          <li>{{ t('aiOpen.skillDocStep3') }}</li>
        </ol>
      </section>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { fetchDoc } from '@/api/ai'

const { t } = useI18n()

async function download(name: string, kind: 'install' | 'skill' | 'cli'): Promise<void> {
  try {
    const content = await fetchDoc(kind)
    const data = new TextEncoder().encode(content)
    const url = URL.createObjectURL(new Blob([data], { type: 'text/plain;charset=utf-8' }))
    const a = document.createElement('a')
    a.href = url
    a.download = name
    a.click()
    URL.revokeObjectURL(url)
  } catch {}
}
</script>

<style scoped>
.doc-page {
  min-height: 100vh;
  padding: 32px 16px;
  box-sizing: border-box;
  background: var(--el-bg-color-page);
}
.doc-card {
  max-width: 760px;
  margin: 0 auto;
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 28px;
  box-sizing: border-box;
}
h2 {
  font-size: 20px;
  margin: 0 0 20px;
}
.doc-section {
  border-top: 1px solid var(--el-border-color-lighter);
  padding-top: 16px;
  margin-top: 16px;
}
h3 {
  font-size: 15px;
  margin: 0 0 10px;
}
p, li {
  font-size: 13px;
  line-height: 1.9;
  color: var(--el-text-color-regular);
}
ul, ol {
  margin: 0;
  padding-left: 22px;
}
.file-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 8px 0;
  font-size: 13px;
}
</style>
