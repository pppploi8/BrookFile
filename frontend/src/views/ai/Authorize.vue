<template>
  <div class="auth-page">
    <div class="auth-card">
      <div class="auth-lead">{{ t('aiOpen.authorizeLead') }}</div>

      <div class="auth-field">
        <label>{{ t('aiOpen.authorizeName') }}</label>
        <el-input v-model="clientName" class="field-input" />
      </div>

      <div class="auth-field">
        <label>{{ t('aiOpen.authorizeValidity') }}</label>
        <el-select v-model="validity" class="field-input">
          <el-option :label="t('aiOpen.authorizePermanent')" :value="0" />
          <el-option :label="t('aiOpen.authorizeDays', { count: 7 })" :value="7" />
          <el-option :label="t('aiOpen.authorizeDays', { count: 30 })" :value="30" />
          <el-option :label="t('aiOpen.authorizeDays', { count: 90 })" :value="90" />
        </el-select>
      </div>

      <div class="auth-buttons">
        <el-button @click="reject">{{ t('aiOpen.authorizeReject') }}</el-button>
        <el-button type="primary" @click="approve">{{ t('aiOpen.authorizeAgree') }}</el-button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'

const { t } = useI18n()
const router = useRouter()
const clientName = ref('豆包工作')
/** 0 表示永久 */
const validity = ref(0)

function approve(): void {
  ElMessage.success(t('aiOpen.authorizeDone'))
  router.push('/ai/connections')
}

function reject(): void {
  router.push('/ai/guide')
}
</script>

<style scoped>
.auth-page {
  height: 100%;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  overflow-y: auto;
  padding: 24px;
  box-sizing: border-box;
}
.auth-card {
  width: 100%;
  max-width: 680px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 24px;
}
.auth-lead {
  font-size: 15px;
  font-weight: 600;
  margin-bottom: 24px;
}
.auth-field {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-bottom: 20px;
}
.auth-field label {
  font-size: 13px;
  font-weight: 600;
}
.field-input {
  max-width: 400px;
}
.auth-buttons {
  display: flex;
  justify-content: flex-end;
  margin-top: 16px;
}
</style>
