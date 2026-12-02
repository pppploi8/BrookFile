<template>
  <el-config-provider :locale="elementLocale">
    <div class="bf-app-root">
      <component :is="view" />
    </div>
  </el-config-provider>
</template>

<script setup lang="ts">
import { computed, type Component } from 'vue'
import { ElConfigProvider } from 'element-plus'
import zhCn from 'element-plus/es/locale/lang/zh-cn'
import en from 'element-plus/es/locale/lang/en'
import { useI18n } from 'vue-i18n'

defineProps<{ view: Component }>()

const { locale } = useI18n()
const elementLocale = computed(() => (locale.value === 'zh' ? zhCn : en))
</script>

<style>
html,
body,
#app,
.bf-app-root {
  width: 100%;
  height: 100%;
  margin: 0;
}

.bf-app-root {
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
}

body {
  overflow: hidden;
}
</style>
