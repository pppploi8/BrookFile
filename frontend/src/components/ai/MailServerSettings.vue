<template>
  <div class="server-wrap">
    <div class="server-field">
      <label>{{ t('aiOpen.serverSender') }}</label>
      <el-input v-model="form.sender" class="field-input" placeholder="noreply@example.com" />
    </div>
    <div class="server-field">
      <label>{{ t('aiOpen.serverHost') }}</label>
      <div class="host-row">
        <el-input v-model="form.host" placeholder="smtp.example.com" />
        <el-input-number v-model="form.port" :min="1" :max="65535" controls-position="right" />
      </div>
    </div>
    <div class="server-field">
      <label>{{ t('aiOpen.serverSecurity') }}</label>
      <el-select v-model="form.security" class="field-input">
        <el-option label="STARTTLS" value="starttls" />
        <el-option label="SSL/TLS" value="ssl" />
        <el-option label="None" value="none" />
      </el-select>
    </div>
    <div class="server-field">
      <label>{{ t('aiOpen.serverCredential') }}</label>
      <div class="host-row">
        <el-input v-model="form.account" placeholder="noreply@example.com" />
        <el-input v-model="form.password" type="password" show-password />
      </div>
    </div>

    <div class="server-buttons">
      <el-button @click="testConnection">{{ t('aiOpen.serverTest') }}</el-button>
      <el-button type="primary" @click="save">{{ t('common.submit') }}</el-button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { getMailConfig, saveMailConfig, testMailConfig } from '@/api/ai'

const { t } = useI18n()
const form = reactive<{
  sender: string
  host: string
  port: number
  security: 'starttls' | 'ssl' | 'none'
  account: string
  password: string
}>({
  sender: '',
  host: '',
  port: 587,
  security: 'starttls',
  account: '',
  password: '',
})

onMounted(async () => {
  try {
    const data = await getMailConfig()
    form.sender = data.sender
    form.host = data.host
    form.port = data.port
    form.security = data.security
    form.account = data.account
    form.password = data.password
  } catch {}
})

async function testConnection(): Promise<void> {
  try {
    await testMailConfig({ ...form })
    ElMessage.success(t('aiOpen.serverTestOk'))
  } catch {}
}

async function save(): Promise<void> {
  try {
    await saveMailConfig({ ...form })
    ElMessage.success(t('common.submit'))
  } catch {}
}
</script>

<style scoped>
.server-wrap {
  display: flex;
  flex-direction: column;
  gap: 20px;
  width: 100%;
  max-width: 400px;
  margin: 0 auto;
}
.server-field {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
}
.server-field label {
  font-size: 13px;
  font-weight: 600;
}
.field-input {
  width: 100%;
}
.host-row {
  display: flex;
  gap: 8px;
  width: 100%;
}
.server-buttons {
  display: flex;
}
</style>
