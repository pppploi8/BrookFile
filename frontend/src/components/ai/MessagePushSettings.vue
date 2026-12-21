<template>
  <div class="push-wrap">
    <div v-if="pageLoading" class="loading-panel" aria-busy="true">
      <div class="loading-title">
        <el-icon class="is-loading"><Loading /></el-icon>
        {{ t('aiOpen.pushLoadingConfig') }}
      </div>
      <el-skeleton animated :rows="8" />
    </div>

    <template v-else>
      <div class="push-static">
        <div class="inbox-left">
          <span class="inbox-icon"><el-icon><Bell /></el-icon></span>
          <div>
            <div class="section-title">{{ t('aiOpen.pushCenter') }}</div>
            <div class="section-sub">{{ t('aiOpen.pushCenterDesc') }}</div>
          </div>
        </div>
        <span class="always-on">{{ t('aiOpen.pushAlwaysOn') }}</span>
      </div>

      <section class="channel-section">
        <div class="section-head">
          <div>
            <div class="section-title">{{ t('aiOpen.pushChannelTitle') }}</div>
            <div class="section-sub">{{ t('aiOpen.pushChannelDesc') }}</div>
          </div>
        </div>

        <div class="channel-options" role="radiogroup" :aria-label="t('aiOpen.pushChannelTitle')">
          <button
            v-for="opt in channelOptions"
            :key="opt.value"
            type="button"
            class="channel-option"
            :class="{ selected: viewChannel === opt.value }"
            role="radio"
            :aria-checked="viewChannel === opt.value"
            @click="viewChannel = opt.value"
          >
            <span class="channel-radio"><span class="channel-radio-dot"></span></span>
            <span class="channel-copy">
              <span class="channel-title-row">
                <span class="channel-name">{{ opt.label }}</span>
                <span
                  v-if="activeChannel === opt.value"
                  class="active-chip"
                  :class="activeChipClass(opt.value)"
                >
                  {{ activeChipText(opt.value) }}
                </span>
              </span>
              <span class="channel-desc">{{ opt.desc }}</span>
            </span>
          </button>
        </div>

        <div class="active-summary">
          <span class="summary-label">{{ t('aiOpen.pushCurrentActive') }}</span>
          <span class="summary-value" :class="activeSummaryClass">{{ activeChannelLabel }}</span>
          <span>{{ viewingHint }}</span>
        </div>
      </section>

      <section v-if="viewChannel === 'mail'" class="config-card">
        <div class="config-head">
          <span class="config-icon mail"><el-icon><Message /></el-icon></span>
          <div class="config-head-copy">
            <h3 class="config-title">{{ t('aiOpen.pushMail') }}</h3>
            <p class="config-desc">{{ t('aiOpen.pushMailIntro') }}</p>
          </div>
        </div>

        <div class="service-line">
          <span>{{ t('aiOpen.pushMailService') }}</span>
          <span class="service-pill" :class="mailServiceConfigured ? 'ok' : 'warn'">
            {{ mailServiceConfigured ? t('aiOpen.pushMailConfigured') : t('aiOpen.pushMailMissing') }}
          </span>
        </div>

        <div class="push-field">
          <label for="push-mail-address">{{ t('aiOpen.pushReceiver') }}</label>
          <el-input
            id="push-mail-address"
            v-model="mailAddress"
            class="field-input"
            placeholder="admin@example.com"
            clearable
            @keyup.enter="saveMail"
          />
        </div>

        <p v-if="!mailServiceConfigured" class="field-hint warning-text">{{ t('aiOpen.pushMailUnavailableHint') }}</p>
        <p class="field-hint">{{ t('aiOpen.pushMailHint') }}</p>

        <div class="config-actions">
          <el-button :loading="mailTesting" @click="testMail">{{ t('aiOpen.pushTest') }}</el-button>
          <el-button
            :type="activeChannel === 'mail' ? 'success' : 'primary'"
            :loading="mailSaving"
            style="margin-left: 0"
            @click="saveMail"
          >
            {{ t('aiOpen.pushSave') }}
          </el-button>
        </div>
      </section>

      <section v-else-if="viewChannel === 'qq'" class="config-card">
        <div class="config-head">
          <span class="config-icon qq"><el-icon><ChatDotRound /></el-icon></span>
          <div class="config-head-copy">
            <h3 class="config-title">
              {{ t('aiOpen.pushQqBot') }}
              <span v-if="qqHasSavedBinding && qqConnection === 'bound'" class="saved-chip">{{ t('aiOpen.pushQqSavedTag') }}</span>
            </h3>
            <p class="config-desc">{{ t('aiOpen.pushQqIntro') }}</p>
          </div>
        </div>

        <div class="form-grid">
          <div class="push-field">
            <label for="push-qq-appid">{{ t('aiOpen.pushQqAppId') }}</label>
            <el-input
              id="push-qq-appid"
              v-model="qqAppId"
              placeholder="102345678"
              autocomplete="off"
              @input="onQqCredentialEdited(false)"
            />
          </div>
          <div class="push-field">
            <label for="push-qq-secret">{{ t('aiOpen.pushQqAppSecret') }}</label>
            <el-input
              id="push-qq-secret"
              v-model="qqSecret"
              type="password"
              show-password
              autocomplete="new-password"
              :placeholder="qqSecretSaved ? t('aiOpen.pushQqSecretSavedPlaceholder') : t('aiOpen.pushQqAppSecretPlaceholder')"
              @input="onQqCredentialEdited(true)"
            />
          </div>
        </div>

        <div v-if="qqUnavailable" class="qq-alert error">
          <el-icon><WarningFilled /></el-icon>
          <div>
            <p>{{ t('aiOpen.pushQqUnavailable') }}</p>
          </div>
        </div>

        <div v-if="qqConnection === 'invalid'" class="qq-alert error">
          <el-icon><WarningFilled /></el-icon>
          <div>
            <strong>{{ t('aiOpen.pushQqInvalidTitle') }}</strong>
            <p>{{ t('aiOpen.pushQqInvalidDesc') }}</p>
          </div>
        </div>
        <div v-else-if="qqConnection === 'network'" class="qq-alert error">
          <el-icon><WarningFilled /></el-icon>
          <div>
            <strong>{{ t('aiOpen.pushQqInvalidTitle') }}</strong>
            <p>{{ t('aiOpen.pushQqNetworkDesc') }}</p>
          </div>
        </div>
        <div v-else-if="qqConnection === 'waiting'" class="qq-alert info">
          <el-icon><ChatDotRound /></el-icon>
          <div>
            <strong>{{ t('aiOpen.pushQqConnectedWaitingTitle') }}</strong>
            <p>{{ t('aiOpen.pushQqConnectedWaitingDesc') }}</p>
            <div class="waiting-line">
              <span class="pulse-dot"></span>
              {{ t('aiOpen.pushQqWaitingIndicator') }}
            </div>
          </div>
        </div>
        <div v-else-if="qqConnection === 'bound'" class="qq-alert success">
          <el-icon><CircleCheckFilled /></el-icon>
          <div>
            <strong>{{ t('aiOpen.pushQqBoundTitle') }}</strong>
            <p>{{ t('aiOpen.pushQqBoundDesc') }}</p>
          </div>
        </div>
        <div v-else-if="qqConnection === 'modified'" class="qq-alert warning">
          <el-icon><WarningFilled /></el-icon>
          <div>
            <p>{{ t('aiOpen.pushQqModified') }}</p>
          </div>
        </div>
        <div v-else-if="qqConnection === 'expired'" class="qq-alert warning">
          <el-icon><WarningFilled /></el-icon>
          <div>
            <p>{{ t('aiOpen.pushQqWaitingExpired') }}</p>
          </div>
        </div>
        <div v-else-if="qqConnection === 'rebind'" class="qq-alert warning">
          <el-icon><WarningFilled /></el-icon>
          <div>
            <strong>{{ t('aiOpen.pushQqRebindTitle') }}</strong>
            <p>{{ activeChannel === 'qq' ? t('aiOpen.pushQqRebindDescActive') : t('aiOpen.pushQqRebindDescInactive') }}</p>
          </div>
        </div>
        <p v-else-if="qqConnection === 'idle'" class="field-hint">{{ t('aiOpen.pushQqIdle') }}</p>

        <div class="check-list">
          <span class="check-item" :class="{ done: qqConnected }">
            <span class="check-dot"></span>{{ t('aiOpen.pushQqCheckConnected') }}
          </span>
          <span class="check-item" :class="{ done: Boolean(qqPushId) }">
            <span class="check-dot"></span>{{ t('aiOpen.pushQqCheckBound') }}
          </span>
          <span v-if="canSaveQq" class="check-ready">{{ t('aiOpen.pushQqReadyToSave') }}</span>
        </div>

        <div v-if="qqPushId" class="push-id-card">
          <div class="push-id-top">
            <div class="push-id-label-row">
              <span class="push-id-label">{{ t('aiOpen.pushQqPushId') }}</span>
              <span class="locked-chip">{{ t('aiOpen.pushQqLocked') }}</span>
            </div>
            <el-button size="small" :icon="CopyDocument" @click="copyPushId">{{ t('aiOpen.pushQqCopy') }}</el-button>
          </div>
          <div class="push-id-value">{{ qqPushId }}</div>
          <div class="push-id-bottom">
            <span>{{ t('aiOpen.pushQqIdHint') }}</span>
            <el-button link type="danger" @click="rebindQq">{{ t('aiOpen.pushQqRebind') }}</el-button>
          </div>
        </div>

        <div class="config-actions">
          <el-button :loading="qqTesting" @click="testQqConnection">{{ t('aiOpen.pushQqTestConnect') }}</el-button>
          <el-button
            v-if="qqPushId"
            :loading="qqSendingTest"
            style="margin-left: 0"
            @click="sendQqTest"
          >
            {{ qqSendingTest ? t('aiOpen.pushQqSendingTest') : t('aiOpen.pushQqSendTest') }}
          </el-button>
          <el-button
            :type="canSaveQq ? 'primary' : 'default'"
            :loading="qqSaving"
            style="margin-left: 0"
            @click="saveQq"
          >
            {{ t('aiOpen.pushSave') }}
          </el-button>
        </div>
      </section>

      <section v-else class="config-card off-card">
        <div class="config-head">
          <span class="config-icon off"><el-icon><Bell /></el-icon></span>
          <div class="config-head-copy">
            <h3 class="config-title">{{ t('aiOpen.pushOffTitle') }}</h3>
            <p class="config-desc">{{ t('aiOpen.pushOffDesc') }}</p>
          </div>
        </div>
        <div class="config-actions">
          <el-button :type="activeChannel === 'off' ? 'success' : 'primary'" :loading="offSaving" @click="saveOff">
            {{ t('aiOpen.pushSave') }}
          </el-button>
        </div>
      </section>

      <section class="recent-section">
        <div class="recent-head">
          <div>
            <div class="section-title">{{ t('aiOpen.pushRecent') }}</div>
            <div class="section-sub">{{ t('aiOpen.pushRecentHint') }}</div>
          </div>
          <span class="recent-count">{{ t('aiOpen.pushRecentCount', { count: history.length }) }}</span>
        </div>

        <div v-if="history.length === 0" class="empty-state">
          <span class="empty-icon"><el-icon><Message /></el-icon></span>
          <span class="empty-title">{{ t('aiOpen.pushEmptyRecent') }}</span>
          <span class="empty-desc">{{ t('aiOpen.pushEmptyRecentDesc') }}</span>
        </div>

        <div v-else class="history-list">
          <div v-for="item in history" :key="item.id" class="history-row">
            <span class="history-time">{{ item.time }}</span>
            <span class="history-channel">
              <span class="channel-dot" :class="item.channel"></span>
              {{ item.channel === 'mail' ? t('aiOpen.pushMail') : t('aiOpen.pushQqBot') }}
            </span>
            <span class="history-status" :class="item.status">
              <span class="status-dot"></span>
              {{ statusLabel(item.status) }}
            </span>
          </div>
        </div>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import {
  Bell,
  ChatDotRound,
  CircleCheckFilled,
  CopyDocument,
  Loading,
  Message,
  WarningFilled,
} from '@element-plus/icons-vue'
import {
  getPushHistory,
  getPushSettings,
  getQqPendingStatus,
  rebindQqPush,
  savePushMail,
  savePushOff,
  saveQqPush,
  sendQqTestMessage,
  testPushMail,
  testQqConnection as apiTestQqConnection,
  type PushHistoryItem,
  type PushHistoryStatus,
} from '@/api/ai'

type Channel = 'mail' | 'qq' | 'off'
type PushStatus = PushHistoryStatus
type QqState = 'idle' | 'testing' | 'waiting' | 'bound' | 'invalid' | 'network' | 'modified' | 'rebind' | 'expired'
type PushRecord = PushHistoryItem

const { t, te } = useI18n()

const pageLoading = ref(true)

const activeChannel = ref<Channel>('off')
const viewChannel = ref<Channel>('mail')

const mailAddress = ref('')
const mailServiceConfigured = ref(false)
const mailTesting = ref(false)
const mailSaving = ref(false)

const qqAppId = ref('')
const qqSecret = ref('')
const qqSecretSaved = ref(false)
const qqConnection = ref<QqState>('idle')
const qqPushId = ref('')
const qqPaused = ref(false)
const qqHasSavedBinding = ref(false)
const qqTesting = ref(false)
const qqSendingTest = ref(false)
const qqSaving = ref(false)
const offSaving = ref(false)

const history = ref<PushRecord[]>([])
const clientToken = createClientToken()
let pollTimer: number | undefined
let pollSeq = 0
const emailPattern = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

const channelOptions = computed(() => [
  { value: 'mail' as Channel, label: t('aiOpen.pushMail'), desc: t('aiOpen.pushChannelMailDesc') },
  { value: 'qq' as Channel, label: t('aiOpen.pushQqBot'), desc: t('aiOpen.pushChannelQqDesc') },
  { value: 'off' as Channel, label: t('aiOpen.pushChannelOff'), desc: t('aiOpen.pushChannelOffDesc') },
])

const activeChannelLabel = computed(() => {
  if (activeChannel.value === 'mail') return t('aiOpen.pushMail')
  if (activeChannel.value === 'qq') {
    return qqPaused.value
      ? `${t('aiOpen.pushQqBot')}（${t('aiOpen.pushStatusPaused')}）`
      : t('aiOpen.pushQqBot')
  }
  return t('aiOpen.pushChannelOff')
})

const activeSummaryClass = computed(() => {
  if (activeChannel.value === 'mail') return 'mail'
  if (activeChannel.value === 'qq') return qqPaused.value ? 'paused' : 'qq'
  return 'off'
})

const viewedChannelLabel = computed(() => channelOptions.value.find(opt => opt.value === viewChannel.value)?.label ?? '')

const viewingHint = computed(() => {
  const effectiveActive = activeChannel.value === 'qq' && qqPaused.value ? 'qq' : activeChannel.value
  if (effectiveActive === viewChannel.value) return t('aiOpen.pushViewingCurrent')
  return t('aiOpen.pushViewingOther', { channel: viewedChannelLabel.value })
})

const qqConnected = computed(() => qqConnection.value === 'waiting' || qqConnection.value === 'bound')
const canSaveQq = computed(() => qqConnection.value === 'bound' && Boolean(qqPushId.value))
const qqUnavailable = computed(() => {
  if (activeChannel.value !== 'qq' || qqPaused.value || qqConnection.value !== 'bound') return false
  const latestQq = history.value.find(item => item.channel === 'qq')
  return latestQq?.status === 'failed'
})

function activeChipClass(channel: Channel): string {
  if (channel === 'off') return 'neutral'
  if (channel === 'qq' && qqPaused.value) return 'paused'
  return ''
}

function activeChipText(channel: Channel): string {
  if (channel === 'off') return t('aiOpen.pushStatusCurrent')
  if (channel === 'qq' && qqPaused.value) return t('aiOpen.pushStatusPaused')
  return t('aiOpen.pushStatusEnabled')
}

function statusLabel(status: PushStatus): string {
  if (status === 'sending') return t('aiOpen.pushStatusSending')
  if (status === 'failed') return t('aiOpen.pushStatusFailed')
  return t('aiOpen.pushStatusSuccess')
}

function createClientToken(): string {
  const bytes = new Uint8Array(16)
  if (window.crypto?.getRandomValues) {
    window.crypto.getRandomValues(bytes)
  } else {
    for (let i = 0; i < bytes.length; i += 1) bytes[i] = Math.floor(Math.random() * 256)
  }
  return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('')
}

function failText(code: string | undefined, fallbackKey: string): string {
  if (code && te(`errors.${code}`)) return t(`errors.${code}`)
  return t(fallbackKey)
}

function stopPolling(): void {
  pollSeq += 1
  if (pollTimer !== undefined) {
    window.clearInterval(pollTimer)
    pollTimer = undefined
  }
}

function startPolling(): void {
  stopPolling()
  const seq = pollSeq
  pollTimer = window.setInterval(async () => {
    if (seq !== pollSeq || qqConnection.value !== 'waiting') return
    try {
      const status = await getQqPendingStatus(clientToken)
      if (seq !== pollSeq || qqConnection.value !== 'waiting') return
      if (status.state === 'bound' && status.pushId) {
        qqPushId.value = status.pushId
        qqConnection.value = 'bound'
        qqHasSavedBinding.value = false
        stopPolling()
      } else if (status.state === 'disconnected' || status.state === 'none') {
        qqConnection.value = 'expired'
        stopPolling()
      }
    } catch {
      // 短暂网络抖动时继续轮询，等下一次结果
    }
  }, 1200)
}

async function refreshHistory(): Promise<void> {
  try {
    history.value = await getPushHistory()
  } catch {
    // 保留当前列表，由统一请求层提示错误
  }
}

async function loadSettings(): Promise<void> {
  pageLoading.value = true
  stopPolling()
  try {
    const data = await getPushSettings()
    activeChannel.value = data.activeChannel
    mailAddress.value = data.mail.address
    mailServiceConfigured.value = data.mail.configured
    qqAppId.value = data.qq.appId
    qqSecret.value = ''
    qqSecretSaved.value = data.qq.hasSecret
    qqPushId.value = data.qq.bound ? data.qq.pushId : ''
    qqHasSavedBinding.value = data.qq.bound
    qqPaused.value = data.activeChannel === 'qq' && !data.qq.bound
    if (data.qq.bound) {
      qqConnection.value = 'bound'
    } else if (data.qq.hasCredentials || data.qq.paused) {
      qqConnection.value = 'rebind'
    } else {
      qqConnection.value = 'idle'
    }
    history.value = data.recent
    viewChannel.value = data.activeChannel === 'qq' ? 'qq' : 'mail'
  } catch {
    // 请求层已提示错误，保留安全的空状态
  } finally {
    pageLoading.value = false
  }
}

onMounted(() => {
  void loadSettings()
})

onBeforeUnmount(() => {
  stopPolling()
})

function onQqCredentialEdited(secretChanged: boolean): void {
  if (qqTesting.value) return
  if (secretChanged) qqSecretSaved.value = false
  if (qqConnection.value === 'idle' || qqConnection.value === 'testing') return
  stopPolling()
  qqConnection.value = 'modified'
  qqPushId.value = ''
  qqHasSavedBinding.value = false
}

async function testMail(): Promise<void> {
  if (mailTesting.value) return
  const address = mailAddress.value.trim()
  if (!address) {
    ElMessage.error(t('aiOpen.pushEmailRequired'))
    return
  }
  if (!emailPattern.test(address)) {
    ElMessage.error(t('aiOpen.pushEmailInvalid'))
    return
  }
  mailTesting.value = true
  try {
    const res = await testPushMail(address)
    if (res.success) {
      ElMessage.success(t('aiOpen.pushSentSuccess'))
    } else {
      ElMessage.error(failText(res.fail_code, 'aiOpen.pushSentFailed'))
    }
  } catch {
    ElMessage.error(t('errors.NETWORK_ERROR'))
  } finally {
    mailTesting.value = false
    await refreshHistory()
  }
}

async function saveMail(): Promise<void> {
  if (mailSaving.value) return
  const address = mailAddress.value.trim()
  if (!address) {
    ElMessage.error(t('aiOpen.pushEmailRequired'))
    return
  }
  if (!emailPattern.test(address)) {
    ElMessage.error(t('aiOpen.pushEmailInvalid'))
    return
  }
  mailSaving.value = true
  try {
    const res = await savePushMail(address)
    if (res.success) {
      mailAddress.value = address
      activeChannel.value = 'mail'
      qqPaused.value = false
      ElMessage.success(t('aiOpen.pushMailSaved'))
    } else {
      ElMessage.error(failText(res.fail_code, 'aiOpen.pushEmailInvalid'))
    }
  } catch {
    ElMessage.error(t('errors.NETWORK_ERROR'))
  } finally {
    mailSaving.value = false
  }
}

async function testQqConnection(): Promise<void> {
  if (qqTesting.value) return
  const appId = qqAppId.value.trim()
  const secret = qqSecret.value.trim()
  if (!appId) {
    ElMessage.error(t('aiOpen.pushAppIdRequired'))
    return
  }
  if (!secret && !qqSecretSaved.value) {
    ElMessage.error(t('aiOpen.pushAppSecretRequired'))
    return
  }
  const prevState = qqConnection.value
  const hadSavedView = prevState === 'bound' && qqHasSavedBinding.value && Boolean(qqPushId.value)
  const savedPushId = qqPushId.value
  qqTesting.value = true
  stopPolling()
  qqConnection.value = 'testing'
  try {
    const res = await apiTestQqConnection(appId, secret, clientToken)
    if (res.success) {
      qqAppId.value = appId
      if (secret) qqSecret.value = secret
      qqConnection.value = 'waiting'
      qqPushId.value = ''
      qqHasSavedBinding.value = false
      startPolling()
      return
    }
    if (res.fail_code === 'QQ_APP_ID_REQUIRED') {
      qqConnection.value = prevState === 'testing' ? 'idle' : prevState
      ElMessage.error(t('aiOpen.pushAppIdRequired'))
      return
    }
    if (res.fail_code === 'QQ_APP_SECRET_REQUIRED') {
      qqConnection.value = prevState === 'testing' ? 'idle' : prevState
      ElMessage.error(t('aiOpen.pushAppSecretRequired'))
      return
    }
    if (hadSavedView) {
      qqConnection.value = 'bound'
      qqPushId.value = savedPushId
      qqHasSavedBinding.value = true
      ElMessage.error(failText(res.fail_code, 'aiOpen.pushQqNetworkDesc'))
      return
    }
    if (res.fail_code === 'QQ_CREDENTIALS_INVALID') {
      qqConnection.value = 'invalid'
    } else if (res.fail_code === 'QQ_CONNECT_FAILED') {
      qqConnection.value = 'network'
    } else {
      qqConnection.value = 'network'
      ElMessage.error(failText(res.fail_code, 'aiOpen.pushQqNetworkDesc'))
    }
  } catch {
    if (hadSavedView) {
      qqConnection.value = 'bound'
      qqPushId.value = savedPushId
      qqHasSavedBinding.value = true
    } else {
      qqConnection.value = 'network'
    }
  } finally {
    qqTesting.value = false
  }
}

async function sendQqTest(): Promise<void> {
  if (qqSendingTest.value || !qqPushId.value) return
  const mode = qqHasSavedBinding.value && qqConnection.value === 'bound' ? 'saved' : 'pending'
  qqSendingTest.value = true
  try {
    const res = await sendQqTestMessage(clientToken, mode)
    if (res.success) {
      ElMessage.success(t('aiOpen.pushQqTestSent'))
    } else {
      ElMessage.error(failText(res.fail_code, 'aiOpen.pushQqTestFailed'))
    }
  } catch {
    ElMessage.error(t('aiOpen.pushQqTestFailed'))
  } finally {
    qqSendingTest.value = false
    await refreshHistory()
  }
}

async function saveQq(): Promise<void> {
  if (qqSaving.value) return
  if (!qqConnected.value) {
    ElMessage.warning(t('aiOpen.pushQqNeedConnect'))
    return
  }
  if (!qqPushId.value) {
    ElMessage.warning(t('aiOpen.pushQqNeedBinding'))
    return
  }
  const mode = qqHasSavedBinding.value && qqConnection.value === 'bound' ? 'saved' : 'pending'
  qqSaving.value = true
  try {
    const res = await saveQqPush(clientToken, mode)
    if (res.success) {
      activeChannel.value = 'qq'
      qqPaused.value = false
      qqHasSavedBinding.value = true
      qqConnection.value = 'bound'
      qqSecret.value = ''
      qqSecretSaved.value = true
      stopPolling()
      ElMessage.success(t('aiOpen.pushQqSaved'))
    } else if (res.fail_code === 'QQ_SAVE_NOT_READY') {
      ElMessage.warning(t('aiOpen.pushQqNeedBinding'))
    } else {
      ElMessage.error(failText(res.fail_code, 'errors.NETWORK_ERROR'))
    }
  } catch {
    ElMessage.error(t('errors.NETWORK_ERROR'))
  } finally {
    qqSaving.value = false
  }
}

async function rebindQq(): Promise<void> {
  if (qqSaving.value) return
  if (!qqPushId.value && qqConnection.value !== 'bound') return
  qqSaving.value = true
  try {
    const res = await rebindQqPush()
    if (!res.success) {
      ElMessage.error(failText(res.fail_code, 'errors.NETWORK_ERROR'))
      return
    }
    stopPolling()
    qqPushId.value = ''
    qqConnection.value = 'rebind'
    qqHasSavedBinding.value = false
    qqSecret.value = ''
    if (activeChannel.value === 'qq') qqPaused.value = true
    ElMessage.warning(t('aiOpen.pushQqRebindTitle'))
  } catch {
    ElMessage.error(t('errors.NETWORK_ERROR'))
  } finally {
    qqSaving.value = false
  }
}

async function saveOff(): Promise<void> {
  if (offSaving.value) return
  offSaving.value = true
  try {
    const res = await savePushOff()
    if (res.success) {
      activeChannel.value = 'off'
      qqPaused.value = false
      ElMessage.success(t('aiOpen.pushOffSaved'))
    } else {
      ElMessage.error(failText(res.fail_code, 'errors.NETWORK_ERROR'))
    }
  } catch {
    ElMessage.error(t('errors.NETWORK_ERROR'))
  } finally {
    offSaving.value = false
  }
}

async function copyPushId(): Promise<void> {
  if (!qqPushId.value) return
  try {
    await navigator.clipboard.writeText(qqPushId.value)
  } catch {
    const textarea = document.createElement('textarea')
    textarea.value = qqPushId.value
    textarea.style.position = 'fixed'
    textarea.style.opacity = '0'
    document.body.appendChild(textarea)
    textarea.select()
    document.execCommand('copy')
    document.body.removeChild(textarea)
  }
  ElMessage.success(t('aiOpen.pushQqCopied'))
}
</script>

<style scoped>
.push-wrap {
  display: flex;
  flex-direction: column;
  gap: 16px;
  width: 100%;
  max-width: 720px;
  margin: 0 auto;
  padding-bottom: 24px;
  box-sizing: border-box;
}

.push-static {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 16px 20px;
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 14px;
}
.inbox-left {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}
.inbox-icon {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  display: grid;
  place-items: center;
  background: var(--el-color-primary-light-9);
  color: var(--el-color-primary);
  font-size: 18px;
  flex-shrink: 0;
}
.section-title {
  font-size: 15px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  line-height: 1.4;
}
.section-sub {
  margin-top: 2px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--el-text-color-secondary);
}
.always-on {
  padding: 5px 12px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 600;
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
  white-space: nowrap;
  flex-shrink: 0;
}

.channel-section,
.config-card,
.recent-section,
.loading-panel {
  background: var(--el-bg-color);
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 14px;
  padding: 18px 20px;
}
.channel-section {
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}
.channel-options {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}
.channel-option {
  position: relative;
  display: flex;
  align-items: flex-start;
  gap: 9px;
  min-width: 0;
  padding: 13px 12px;
  border: 1px solid var(--el-border-color);
  border-radius: 12px;
  background: var(--el-bg-color);
  color: inherit;
  text-align: left;
  cursor: pointer;
  font-family: inherit;
  transition: border-color 0.15s ease, box-shadow 0.15s ease, background 0.15s ease;
}
.channel-option:hover {
  border-color: var(--el-color-primary-light-5);
  background: var(--el-fill-color-light);
}
.channel-option.selected {
  border-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
  box-shadow: 0 0 0 2px var(--el-color-primary-light-8);
}
.channel-radio {
  width: 16px;
  height: 16px;
  margin-top: 2px;
  border: 1.5px solid var(--el-border-color-darker);
  border-radius: 50%;
  display: grid;
  place-items: center;
  flex-shrink: 0;
  box-sizing: border-box;
}
.channel-option.selected .channel-radio {
  border-color: var(--el-color-primary);
}
.channel-radio-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: transparent;
}
.channel-option.selected .channel-radio-dot {
  background: var(--el-color-primary);
}
.channel-copy {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  width: 100%;
}
.channel-title-row {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.channel-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  line-height: 1.45;
}
.channel-desc {
  font-size: 12px;
  line-height: 1.45;
  color: var(--el-text-color-secondary);
}
.active-chip {
  padding: 1px 6px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  line-height: 1.5;
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
  white-space: nowrap;
}
.active-chip.paused {
  color: var(--el-color-warning);
  background: var(--el-color-warning-light-9);
}
.active-chip.neutral {
  color: var(--el-text-color-secondary);
  background: var(--el-fill-color);
}
.active-summary {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  padding-top: 12px;
  border-top: 1px dashed var(--el-border-color-lighter);
  font-size: 12px;
  line-height: 1.5;
  color: var(--el-text-color-secondary);
}
.summary-label {
  color: var(--el-text-color-secondary);
}
.summary-value {
  padding: 2px 9px;
  border-radius: 999px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  background: var(--el-fill-color-light);
}
.summary-value.mail {
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
}
.summary-value.qq {
  color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}
.summary-value.paused {
  color: var(--el-color-warning);
  background: var(--el-color-warning-light-9);
}
.summary-value.off {
  color: var(--el-text-color-secondary);
}

.config-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.config-head {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}
.config-icon {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  display: grid;
  place-items: center;
  font-size: 18px;
  flex-shrink: 0;
}
.config-icon.mail {
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
}
.config-icon.qq {
  color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}
.config-icon.off {
  color: var(--el-text-color-secondary);
  background: var(--el-fill-color-light);
}
.config-head-copy {
  flex: 1;
  min-width: 0;
}
.config-title {
  margin: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 15px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  line-height: 1.45;
}
.config-desc {
  margin: 3px 0 0;
  font-size: 12px;
  line-height: 1.55;
  color: var(--el-text-color-secondary);
}
.saved-chip {
  padding: 1px 7px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
}
.service-line {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}
.service-pill {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
}
.service-pill.ok {
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
}
.service-pill.warn {
  color: var(--el-color-warning);
  background: var(--el-color-warning-light-9);
}
.form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}
.push-field {
  display: flex;
  flex-direction: column;
  gap: 7px;
  min-width: 0;
}
.push-field label {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}
.field-input {
  width: 100%;
}
.field-hint {
  margin: 0;
  font-size: 12px;
  line-height: 1.55;
  color: var(--el-text-color-secondary);
}
.warning-text {
  color: var(--el-color-warning-dark-2);
}
.config-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
.qq-alert {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 11px 13px;
  border-radius: 10px;
  font-size: 12px;
  line-height: 1.55;
}
.qq-alert .el-icon {
  margin-top: 1px;
  font-size: 17px;
  flex-shrink: 0;
}
.qq-alert strong {
  display: block;
  margin-bottom: 2px;
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}
.qq-alert p {
  margin: 0;
  color: var(--el-text-color-regular);
}
.qq-alert.success {
  background: var(--el-color-success-light-9);
  color: var(--el-color-success);
}
.qq-alert.info {
  background: var(--el-color-primary-light-9);
  color: var(--el-color-primary);
}
.qq-alert.warning {
  background: var(--el-color-warning-light-9);
  color: var(--el-color-warning);
}
.qq-alert.error {
  background: var(--el-color-danger-light-9);
  color: var(--el-color-danger);
}
.waiting-line {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 7px;
  font-size: 12px;
  font-weight: 600;
  color: var(--el-color-primary);
}
.pulse-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--el-color-primary);
  box-shadow: 0 0 0 3px var(--el-color-primary-light-8);
  animation: push-pulse 1.4s ease-in-out infinite;
}
@keyframes push-pulse {
  0%, 100% { opacity: 0.4; transform: scale(0.9); }
  50% { opacity: 1; transform: scale(1.1); }
}
.check-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding: 11px 13px;
  border-radius: 10px;
  background: var(--el-fill-color-light);
}
.check-item {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  line-height: 1.45;
  color: var(--el-text-color-secondary);
}
.check-dot {
  width: 15px;
  height: 15px;
  border: 1px solid var(--el-border-color-darker);
  border-radius: 50%;
  display: grid;
  place-items: center;
  flex-shrink: 0;
  box-sizing: border-box;
  font-size: 10px;
  color: transparent;
}
.check-item.done {
  color: var(--el-text-color-primary);
}
.check-item.done .check-dot {
  border-color: var(--el-color-success);
  background: var(--el-color-success);
  color: #fff;
}
.check-item.done .check-dot::after {
  content: '✓';
  line-height: 1;
}
.check-ready {
  margin-top: 1px;
  font-size: 12px;
  font-weight: 600;
  color: var(--el-color-success);
}
.push-id-card {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 13px 14px;
  border: 1px solid var(--el-color-primary-light-7);
  border-radius: 12px;
  background: var(--el-color-primary-light-9);
}
.push-id-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.push-id-label-row {
  display: flex;
  align-items: center;
  gap: 7px;
}
.push-id-label {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}
.locked-chip {
  padding: 1px 7px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  color: var(--el-color-success);
  background: var(--el-color-success-light-9);
}
.push-id-value {
  padding: 8px 10px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 8px;
  background: var(--el-bg-color);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 13px;
  line-height: 1.6;
  color: var(--el-text-color-primary);
  word-break: break-all;
  user-select: all;
}
.push-id-bottom {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--el-text-color-secondary);
}
.push-id-bottom .el-button {
  flex-shrink: 0;
  padding: 0;
}

.recent-section {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.recent-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}
.recent-count {
  padding: 3px 9px;
  border-radius: 999px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
  background: var(--el-fill-color-light);
  white-space: nowrap;
}
.history-list {
  display: flex;
  flex-direction: column;
}
.history-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 0;
  border-bottom: 1px solid var(--el-border-color-lighter);
  font-size: 13px;
  color: var(--el-text-color-regular);
}
.history-row:last-child {
  padding-bottom: 2px;
  border-bottom: none;
}
.history-time {
  min-width: 142px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  color: var(--el-text-color-secondary);
  white-space: nowrap;
}
.history-channel {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1;
  min-width: 0;
}
.channel-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex-shrink: 0;
}
.channel-dot.mail {
  background: var(--el-color-success);
}
.channel-dot.qq {
  background: var(--el-color-primary);
}
.history-status {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
}
.history-status.success {
  color: var(--el-color-success);
}
.history-status.failed {
  color: var(--el-color-danger);
}
.history-status.sending {
  color: var(--el-color-primary);
}
.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}
.history-status.sending .status-dot {
  animation: push-pulse 1.2s ease-in-out infinite;
}
.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  padding: 24px 12px;
  text-align: center;
  color: var(--el-text-color-secondary);
}
.empty-icon {
  width: 40px;
  height: 40px;
  margin-bottom: 2px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  font-size: 18px;
  color: var(--el-text-color-placeholder);
  background: var(--el-fill-color-light);
}
.empty-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-regular);
}
.empty-desc {
  font-size: 12px;
  line-height: 1.5;
  color: var(--el-text-color-secondary);
}

.loading-panel {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.loading-title {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--el-text-color-secondary);
}

@media (max-width: 768px) {
  .push-wrap {
    max-width: none;
  }
  .push-static {
    align-items: flex-start;
    padding: 14px 15px;
  }
  .channel-section,
  .config-card,
  .recent-section,
  .loading-panel {
    padding: 15px;
    border-radius: 12px;
  }
  .section-head,
  .recent-head {
    flex-direction: column;
    gap: 6px;
  }
  .channel-options {
    grid-template-columns: 1fr;
  }
  .channel-option {
    padding: 11px 12px;
  }
  .form-grid {
    grid-template-columns: 1fr;
  }
  .config-actions {
    width: 100%;
  }
  .config-actions .el-button {
    flex: 1 1 auto;
    min-width: calc(50% - 5px);
  }
  .push-id-top {
    align-items: flex-start;
  }
  .push-id-bottom {
    flex-direction: column;
    gap: 4px;
  }
  .history-row {
    flex-wrap: wrap;
    gap: 4px 10px;
  }
  .history-time {
    width: 100%;
    min-width: 0;
  }
  .history-channel {
    flex: 1;
  }
}
</style>