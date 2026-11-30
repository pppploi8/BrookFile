<template>
  <div class="push-wrap">
    <div class="push-row push-static">
      <span>{{ t('aiOpen.pushInbox') }}</span>
      <span class="static-state">{{ t('aiOpen.pushAlwaysOn') }}</span>
    </div>

    <div class="push-section">
      <div class="section-label">{{ t('aiOpen.pushMail') }}</div>
      <div class="push-field">
        <label>{{ t('aiOpen.pushReceiver') }}</label>
        <el-input v-model="receiver" class="field-input" placeholder="admin@example.com" />
        <span class="mail-state" :class="mailConfigured ? 'ok' : 'warn'">
          {{ mailConfigured ? t('aiOpen.pushMailConfigured') : t('aiOpen.pushMailMissing') }}
        </span>
      </div>
      <div class="push-buttons">
        <el-button @click="testSend">{{ t('aiOpen.pushTest') }}</el-button>
        <el-button type="primary" @click="save">{{ t('common.submit') }}</el-button>
      </div>
    </div>

    <div class="push-section">
      <div class="section-label">{{ t('aiOpen.pushRecent') }}</div>
      <div v-for="(item, i) in history" :key="i" class="history-row">
        <span>{{ item.time }}</span>
        <span :class="item.ok ? 'ok' : 'denied'">{{ item.label }}</span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'

const { t } = useI18n()
const receiver = ref('admin@example.com')
const mailConfigured = ref(true)
const history = ref(
  Array.from({ length: 10 }, (_, i) => ({
    time: `2026-11-${String(29 - i).padStart(2, '0')} ${String(10 - (i % 8)).padStart(2, '0')}:32`,
    ok: i % 5 !== 2,
    label: i % 5 === 2 ? t('aiOpen.pushSentFailed') : t('aiOpen.pushSentSuccess'),
  })),
)

function testSend(): void {
  const label = mailConfigured.value ? t('aiOpen.pushSentSuccess') : t('aiOpen.pushSentFailed')
  history.value.unshift({ time: new Date().toLocaleString(), ok: mailConfigured.value, label })
  history.value = history.value.slice(0, 10)
  ElMessage.success(label)
}

function save(): void {
  ElMessage.success(t('common.submit'))
}
</script>

<style scoped>
.push-wrap {
  display: flex;
  flex-direction: column;
  gap: 16px;
  width: 100%;
  max-width: 400px;
  margin: 0 auto;
}
.push-static, .history-row {
  display: flex;
  align-items: center;
  gap: 12px;
  font-size: 13px;
}
.push-static {
  justify-content: space-between;
  padding: 12px 16px;
  background: var(--el-fill-color-light);
  border-radius: 8px;
}
.static-state {
  color: var(--el-text-color-secondary);
}
.push-section {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 16px;
}
.section-label {
  font-size: 14px;
  font-weight: 600;
  margin-bottom: 12px;
}
.push-field {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
}
.push-field label {
  font-size: 13px;
  font-weight: 600;
}
.field-input {
  width: 100%;
  max-width: 360px;
}
.mail-state {
  font-size: 12px;
}
.mail-state.ok, .ok { color: #10b981; }
.mail-state.warn, .denied { color: #ef4444; }
.push-buttons {
  display: flex;
  margin-top: 16px;
}
.history-row {
  justify-content: space-between;
  padding: 8px 0;
  border-bottom: 1px solid var(--el-border-color-lighter);
}
</style>
