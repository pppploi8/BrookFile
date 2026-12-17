<template>
  <div class="profile-container">
    <div class="profile-card">
      <el-tabs v-model="activeTab" class="profile-tabs" style="height: 100%">
        <el-tab-pane :label="t('settings.title')" name="settings">
          <div class="tab-content">
            <div class="basic-info-wrapper">

              <div class="form-section">
                <div class="form-item">
                  <label class="form-label">{{ t('settings.systemLogo') }}</label>
                  <div class="avatar-section">
                    <div class="logo-preview">
                      <BrandLogo :src="logoUrl" :size="56" />
                    </div>
                    <div class="avatar-buttons">
                      <input
                        ref="logoInputRef"
                        type="file"
                        accept="image/jpeg,image/png,image/gif,image/webp,image/svg+xml"
                        style="display: none"
                        @change="handleLogoSelect"
                      />
                      <el-button type="primary" plain @click="triggerLogoUpload">
                        {{ logoUrl ? t('settings.changeLogo') : t('settings.uploadLogo') }}
                      </el-button>
                      <el-button type="danger" plain v-if="logoUrl" @click="handleDeleteLogo">
                        {{ t('settings.deleteLogo') }}
                      </el-button>
                    </div>
                  </div>
                </div>

                <div class="form-item">
                  <label class="form-label">{{ t('settings.systemName') }}</label>
                  <el-input v-model="form.system_name" class="form-input" />
                </div>

                <div class="form-item">
                  <label class="form-label">{{ t('settings.sessionTimeoutDays') }}</label>
                  <el-input-number v-model="form.session_timeout_days" :min="1" />
                </div>

                <div class="form-item">
                  <label class="form-label">{{ t('settings.maxLoginDevices') }}</label>
                  <el-input-number v-model="form.max_login_devices" :min="1" />
                </div>

                <div class="form-item">
                  <label class="form-label">{{ t('aiOpen.noticeRetentionDays') }}</label>
                  <el-input-number v-model="aiSettings.noticeRetentionDays" :min="1" />
                </div>

                <div class="form-item">
                  <label class="form-label">{{ t('aiOpen.activityRetentionDays') }}</label>
                  <el-input-number v-model="aiSettings.activityRetentionDays" :min="1" />
                </div>

                <div class="form-item">
                  <label class="form-label">{{ t('settings.fulltextSearch') }}</label>
                  <div class="switch-row">
                    <el-switch v-model="form.fulltext_search_enabled" />
                    <span class="switch-tip">{{ t('settings.fulltextSearchTip') }}</span>
                  </div>
                </div>
              </div>

              <div style="margin-top: 32px;">
                <el-button type="primary" @click="handleSave" :loading="saving">
                  {{ t('settings.save') }}
                </el-button>
              </div>

            </div>
          </div>
        </el-tab-pane>
        <el-tab-pane v-if="userStore.user?.is_admin" :label="t('aiOpen.mailServer')" name="mailServer">
          <div class="tab-content">
            <MailServerSettings />
          </div>
        </el-tab-pane>
        <el-tab-pane v-if="userStore.user?.is_admin" :label="t('settings.systemUpdate')" name="update">
          <div class="tab-content">
            <UpdateSettings />
          </div>
        </el-tab-pane>
      </el-tabs>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { useUserStore } from '@/stores/user'
import { aiSettings, getAiSettings, saveAiSettings } from '@/api/ai'
import BrandLogo from '@/components/BrandLogo.vue'
import MailServerSettings from '@/components/ai/MailServerSettings.vue'
import UpdateSettings from '@/components/UpdateSettings.vue'
import {
  getSystemSettings,
  updateSystemSettings,
  uploadSystemLogo,
  uploadSystemFavicon,
  deleteSystemLogo
} from '@/api/system'
import { createFaviconBlob } from '@/utils/favicon'

const { t } = useI18n()
const route = useRoute()
const userStore = useUserStore()
const activeTab = ref(
  route.query.tab === 'mailServer'
    ? 'mailServer'
    : route.query.tab === 'update'
      ? 'update'
      : 'settings'
)

const form = ref({
  system_name: '',
  session_timeout_days: 7,
  max_login_devices: 3,
  fulltext_search_enabled: true,
})
const logoUrl = ref<string | null>(null)
const saving = ref(false)
const logoInputRef = ref<HTMLInputElement>()

onMounted(async () => {
  logoUrl.value = userStore.systemLogoUrl
  try {
    const res = await getSystemSettings()
    if (res.success) {
      form.value.system_name = res.system_name
      form.value.session_timeout_days = res.session_timeout_days
      form.value.max_login_devices = res.max_login_devices
      form.value.fulltext_search_enabled = res.fulltext_search_enabled
    }
  } catch {}
  try {
    await getAiSettings()
  } catch {}
})

function triggerLogoUpload() {
  logoInputRef.value?.click()
}

function refreshFavicon() {
  const link = document.querySelector<HTMLLinkElement>('link[data-system-favicon]')
  if (link) link.href = `/api/system/favicon?v=${Date.now()}`
}

async function handleLogoSelect(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  input.value = ''

  let favicon: Blob | null = null
  try {
    favicon = await createFaviconBlob(file)
  } catch (error) {
    console.error('favicon generate failed', error)
  }

  try {
    const res = await uploadSystemLogo(file)
    if (res.success) {
      if (favicon) {
        try {
          await uploadSystemFavicon(favicon)
        } catch (error) {
          console.error('favicon upload failed', error)
          ElMessage.warning(t('settings.faviconGenerateFailed'))
        }
      } else {
        ElMessage.warning(t('settings.faviconGenerateFailed'))
      }
      ElMessage.success(t('settings.logoUploadSuccess'))
      await userStore.loadSystemLogo()
      logoUrl.value = userStore.systemLogoUrl
      refreshFavicon()
    }
  } catch {}
}

async function handleDeleteLogo() {
  try {
    const res = await deleteSystemLogo()
    if (res.success) {
      ElMessage.success(t('settings.logoDeleteSuccess'))
      userStore.systemLogoUrl = null
      logoUrl.value = null
      refreshFavicon()
    }
  } catch {}
}

async function handleSave() {
  saving.value = true
  try {
    await updateSystemSettings(form.value)
    await saveAiSettings()
    userStore.systemName = form.value.system_name
    document.title = form.value.system_name
    ElMessage.success(t('settings.saveSuccess'))
  } catch {} finally {
    saving.value = false
  }
}
</script>

<style scoped>
.profile-container {
  flex: 1;
  min-width: 0;
  padding: 24px;
  height: 100%;
  overflow: hidden;
  box-sizing: border-box;
}

.profile-card {
  background: var(--el-bg-color-page);
  border-radius: 16px;
  padding: 24px;
  max-width: 900px;
  margin: 0 auto;
  height: 100%;
  display: flex;
  flex-direction: column;
  box-sizing: border-box;
  overflow: hidden;
}

.profile-card :deep(.el-tabs) {
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
}

.profile-card :deep(.el-tabs__header) {
  flex-shrink: 0;
  margin-bottom: 0;
}

.profile-card :deep(.el-tabs__content) {
  flex: 1;
  overflow: hidden;
  padding: 16px 0 0 0;
}

.profile-card :deep(.el-tab-pane) {
  height: 100%;
  overflow: hidden;
}

.tab-content {
  padding: 0 4px;
  height: 100%;
  overflow-y: auto;
  box-sizing: border-box;
}

.basic-info-wrapper {
  width: 100%;
  max-width: 400px;
  margin: 0 auto;
}

.form-section {
  display: flex;
  flex-direction: column;
  gap: 32px;
}

.form-item {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.form-label {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.form-input {
  width: 100%;
}

.restart-hint {
  font-size: 12px;
  color: var(--el-text-color-secondary);
  font-weight: normal;
  margin-left: 8px;
}

.avatar-section {
  display: flex;
  align-items: center;
  gap: 24px;
  flex-wrap: wrap;
}

.avatar-buttons {
  display: flex;
  flex-wrap: wrap;
}

.logo-preview {
  width: 64px;
  height: 64px;
  border-radius: 12px;
  overflow: hidden;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  background: var(--el-fill-color-blank);
  border: 1px solid var(--el-border-color-lighter);
  box-sizing: border-box;
}

.switch-row {
  display: flex;
  align-items: center;
  gap: 12px;
}

.switch-tip {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

@media (max-width: 640px) {
  .profile-container {
    padding: 10px;
  }

  .profile-card {
    padding: 12px 10px;
    border-radius: 12px;
  }

  .profile-card :deep(.el-tabs__content) {
    padding-top: 12px;
  }

  .tab-content {
    padding: 0;
  }
}
</style>
