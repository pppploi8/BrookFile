import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  deleteAgentSession,
  getAgentHistory,
  getAgentStatus,
  listAgentModels,
  listAgentSessions,
  postAiPageQueryResult,
  streamAgentChat,
  type AgentModelItem,
  type AgentSessionMeta,
  type AgentStatus,
} from '@/api/system'

export interface UiMessage {
  id: string
  role: 'user' | 'assistant' | 'tool'
  content: string
  reasoning?: string
  toolName?: string
  /** 该条消息附带的截图（data URL）。用户发的图与模型取回的图都渲染在这里 */
  images?: string[]
}

/** 待发送的引用：文字选区（引用原文）、截图（data URL）或阅读笔记（引用集合，正文由工具按需读取） */
export interface PendingRef {
  kind: 'text' | 'image' | 'note'
  value: string
}

/** el-select 用空串会显示占位符，所以「默认」用一个哨兵值，发送时再还原为空 */
const DEFAULT_OPTION = '__bf_default__'

const LS_MODEL = 'bf.ai.model'
const LS_THINKING = 'bf.ai.thinking'

function readString(key: string): string {
  try {
    return localStorage.getItem(key) ?? ''
  } catch {
    return ''
  }
}

function writeString(key: string, value: string): void {
  try {
    if (value) localStorage.setItem(key, value)
    else localStorage.removeItem(key)
  } catch {
    // 隐私模式下写不进，忽略即可
  }
}

/** 已知思考等级的展示名；未知等级（模型自带的自定义变体）直接显示原始 id */
const LEVEL_KEYS: Record<string, string> = {
  none: 'reader.aiThinkingNone',
  off: 'reader.aiThinkingOff',
  minimal: 'reader.aiThinkingMinimal',
  low: 'reader.aiThinkingLow',
  medium: 'reader.aiThinkingMedium',
  high: 'reader.aiThinkingHigh',
  xhigh: 'reader.aiThinkingXhigh',
  max: 'reader.aiThinkingMax',
}

export function useAiChat(
  spaceId: () => string,
  options?: { pageQuery?: (kind: string, params: Record<string, unknown>) => Promise<string | null> },
) {
  const { t } = useI18n()

  // —— AI 助手（pi）——
  const agent = ref<AgentStatus | null>(null)
  /** 已启用且本机已安装：为 false 时对话界面给出提示并禁用输入 */
  const agentReady = computed(() => !!agent.value?.enabled && !!agent.value?.installed)

  // —— 模型 ——
  const models = ref<AgentModelItem[]>([])
  const loadingModels = ref(false)
  const modelId = ref('')

  /**
   * 模型候选按分组（供应商）拆分，用于下拉框分栏。
   * 分组信息来自 Agent 自己（同一个 id 可能同时属于托管分区与 BYOK 分区）；
   * 只要有条目缺分组、或只有一个分组，就不分栏，平铺展示。
   */
  const modelGroups = computed<{ name: string; items: AgentModelItem[] }[]>(() => {
    if (!models.value.length || models.value.some((m) => !m.group)) return []
    const order: string[] = []
    const map = new Map<string, AgentModelItem[]>()
    for (const m of models.value) {
      const key = m.group as string
      if (!map.has(key)) {
        map.set(key, [])
        order.push(key)
      }
      map.get(key)?.push(m)
    }
    if (order.length < 2) return []
    return order.map((name) => ({ name, items: map.get(name) ?? [] }))
  })

  // —— 思考等级 ——
  const thinkingLevel = ref('')

  /** 候选等级来源：pi 的固定词汇表优先，否则用所选模型自带的变体 */
  const thinkingOptions = computed<string[]>(() => {
    if (!agentReady.value) return []
    const fixed = agent.value?.fixed_thinking_levels
    if (fixed && fixed.length) return fixed
    const model = models.value.find((m) => m.id === modelId.value)
    return model?.thinking_levels ?? []
  })
  const showThinking = computed(() => thinkingOptions.value.length > 0)

  /**
   * 当前模型能否看图。`null` = 无从判断（没选具体模型，或该 Agent 不声明这项能力）。
   * 已知不支持时界面禁用截图按钮——发过去模型也看不见，白白让它猜。
   */
  const modelSupportsImages = computed<boolean | null>(() => {
    if (!modelId.value) return null
    return models.value.find((m) => m.id === modelId.value)?.images ?? null
  })

  // —— 会话 ——
  const sessions = ref<AgentSessionMeta[]>([])
  const activeSessionId = ref('')
  const messages = ref<UiMessage[]>([])
  const historyOpen = ref(false)
  const loadingHistory = ref(false)

  // —— 发送状态 ——
  const streaming = ref(false)
  const streamingId = ref<string | null>(null)
  /** 本轮最近一次增量来自哪里：用来判断「思考」是否还在进行 */
  const streamKind = ref<'content' | 'reasoning' | ''>('')
  const sending = ref(false)
  const sendError = ref('')
  const sendErrorDetail = ref('')
  const toolStatus = ref('')
  const input = ref('')
  const pending = ref<PendingRef[]>([])
  const listEl = ref<HTMLElement | null>(null)

  const activeSession = computed(() => sessions.value.find((s) => s.id === activeSessionId.value))
  const headerTitle = computed(() => activeSession.value?.title || t('reader.aiAssistant'))

  /** 本轮正在流式的助手消息：首个增量到达前还不存在 */
  const streamingMessage = computed(() => messages.value.find((m) => m.id === streamingId.value))
  /** 思考仍在输出：折叠面板的标题行借此显示思考尾部，表明模型在工作 */
  const reasoningStreaming = computed(
    () => streamKind.value === 'reasoning' && !!streamingMessage.value?.reasoning,
  )
  /** 等待模型首个输出：流已开始但正文与思考都还没落地，界面要给出「在工作」的提示 */
  const awaitingModel = computed(
    () => streaming.value && !streamingMessage.value?.content && !streamingMessage.value?.reasoning,
  )

  function levelLabel(id: string): string {
    const key = LEVEL_KEYS[id]
    return key ? t(key) : id
  }

  function scrollToBottom(): void {
    requestAnimationFrame(() => {
      if (listEl.value) listEl.value.scrollTop = listEl.value.scrollHeight
    })
  }

  function followScroll(): void {
    const el = listEl.value
    if (!el) return
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 120) scrollToBottom()
  }

  function formatTime(ms: number): string {
    if (!ms) return ''
    const d = new Date(ms)
    const p = (n: number): string => String(n).padStart(2, '0')
    return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`
  }

  function clearSendError(): void {
    sendError.value = ''
    sendErrorDetail.value = ''
  }

  function reportSendFailure(failCode: string, detail = ''): void {
    sendError.value = failCode
    sendErrorDetail.value = detail
  }

  // ==================== 状态 / 模型 / 等级 ====================

  /** 拉一次 pi 的状态；可用时载入模型清单与会话列表 */
  async function loadAgent(): Promise<void> {
    try {
      const resp = await getAgentStatus()
      agent.value = resp.agent ?? null
    } catch {
      agent.value = null
    }
    if (!agentReady.value) {
      models.value = []
      sessions.value = []
      return
    }
    thinkingLevel.value = readString(LS_THINKING)
    await Promise.all([loadModels(), loadSessions()])
  }

  async function loadModels(): Promise<void> {
    if (!agentReady.value) {
      models.value = []
      modelId.value = ''
      return
    }
    loadingModels.value = true
    try {
      const resp = await listAgentModels()
      models.value = resp.models ?? []
    } catch {
      models.value = []
    } finally {
      loadingModels.value = false
    }
    const remembered = readString(LS_MODEL)
    // 记忆中的模型已不在清单内（或清单为空）时回退「默认模型」
    modelId.value = models.value.some((m) => m.id === remembered) ? remembered : ''
    normalizeThinking()
  }

  function selectModel(id: string): void {
    modelId.value = id === DEFAULT_OPTION ? '' : id
    writeString(LS_MODEL, modelId.value)
    normalizeThinking()
  }

  /** 切换模型后原等级可能不再合法：不在新候选集合内就回退「默认」 */
  function normalizeThinking(): void {
    if (thinkingLevel.value && !thinkingOptions.value.includes(thinkingLevel.value)) {
      thinkingLevel.value = ''
      writeString(LS_THINKING, '')
    }
  }

  function selectThinking(level: string): void {
    thinkingLevel.value = level === DEFAULT_OPTION ? '' : level
    writeString(LS_THINKING, thinkingLevel.value)
  }

  // ==================== 会话 ====================

  async function loadSessions(): Promise<void> {
    if (!agentReady.value) {
      sessions.value = []
      return
    }
    try {
      const resp = await listAgentSessions(spaceId())
      sessions.value = resp.sessions ?? []
    } catch {
      sessions.value = []
    }
  }

  async function openSession(id: string): Promise<void> {
    activeSessionId.value = id
    historyOpen.value = false
    clearSendError()
    loadingHistory.value = true
    try {
      const resp = await getAgentHistory(spaceId(), id)
      messages.value = (resp.messages ?? []).filter((m) => m.role !== 'tool').map((m) => ({
        id: m.id,
        role: m.role,
        content: m.content,
        reasoning: m.reasoning,
        toolName: m.tool_name,
        images: m.images,
      }))
      // 回填该会话实际生效的模型与思考等级，让界面与真实行为一致
      if (resp.model && models.value.some((m) => m.id === resp.model)) {
        modelId.value = resp.model
        writeString(LS_MODEL, resp.model)
      }
      thinkingLevel.value =
        resp.thinking_level && thinkingOptions.value.includes(resp.thinking_level)
          ? resp.thinking_level
          : ''
      scrollToBottom()
    } catch {
      messages.value = []
    } finally {
      loadingHistory.value = false
    }
  }

  function newChat(): void {
    if (!activeSessionId.value && messages.value.length === 0) {
      historyOpen.value = false
      return
    }
    activeSessionId.value = ''
    messages.value = []
    clearSendError()
    historyOpen.value = false
  }

  /**
   * 删除一个历史会话（二次确认由调用方负责）。
   *
   * 删掉的正是打开中的那个时必须回到空对话：否则界面留在已不存在的会话上，
   * 下次发送还会拿这个 id 去续聊，而 pi 那边已经找不到它。
   */
  async function removeSession(id: string): Promise<void> {
    await deleteAgentSession(spaceId(), id)
    if (activeSessionId.value === id) {
      activeSessionId.value = ''
      messages.value = []
      clearSendError()
    }
    await loadSessions()
  }

  // ==================== 发送 ====================

  let abortController: AbortController | null = null
  let stopped = false

  function stopStreaming(): void {
    stopped = true
    abortController?.abort()
  }

  function appendDelta(kind: 'content' | 'reasoning', delta: string): void {
    streamKind.value = kind
    if (!streamingId.value) {
      const msg: UiMessage = { id: `streaming-${Date.now()}`, role: 'assistant', content: '' }
      if (kind === 'reasoning') msg.reasoning = delta
      else msg.content = delta
      streamingId.value = msg.id
      messages.value.push(msg)
    } else {
      const msg = messages.value.find((m) => m.id === streamingId.value)
      if (msg) {
        if (kind === 'reasoning') msg.reasoning = (msg.reasoning ?? '') + delta
        else msg.content += delta
      }
    }
    followScroll()
  }

  async function send(): Promise<void> {
    if (sending.value || streaming.value) return
    const content = input.value.trim()
    // 截图不产生正文，模型得靠文字知道要它做什么，所以只发截图不足以发送
    if (!content && !pending.value.some((p) => p.kind === 'text')) return
    if (!agentReady.value) return

    // 附件在前、用户正文在后，顺序与界面一致。引用声明（笔记/原文）都必须靠文本传递；
    // 截图不进正文，以原生图片附件随消息下发（后端落盘后各 Agent 用各自的附件参数引用），
    // 消息里只保留本地缩略图用于即时回显，历史重开时从 Agent 自己的转写里读回。
    // 引用笔记只发声明，正文由模型用 get_note 工具按需读取。
    const noteRefs = pending.value.filter((p) => p.kind === 'note').map((p) => p.value)
    const parts: string[] = []
    if (noteRefs.length) parts.push(`[${t('reader.aiNoteRefLabel')}: ${noteRefs.join(', ')}]`)
    parts.push(
      ...pending.value
        .filter((p) => p.kind === 'text')
        .map((p) => `[${t('reader.aiRefLabel')}: <${p.value}>`),
    )
    if (content) parts.push(content)
    const images = pending.value.filter((p) => p.kind === 'image').map((p) => p.value)

    clearSendError()
    stopped = false
    sending.value = true
    streaming.value = true
    toolStatus.value = ''
    streamingId.value = null
    streamKind.value = ''
    abortController = new AbortController()
    let finished = false

    const userText = parts.join('\n\n')
    messages.value.push({
      id: `local-${Date.now()}`,
      role: 'user',
      content: userText,
      images: images.length ? [...images] : undefined,
    })
    pending.value = []
    input.value = ''
    scrollToBottom()

    try {
      await streamAgentChat(
        {
          spaceId: spaceId(),
          content: userText,
          images,
          notes: noteRefs,
          sessionId: activeSessionId.value || undefined,
          model: modelId.value || undefined,
          thinkingLevel: thinkingLevel.value || undefined,
        },
        {
          onSession: (id) => {
            if (id && !activeSessionId.value) activeSessionId.value = id
          },
          onText: (delta) => appendDelta('content', delta),
          onThinking: (delta) => appendDelta('reasoning', delta),
          onToolStart: (_callId, name, argsDigest) => {
            toolStatus.value = argsDigest ? `${name} ${argsDigest}` : name
            followScroll()
          },
          onToolEnd: () => {
            toolStatus.value = ''
          },
          onPageQuery: async (requestId, kind, params) => {
            let reply = ''
            try {
              reply = (await options?.pageQuery?.(kind, params)) ?? ''
            } catch {
              reply = ''
            }
            try {
              await postAiPageQueryResult(requestId, reply)
            } catch {
              // 回传失败由后端查询超时兜底
            }
          },
          onDone: () => {
            finished = true
          },
          onError: (failCode, detail) => {
            finished = true
            reportSendFailure(failCode, detail)
          },
        },
        abortController.signal,
      )
      // 流正常结束却没等到 done/error：补报失败，避免界面看似成功
      if (!finished && !stopped) reportSendFailure('NETWORK_ERROR')
    } catch {
      // 主动停止静默；连接被掐断、网关超时等要让用户看到
      if (!stopped && !finished) reportSendFailure('NETWORK_ERROR')
    } finally {
      abortController = null
      streaming.value = false
      streamingId.value = null
      streamKind.value = ''
      sending.value = false
      toolStatus.value = ''
      await loadSessions()
    }
  }

  function removePending(i: number): void {
    pending.value.splice(i, 1)
  }

  /** 引用/取消引用一篇阅读笔记（笔记名称为唯一标识） */
  function toggleNoteRef(name: string): void {
    const index = pending.value.findIndex((p) => p.kind === 'note' && p.value === name)
    if (index >= 0) pending.value.splice(index, 1)
    else pending.value.push({ kind: 'note', value: name })
  }

  function isNoteRef(name: string): boolean {
    return pending.value.some((p) => p.kind === 'note' && p.value === name)
  }

  /** 取一段引用：PDF 的框选结果是图片（data URL），其余格式是选中的文字 */
  async function onCapture(capture?: () => Promise<string | null>, asImage = false): Promise<void> {
    if (!capture || sending.value || streaming.value) return
    const result = await capture()
    if (!result) return
    pending.value.push({ kind: asImage ? 'image' : 'text', value: result })
  }

  async function init(): Promise<void> {
    await loadAgent()
  }

  return {
    // 状态 / 模型 / 等级
    agent,
    agentReady,
    models,
    modelGroups,
    loadingModels,
    modelId,
    selectModel,
    thinkingLevel,
    thinkingOptions,
    showThinking,
    modelSupportsImages,
    selectThinking,
    levelLabel,
    DEFAULT_OPTION,
    // 会话
    sessions,
    activeSessionId,
    activeSession,
    headerTitle,
    messages,
    historyOpen,
    loadingHistory,
    openSession,
    newChat,
    removeSession,
    loadSessions,
    // 输入
    input,
    pending,
    removePending,
    toggleNoteRef,
    isNoteRef,
    onCapture,
    listEl,
    // 发送状态
    streaming,
    streamingId,
    reasoningStreaming,
    awaitingModel,
    sending,
    sendError,
    sendErrorDetail,
    toolStatus,
    send,
    stopStreaming,
    formatTime,
    scrollToBottom,
    init,
    t,
  }
}

export type AiChatController = ReturnType<typeof useAiChat>
