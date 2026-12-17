<template>
  <div class="login-page">
    <div class="login-card">
      <div class="login-header">
        <div class="logo">
          <BrandLogo :src="userStore.systemLogoUrl" :size="56" />
        </div>
        <h1>{{ userStore.systemName }}</h1>
      </div>
      
      <div class="login-body">
        <div class="form-title">{{ t('login.title') }}</div>
        
        <el-form ref="formRef" :model="form" :rules="rules" label-position="top" @submit.prevent="handleLogin">
          <el-form-item prop="username" :label="t('login.username')">
            <el-input 
              v-model="form.username" 
              :placeholder="t('login.usernamePlaceholder')"
              autocomplete="username"
            />
          </el-form-item>
          
          <el-form-item prop="password" :label="t('login.password')">
            <el-input 
              v-model="form.password" 
              type="password"
              :placeholder="t('login.passwordPlaceholder')"
              autocomplete="current-password"
            />
          </el-form-item>
          
          <el-form-item>
            <el-button type="primary" class="login-btn" :loading="loading" native-type="submit">
              {{ loading ? t('login.loading') : t('login.submit') }}
            </el-button>
          </el-form-item>
        </el-form>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, reactive } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ElMessage } from '@/utils/message'
import { type FormInstance, type FormRules } from 'element-plus'
import { login, getSystemInfo } from '@/api'
import BrandLogo from '@/components/BrandLogo.vue'
import { useUserStore } from '@/stores/user'
import { useAppTabsStore } from '@/stores/appTabs'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const userStore = useUserStore()

const formRef = ref<FormInstance>()
const loading = ref(false)

const form = reactive({
  username: '',
  password: '',
})

const rules = reactive<FormRules>({
  username: [
    { required: true, message: t('login.pleaseEnterUsername'), trigger: 'blur' },
  ],
  password: [
    { required: true, message: t('login.pleaseEnterPassword'), trigger: 'blur' },
  ],
})

const handleLogin = async () => {
  if (!formRef.value) return
  
  loading.value = true
  try {
    const valid = await formRef.value.validate()
    if (!valid) return
    
    await login({
      username: form.username,
      password: form.password,
    })
    const systemInfo = await getSystemInfo(true)
    userStore.setSystemInfo(systemInfo)
    useAppTabsStore().clear()
    ElMessage.success({ __key: 'login.success' })
    const redirect = typeof route.query.redirect === 'string' ? route.query.redirect : ''
    const target = redirect.startsWith('/') && !redirect.startsWith('//') ? redirect : '/'
    router.push(target)
  } catch {
  } finally {
    loading.value = false
  }
}
</script>

<style scoped>
.login-page {
  min-height: 100vh;
  min-height: 100dvh;
  display: flex;
  align-items: center;
  justify-content: center;
  background: linear-gradient(135deg, #e0f2fe 0%, #bae6fd 50%, #7dd3fc 100%);
  padding: 16px;
}

.login-card {
  width: 100%;
  max-width: 380px;
  background: #ffffff;
  border-radius: 16px;
  box-shadow: 0 25px 50px -12px rgba(0, 0, 0, 0.1);
  overflow: hidden;
}

.login-header {
  padding: 32px 24px 24px;
  text-align: center;
  background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 100%);
  color: #ffffff;
}

.logo {
  width: 64px;
  height: 64px;
  margin: 0 auto 12px;
  background: #ffffff;
  border-radius: 14px;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 6px 18px rgba(2, 132, 199, 0.22);
}

.login-header h1 {
  font-size: 22px;
  font-weight: 600;
}

.login-body {
  padding: 24px;
}

.form-title {
  font-size: 16px;
  color: #374151;
  margin-bottom: 20px;
  font-weight: 500;
}

.login-btn {
  width: 100%;
}

@media (min-width: 640px) {
  .login-page {
    padding: 0;
  }

  .login-header {
    padding: 32px 32px 24px;
  }

  .login-header h1 {
    font-size: 24px;
  }

  .login-body {
    padding: 32px;
  }

  .form-title {
    margin-bottom: 24px;
  }
}
</style>
