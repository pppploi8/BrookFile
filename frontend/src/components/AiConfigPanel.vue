<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from '@/utils/message'
import { Refresh, Loading } from '@element-plus/icons-vue'
import {
  detectAgent,
  getAgentStatus,
  refreshAgentModels,
  setAgentEnabled,
  type AgentStatus,
} from '@/api/system'

const { t } = useI18n()

const agent = ref<AgentStatus | null>(null)
const toggling = ref(false)
const refreshing = ref(false)
const detecting = ref(false)

/**
 * 拉状态：后端只读快照、不起子进程，所以打开就能立刻显示数据，
 * 不做整页 loading。
 */
async function load(): Promise<void> {
  try {
    const resp = await getAgentStatus()
    agent.value = resp.agent ?? null
  } catch {
    agent.value = null
  }
}

/** 重新读取安装状态（要起子进程） */
async function detect(silent = false): Promise<void> {
  if (detecting.value) return
  detecting.value = true
  try {
    const resp = await detectAgent()
    if (resp.agent) agent.value = resp.agent
    else if (!silent) ElMessage.error({ __key: 'ai.agentDetectFailed' })
  } catch {
    if (!silent) ElMessage.error({ __key: 'ai.agentDetectFailed' })
  } finally {
    detecting.value = false
  }
}

async function toggle(enabled: boolean): Promise<void> {
  if (toggling.value || !agent.value) return
  toggling.value = true
  try {
    await setAgentEnabled(enabled)
    agent.value.enabled = enabled
    ElMessage.success({ __key: 'ai.saveSuccess' })
  } catch {
    // 失败提示由请求层统一处理，这里回滚开关
    await load()
  } finally {
    toggling.value = false
  }
}

/** 重新更新模型列表：忽略缓存强制枚举，失败时保留原有清单 */
async function refreshModels(): Promise<void> {
  if (refreshing.value || !agent.value) return
  refreshing.value = true
  try {
    const resp = await refreshAgentModels()
    agent.value.models_cached_at = resp.cached_at
    agent.value.models_count = (resp.models ?? []).length
    ElMessage.success({ __key: 'ai.modelListRefreshed' })
  } catch {
    ElMessage.error({ __key: 'ai.modelListFailed' })
  } finally {
    refreshing.value = false
  }
}

function updatedAt(status: AgentStatus): string {
  if (!status.models_cached_at) return t('ai.modelListNeverFetched')
  const d = new Date(status.models_cached_at)
  const p = (n: number): string => String(n).padStart(2, '0')
  const at = `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`
  return t('ai.modelListUpdated', { at, count: status.models_count ?? 0 })
}

onMounted(async () => {
  await load()
  // 补一次探测的两种情况：从没探测过；或快照结论是「未安装」。
  // 后者也值得重探——快照没有过期时间，而「装没装 pi」恰恰是用户随手就能
  // 改变的：照旧信任它，用户装完 pi 回来会一直看到「未安装」且不会自愈。
  // 反过来快照说「已安装」时一律信任，页面打开不起子进程。
  if (agent.value && (!agent.value.detected || !agent.value.installed)) void detect(true)
})
</script>

<template>
  <div class="agent-config">
    <div class="agent-hint-row">
      <span class="agent-hint">{{ t('ai.agentHint') }}</span>
      <el-button
        text
        size="small"
        class="agent-refresh"
        :disabled="detecting"
        @click="detect()"
      >
        <el-icon :class="{ 'is-loading': detecting }">
          <Loading v-if="detecting" />
          <Refresh v-else />
        </el-icon>
        <span>{{ t('ai.agentStatusRefresh') }}</span>
      </el-button>
    </div>

    <div v-if="agent" class="agent-card" :class="{ disabled: !agent.installed }">
      <div class="agent-main">
        <div class="agent-name-row">
          <span class="agent-name">{{ agent.name }}</span>
          <span class="agent-program">{{ agent.program }}</span>
          <span v-if="detecting" class="agent-checking">
            <el-icon class="is-loading"><Loading /></el-icon>
            {{ t('ai.agentChecking') }}
          </span>
          <span v-else-if="!agent.detected" class="agent-unknown">{{ t('ai.agentStatusUnknown') }}</span>
          <span v-else-if="agent.installed" class="agent-version">v{{ agent.version || '?' }}</span>
          <span v-else class="agent-missing">{{ t('ai.agentNotInstalled') }}</span>
        </div>
        <div class="agent-model-row">
          <span class="agent-model-text">{{ updatedAt(agent) }}</span>
          <el-button
            text
            size="small"
            class="agent-refresh"
            :disabled="!agent.installed || refreshing || detecting"
            @click="refreshModels"
          >
            <el-icon :class="{ 'is-loading': refreshing }">
              <Loading v-if="refreshing" />
              <Refresh v-else />
            </el-icon>
            <span>{{ t('ai.modelListRefresh') }}</span>
          </el-button>
        </div>
      </div>
      <el-switch
        :model-value="agent.enabled"
        :disabled="!agent.installed || toggling || detecting"
        @update:model-value="(v: boolean | string | number) => toggle(!!v)"
      />
    </div>
  </div>
</template>

<style scoped>
.agent-config {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.agent-hint-row {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}
.agent-hint {
  flex: 1;
  min-width: 0;
  font-size: 12px;
  line-height: 1.6;
  color: var(--el-text-color-secondary);
}
.agent-card {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 14px 16px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
}
.agent-card.disabled {
  opacity: 0.6;
}
.agent-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.agent-name-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.agent-name {
  font-size: 14px;
  font-weight: 600;
}
.agent-program {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.agent-version {
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.agent-missing {
  font-size: 12px;
  color: var(--el-color-warning);
}
.agent-unknown,
.agent-checking {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--el-text-color-placeholder);
}
.agent-model-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.agent-model-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.agent-refresh {
  flex-shrink: 0;
  padding: 0;
  height: auto;
}
</style>
