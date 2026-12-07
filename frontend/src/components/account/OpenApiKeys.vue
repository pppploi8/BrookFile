<template>
  <div class="key-page" :class="{ embedded }">
    <div class="key-toolbar">
      <div class="key-intro">
        <h3 v-if="!embedded">{{ t('aiOpen.apiKeys') }}</h3>
        <p>{{ t('aiOpen.keyLead') }}</p>
      </div>
      <div class="key-toolbar-actions">
        <el-button link @click="docsVisible = true">{{ t('aiOpen.keyDocs') }}</el-button>
        <el-button type="primary" :icon="Plus" @click="openCreate">{{ t('aiOpen.keyCreate') }}</el-button>
      </div>
    </div>

    <div v-if="keys.length === 0" class="key-empty">{{ t('aiOpen.keyEmpty') }}</div>
    <div v-else class="key-list">
      <div v-for="key in keys" :key="key.id" class="key-card" :class="{ disabled: !key.enabled }">
        <div class="key-head">
          <div class="key-title">
            <span class="key-name">{{ key.name }}</span>
            <el-tag size="small" :type="key.enabled ? 'success' : 'info'" effect="plain">
              {{ key.enabled ? t('aiOpen.keyEnabled') : t('aiOpen.keyDisabled') }}
            </el-tag>
          </div>
          <span class="key-prefix">{{ key.token_prefix }}…</span>
        </div>

        <div class="scope-tags">
          <el-tag
            v-for="scope in key.scopes"
            :key="scopeKey(scope)"
            size="small"
            :type="scope.kind === 'system' ? 'warning' : 'primary'"
            effect="plain"
          >
            {{ scopeLabel(scope) }}
          </el-tag>
          <span v-if="key.scopes.length === 0" class="scope-empty">{{ t('aiOpen.keyNoScopes') }}</span>
        </div>

        <div class="key-foot">
          <span class="key-meta">{{ t('aiOpen.keyLastUsed') }}: {{ formatTime(key.last_used_at) }}</span>
          <div class="key-actions">
            <el-button link @click="openEdit(key)">{{ t('common.edit') }}</el-button>
            <el-button link @click="rotate(key)">{{ t('aiOpen.keyRotate') }}</el-button>
            <el-button link @click="toggle(key)">{{ key.enabled ? t('aiOpen.keyDisable') : t('aiOpen.keyEnable') }}</el-button>
            <el-button link type="danger" @click="remove(key)">{{ t('common.delete') }}</el-button>
          </div>
        </div>
      </div>
    </div>

    <el-dialog
      v-model="editorVisible"
      :title="form.id ? t('aiOpen.keyEditTitle') : t('aiOpen.keyCreateTitle')"
      :width="dialogWidth"
      destroy-on-close
    >
      <el-form label-position="top">
        <el-form-item :label="t('aiOpen.keyName')">
          <el-input v-model="form.name" maxlength="64" show-word-limit :placeholder="t('aiOpen.keyNamePlaceholder')" />
        </el-form-item>
        <el-form-item :label="t('aiOpen.keyScopes')">
          <div class="scope-tree-wrap">
            <el-tree
              ref="treeRef"
              :data="treeData"
              show-checkbox
              node-key="key"
              :props="{ label: 'label', children: 'children' }"
              default-expand-all
              :expand-on-click-node="false"
              check-on-click-node
            >
              <template #default="{ data }">
                <span class="tree-node">
                  <span class="tree-label">{{ data.label }}</span>
                  <span v-if="data.description" class="tree-desc">{{ data.description }}</span>
                  <el-tag v-if="data.endpoint && !data.endpoint.available" size="small" type="info" effect="plain">
                    {{ t('aiOpen.keyUnavailable') }}
                  </el-tag>
                </span>
              </template>
            </el-tree>
          </div>
        </el-form-item>
        <el-alert :title="t('aiOpen.keyScopesHint')" type="info" :closable="false" show-icon />
      </el-form>
      <template #footer>
        <el-button @click="editorVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="saving" @click="save">{{ t('common.save') }}</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="tokenVisible" :title="t('aiOpen.keyTokenTitle')" :width="dialogWidth">
      <p class="token-notice">{{ t('aiOpen.keyTokenOnce') }}</p>
      <div class="token-box">
        <code>{{ token }}</code>
        <el-button type="primary" plain @click="copyToken">{{ t('aiOpen.keyCopy') }}</el-button>
      </div>
      <p class="token-hint">{{ t('aiOpen.keyTokenHint') }}</p>
      <template #footer>
        <el-button type="primary" @click="tokenVisible = false">{{ t('common.close') }}</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="docsVisible" :title="t('aiOpen.keyDocsTitle')" :width="docsWidth">
      <div class="key-docs">
        <section>
          <h4>{{ t('aiOpen.docsSystemTitle') }}</h4>
          <p>{{ t('aiOpen.docsSystemLead') }}</p>
          <ol class="doc-steps">
            <li>{{ t('aiOpen.docsSystemStep1') }}</li>
            <li>{{ t('aiOpen.docsSystemStep2') }}</li>
          </ol>
          <pre class="doc-code"><code>curl -X POST https://your-host/api/open/v1/system/notify \
  -H "Authorization: Bearer bfk_..." \
  -H "Content-Type: application/json" \
  -d '{"title":"Backup complete","body":"Backup succeeded","level":"info","link":"/notifications"}'</code></pre>
          <p class="doc-note">{{ t('aiOpen.docsSystemFields') }}</p>
        </section>
        <p class="doc-note">{{ t('aiOpen.docsTokenNote') }}</p>
      </div>
      <template #footer>
        <el-button type="primary" @click="docsVisible = false">{{ t('common.close') }}</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus } from '@element-plus/icons-vue'
import {
  createOpenApiKey,
  deleteOpenApiKey,
  listOpenApiEndpoints,
  listOpenApiKeys,
  rotateOpenApiKey,
  updateOpenApiKey,
  type OpenApiEndpoint,
  type OpenApiKey,
  type OpenApiScope,
  type OpenApiScopeInput,
} from '@/api/ai'

defineProps<{ embedded?: boolean }>()

interface TreeNode {
  key: string
  label: string
  description?: string
  endpoint?: OpenApiEndpoint
  children?: TreeNode[]
}

const { t } = useI18n()
const keys = ref<OpenApiKey[]>([])
const endpoints = ref<OpenApiEndpoint[]>([])
const editorVisible = ref(false)
const tokenVisible = ref(false)
const docsVisible = ref(false)
const saving = ref(false)
const token = ref('')
const treeRef = ref<any>(null)
const isMobile = ref(false)
const form = reactive({ id: '', name: '' })

const dialogWidth = computed(() => (isMobile.value ? '94%' : '560px'))
const docsWidth = computed(() => (isMobile.value ? '94%' : '720px'))

function scopeKey(scope: { kind: string; app_id: string | null; method: string }): string {
  return `${scope.kind}:${scope.app_id || ''}:${scope.method}`
}

function leafNode(endpoint: OpenApiEndpoint): TreeNode {
  return {
    key: scopeKey(endpoint),
    label: endpoint.name,
    description: endpoint.description,
    endpoint,
  }
}

const treeData = computed<TreeNode[]>(() => {
  const systemChildren = endpoints.value
    .filter(item => item.kind === 'system')
    .map(leafNode)
  const groups = new Map<string, TreeNode>()
  for (const endpoint of endpoints.value) {
    if (endpoint.kind !== 'app') continue
    const appId = endpoint.app_id || ''
    if (!groups.has(appId)) {
      groups.set(appId, {
        key: `app:${appId}`,
        label: endpoint.app_name || appId,
        children: [],
      })
    }
    groups.get(appId)!.children!.push(leafNode(endpoint))
  }
  const appNodes = Array.from(groups.values()).sort((a, b) => a.label.localeCompare(b.label))
  return [
    { key: 'system', label: t('aiOpen.systemGroup'), children: systemChildren },
    ...appNodes,
  ]
})

function scopeLabel(scope: Pick<OpenApiScope, 'kind' | 'app_name' | 'name'>): string {
  if (scope.kind === 'system') return `${t('aiOpen.systemGroup')} · ${scope.name}`
  return `${scope.app_name} · ${scope.name}`
}

function formatTime(value: string | null): string {
  if (!value) return t('aiOpen.keyNeverUsed')
  let raw = value.trim()
  if (/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(raw)) raw = `${raw.replace(' ', 'T')}Z`
  const date = new Date(raw)
  if (Number.isNaN(date.getTime())) return value
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`
}

function checkedEndpoints(): OpenApiEndpoint[] {
  const nodes = (treeRef.value?.getCheckedNodes?.() || []) as TreeNode[]
  return nodes.filter(node => node.endpoint).map(node => node.endpoint!)
}

function checkedScopeInputs(): OpenApiScopeInput[] {
  return checkedEndpoints().map(endpoint => ({
    kind: endpoint.kind,
    app_id: endpoint.app_id,
    method: endpoint.method,
  }))
}

async function load(): Promise<void> {
  try {
    const [endpointItems, keyItems] = await Promise.all([listOpenApiEndpoints(), listOpenApiKeys()])
    endpoints.value = endpointItems
    keys.value = keyItems
  } catch {}
}

function resetEditor(): void {
  form.id = ''
  form.name = ''
  treeRef.value?.setCheckedKeys?.([])
}

function openCreate(): void {
  resetEditor()
  editorVisible.value = true
  nextTick(() => treeRef.value?.setCheckedKeys?.([]))
}

function openEdit(key: OpenApiKey): void {
  form.id = key.id
  form.name = key.name
  editorVisible.value = true
  nextTick(() => treeRef.value?.setCheckedKeys?.(key.scopes.map(scope => scopeKey(scope))))
}

function showToken(value: string): void {
  token.value = value
  tokenVisible.value = true
}

async function save(): Promise<void> {
  const name = form.name.trim()
  if (!name) {
    ElMessage.warning(t('aiOpen.keyNameRequired'))
    return
  }
  const scopes = checkedScopeInputs()
  if (!scopes.length) {
    ElMessage.warning(t('aiOpen.keyScopeRequired'))
    return
  }
  saving.value = true
  try {
    if (form.id) {
      await updateOpenApiKey(form.id, { name, scopes })
      ElMessage.success(t('aiOpen.keySaved'))
    } else {
      const result = await createOpenApiKey(name, scopes)
      ElMessage.success(t('aiOpen.keyCreated'))
      showToken(result.token)
    }
    editorVisible.value = false
    await load()
  } catch {} finally {
    saving.value = false
  }
}

async function rotate(key: OpenApiKey): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.keyRotateConfirm'), t('common.confirm'), { type: 'warning' })
    const result = await rotateOpenApiKey(key.id)
    showToken(result.token)
    ElMessage.success(t('aiOpen.keyRotated'))
    await load()
  } catch {}
}

async function toggle(key: OpenApiKey): Promise<void> {
  try {
    await updateOpenApiKey(key.id, { enabled: !key.enabled })
    await load()
  } catch {}
}

async function remove(key: OpenApiKey): Promise<void> {
  try {
    await ElMessageBox.confirm(t('aiOpen.keyDeleteConfirm'), t('common.confirm'), { type: 'warning' })
    await deleteOpenApiKey(key.id)
    ElMessage.success(t('aiOpen.keyDeleted'))
    await load()
  } catch {}
}

async function copyToken(): Promise<void> {
  try {
    await navigator.clipboard.writeText(token.value)
  } catch {
    const textarea = document.createElement('textarea')
    textarea.value = token.value
    textarea.style.position = 'fixed'
    textarea.style.opacity = '0'
    document.body.appendChild(textarea)
    textarea.select()
    document.execCommand('copy')
    document.body.removeChild(textarea)
  }
  ElMessage.success(t('aiOpen.keyCopied'))
}

function syncViewport(): void {
  isMobile.value = window.innerWidth <= 768
}

onMounted(() => {
  syncViewport()
  window.addEventListener('resize', syncViewport)
  load()
})
</script>

<style scoped>
.key-page {
  padding-top: 8px;
}
.key-page.embedded {
  padding-top: 0;
}
.key-toolbar {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 18px;
}
.key-toolbar-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}
.key-docs {
  display: flex;
  flex-direction: column;
  gap: 18px;
  max-height: 62vh;
  overflow-y: auto;
  padding-right: 4px;
}
.key-docs section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.key-docs h4 {
  margin: 0;
  font-size: 14px;
}
.key-docs p {
  margin: 0;
  font-size: 13px;
  line-height: 1.7;
  color: var(--el-text-color-regular);
}
.doc-steps {
  margin: 0;
  padding-left: 20px;
  font-size: 13px;
  line-height: 1.9;
  color: var(--el-text-color-regular);
}
.doc-code {
  margin: 0;
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-primary);
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.doc-note {
  color: var(--el-text-color-secondary) !important;
  font-size: 12px !important;
}
.key-intro h3 {
  margin: 0 0 6px;
  font-size: 17px;
}
.key-intro p {
  margin: 0;
  color: var(--el-text-color-secondary);
  font-size: 13px;
  line-height: 1.6;
}
.key-empty {
  padding: 42px 16px;
  border: 1px dashed var(--el-border-color);
  border-radius: 12px;
  color: var(--el-text-color-secondary);
  text-align: center;
  font-size: 13px;
}
.key-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.key-card {
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 12px;
  padding: 15px 17px;
  background: var(--el-bg-color);
}
.key-card.disabled {
  opacity: 0.68;
}
.key-head,
.key-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
.key-title {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}
.key-name {
  font-size: 15px;
  font-weight: 650;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.key-prefix {
  color: var(--el-text-color-secondary);
  font-size: 12px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  white-space: nowrap;
}
.scope-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  margin: 12px 0;
}
.scope-empty {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.key-foot {
  margin-top: 2px;
}
.key-meta {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}
.key-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 10px;
}
.scope-tree-wrap {
  width: 100%;
  max-height: 360px;
  overflow: auto;
  padding: 8px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 10px;
  box-sizing: border-box;
}
.tree-node {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.tree-label {
  font-size: 13px;
}
.tree-desc {
  color: var(--el-text-color-secondary);
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.token-notice,
.token-hint {
  color: var(--el-text-color-secondary);
  font-size: 13px;
  line-height: 1.65;
}
.token-box {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px;
  border: 1px solid var(--el-border-color);
  border-radius: 10px;
  background: var(--el-fill-color-lighter);
}
.token-box code {
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  overflow-wrap: normal;
  white-space: nowrap;
  font-size: 12px;
}
@media (max-width: 768px) {
  .key-toolbar {
    flex-direction: column;
  }
  .key-toolbar-actions {
    width: 100%;
    justify-content: flex-end;
  }
  .key-head,
  .key-foot {
    align-items: flex-start;
    flex-direction: column;
  }
  .key-actions {
    justify-content: flex-start;
  }
  .token-box {
    align-items: stretch;
    flex-direction: column;
  }
}
</style>
