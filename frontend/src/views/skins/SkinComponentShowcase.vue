<template>
  <div class="skin-showcase">
    <div class="showcase-head">
      <div>
        <h2 class="showcase-title">{{ t('skin.showcase.title') }}</h2>
        <p class="showcase-subtitle">{{ t('skin.showcase.subtitle') }}</p>
      </div>
      <el-tag type="primary" effect="plain">{{ t('skin.showcase.tag') }}</el-tag>
    </div>

    <div class="showcase-grid">
      <section class="showcase-card">
        <h3 class="card-title">{{ t('skin.showcase.buttons') }}</h3>
        <div class="row-wrap">
          <el-button type="primary">{{ t('common.confirm') }}</el-button>
          <el-button>{{ t('common.cancel') }}</el-button>
          <el-button type="danger" plain>{{ t('common.delete') }}</el-button>
          <el-button type="primary" plain>{{ t('common.edit') }}</el-button>
          <el-button text>{{ t('common.submit') }}</el-button>
          <el-button type="primary" loading>{{ t('common.save') }}</el-button>
          <el-button disabled>{{ t('common.close') }}</el-button>
        </div>
        <div class="row-wrap">
          <el-button-group>
            <el-button>{{ t('common.edit') }}</el-button>
            <el-button>{{ t('common.add') }}</el-button>
            <el-button type="primary">{{ t('common.save') }}</el-button>
          </el-button-group>
          <el-link type="primary" :underline="false">{{ t('skin.showcase.linkPrimary') }}</el-link>
          <el-link type="danger" :underline="false">{{ t('skin.showcase.linkDanger') }}</el-link>
        </div>
        <div class="row-wrap">
          <el-dropdown trigger="click">
            <el-button>
              {{ t('skin.showcase.dropdownAction') }}
              <el-icon class="el-icon--right"><ArrowDown /></el-icon>
            </el-button>
            <template #dropdown>
              <el-dropdown-menu>
                <el-dropdown-item>{{ t('common.edit') }}</el-dropdown-item>
                <el-dropdown-item>{{ t('skin.showcase.duplicate') }}</el-dropdown-item>
                <el-dropdown-item divided>{{ t('common.delete') }}</el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
          <el-tooltip :content="t('skin.showcase.hoverMe')" placement="top">
            <el-button>{{ t('skin.showcase.hoverMe') }}</el-button>
          </el-tooltip>
          <el-popover placement="bottom" trigger="click" :width="220">
            <template #reference>
              <el-button>{{ t('skin.showcase.clickPopover') }}</el-button>
            </template>
            <div class="popover-body">{{ t('skin.showcase.popoverBody') }}</div>
          </el-popover>
        </div>
      </section>

      <section class="showcase-card">
        <h3 class="card-title">{{ t('skin.showcase.forms') }}</h3>
        <el-form label-position="top" class="demo-form">
          <div class="form-grid">
            <el-form-item :label="t('skin.showcase.input')">
              <el-input v-model="form.text" clearable :placeholder="t('skin.showcase.inputPlaceholder')" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.inputNumber')">
              <el-input-number v-model="form.number" :min="1" :max="99" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.select')">
              <el-select v-model="form.select" :placeholder="t('skin.showcase.selectPlaceholder')">
                <el-option :label="t('skin.showcase.optionA')" value="a" />
                <el-option :label="t('skin.showcase.optionB')" value="b" />
                <el-option :label="t('skin.showcase.optionC')" value="c" />
              </el-select>
            </el-form-item>
            <el-form-item :label="t('skin.showcase.treeSelect')">
              <el-tree-select v-model="form.tree" :data="treeData" :props="{ label: 'label', children: 'children' }" node-key="id" default-expand-all />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.datePicker')">
              <el-date-picker v-model="form.date" type="date" :placeholder="t('skin.showcase.datePlaceholder')" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.timePicker')">
              <el-time-picker v-model="form.time" :placeholder="t('skin.showcase.timePlaceholder')" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.timeSelect')">
              <el-time-select v-model="form.timeSelect" start="08:00" step="00:30" end="18:00" :placeholder="t('skin.showcase.timePlaceholder')" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.switch')">
              <el-switch v-model="form.switchValue" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.slider')">
              <el-slider v-model="form.slider" :show-input="false" />
            </el-form-item>
            <el-form-item :label="t('skin.showcase.radio')">
              <el-radio-group v-model="form.radio">
                <el-radio value="one">{{ t('skin.showcase.radioOne') }}</el-radio>
                <el-radio value="two">{{ t('skin.showcase.radioTwo') }}</el-radio>
              </el-radio-group>
            </el-form-item>
            <el-form-item :label="t('skin.showcase.radioButton')">
              <el-radio-group v-model="form.radioButton">
                <el-radio-button value="a">{{ t('skin.showcase.optionA') }}</el-radio-button>
                <el-radio-button value="b">{{ t('skin.showcase.optionB') }}</el-radio-button>
                <el-radio-button value="c">{{ t('skin.showcase.optionC') }}</el-radio-button>
              </el-radio-group>
            </el-form-item>
            <el-form-item :label="t('skin.showcase.checkbox')">
              <el-checkbox-group v-model="form.checks">
                <el-checkbox value="a">{{ t('skin.showcase.optionA') }}</el-checkbox>
                <el-checkbox value="b">{{ t('skin.showcase.optionB') }}</el-checkbox>
                <el-checkbox value="c">{{ t('skin.showcase.optionC') }}</el-checkbox>
              </el-checkbox-group>
            </el-form-item>
          </div>
        </el-form>
      </section>

      <section class="showcase-card showcase-card--wide">
        <h3 class="card-title">{{ t('skin.showcase.data') }}</h3>
        <div class="data-layout">
          <div class="data-table">
            <el-table :data="tableData" size="small" border>
              <el-table-column prop="name" :label="t('skin.showcase.tableName')" min-width="160" />
              <el-table-column prop="status" :label="t('skin.showcase.tableStatus')" width="120">
                <template #default="{ row }">
                  <el-tag :type="row.type" size="small">{{ row.status }}</el-tag>
                </template>
              </el-table-column>
              <el-table-column prop="size" :label="t('skin.showcase.tableSize')" width="100" />
            </el-table>
            <div class="row-wrap">
              <el-tag>{{ t('skin.showcase.tagDefault') }}</el-tag>
              <el-tag type="primary">{{ t('skin.showcase.tagPrimary') }}</el-tag>
              <el-tag type="success">{{ t('skin.showcase.tagSuccess') }}</el-tag>
              <el-tag type="warning">{{ t('skin.showcase.tagWarning') }}</el-tag>
              <el-tag type="danger">{{ t('skin.showcase.tagDanger') }}</el-tag>
              <el-tag type="info">{{ t('skin.showcase.tagInfo') }}</el-tag>
            </div>
            <div class="progress-row">
              <el-progress :percentage="42" />
              <el-progress :percentage="68" status="success" />
              <el-progress :percentage="26" status="warning" />
              <el-progress :percentage="86" status="exception" />
            </div>
            <div class="row-wrap avatar-row">
              <el-avatar :size="36">BF</el-avatar>
              <el-avatar :size="36">A</el-avatar>
              <el-pagination background layout="prev, pager, next" :total="50" :page-size="10" :current-page="2" />
            </div>
          </div>

          <div class="data-side">
            <el-breadcrumb separator="/">
              <el-breadcrumb-item>{{ t('skin.showcase.breadcrumbHome') }}</el-breadcrumb-item>
              <el-breadcrumb-item>{{ t('skin.showcase.breadcrumbFiles') }}</el-breadcrumb-item>
              <el-breadcrumb-item>{{ t('skin.showcase.breadcrumbDetail') }}</el-breadcrumb-item>
            </el-breadcrumb>
            <el-divider />
            <el-steps :active="1" finish-status="success" simple>
              <el-step :title="t('skin.showcase.stepDone')" />
              <el-step :title="t('skin.showcase.stepActive')" />
              <el-step :title="t('skin.showcase.stepWait')" />
            </el-steps>
            <el-tree :data="treeData" :props="{ label: 'label', children: 'children' }" node-key="id" default-expand-all />
            <el-empty :image-size="56" :description="t('skin.showcase.emptyDesc')" />
          </div>
        </div>
      </section>

      <section class="showcase-card">
        <h3 class="card-title">{{ t('skin.showcase.feedback') }}</h3>
        <div class="alert-stack">
          <el-alert :title="t('skin.showcase.alertInfo')" type="info" :closable="false" show-icon />
          <el-alert :title="t('skin.showcase.alertSuccess')" type="success" :closable="false" show-icon />
          <el-alert :title="t('skin.showcase.alertWarning')" type="warning" :closable="false" show-icon />
          <el-alert :title="t('skin.showcase.alertError')" type="error" :closable="false" show-icon />
        </div>
        <el-result icon="success" :title="t('skin.showcase.resultTitle')" :sub-title="t('skin.showcase.resultDesc')">
          <template #extra>
            <el-button type="primary" size="small">{{ t('common.confirm') }}</el-button>
          </template>
        </el-result>
      </section>

      <section class="showcase-card">
        <h3 class="card-title">{{ t('skin.showcase.overlays') }}</h3>
        <p class="card-hint">{{ t('skin.showcase.overlayHint') }}</p>
        <div class="row-wrap">
          <el-button type="primary" @click="dialogVisible = true">{{ t('skin.showcase.openDialog') }}</el-button>
          <el-button @click="drawerVisible = true">{{ t('skin.showcase.openDrawer') }}</el-button>
          <el-button @click="openMessageBox">{{ t('skin.showcase.openMessageBox') }}</el-button>
          <el-button @click="openMessage">{{ t('skin.showcase.openMessage') }}</el-button>
        </div>
        <div class="inventory-block">
          <div class="inventory-title">{{ t('skin.showcase.serviceComponents') }}</div>
          <div class="chip-row">
            <el-tag v-for="name in serviceComponents" :key="name" size="small" effect="plain">{{ name }}</el-tag>
          </div>
        </div>
      </section>

      <section class="showcase-card showcase-card--wide">
        <h3 class="card-title">{{ t('skin.showcase.inventory') }}</h3>
        <div class="inventory-grid">
          <div class="inventory-block">
            <div class="inventory-title">{{ t('skin.showcase.system') }}</div>
            <div class="chip-row">
              <el-tag v-for="name in systemComponents" :key="name" size="small" effect="plain">{{ name }}</el-tag>
            </div>
          </div>
          <div class="inventory-block">
            <div class="inventory-title">{{ t('skin.showcase.builtin') }}</div>
            <p class="card-hint">{{ t('skin.showcase.builtinHint') }}</p>
            <div v-for="group in builtinGroups" :key="group.label" class="builtin-group">
              <div class="builtin-label">{{ group.label }}</div>
              <div class="chip-row">
                <el-tag v-if="!group.components.length" size="small" effect="plain">{{ t('skin.showcase.builtinNone') }}</el-tag>
                <el-tag v-for="name in group.components" :key="name" size="small" effect="plain">{{ name }}</el-tag>
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>

    <el-dialog v-model="dialogVisible" :title="t('skin.showcase.dialogTitle')" width="420px">
      <p class="dialog-body">{{ t('skin.showcase.dialogBody') }}</p>
      <template #footer>
        <el-button @click="dialogVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" @click="dialogVisible = false">{{ t('common.confirm') }}</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawerVisible" :title="t('skin.showcase.drawerTitle')" size="360px">
      <p class="dialog-body">{{ t('skin.showcase.drawerBody') }}</p>
      <el-button type="primary" @click="drawerVisible = false">{{ t('common.close') }}</el-button>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { ArrowDown } from '@element-plus/icons-vue'

const { t } = useI18n()

const form = reactive({
  text: '',
  number: 7,
  select: 'a',
  tree: 11,
  date: new Date(2026, 11, 18),
  time: new Date(2026, 11, 18, 12, 15),
  timeSelect: '09:00',
  switchValue: true,
  slider: 42,
  radio: 'one',
  radioButton: 'a',
  checks: ['a'],
})

const dialogVisible = ref(false)
const drawerVisible = ref(false)

const treeData = computed(() => [
  {
    id: 1,
    label: t('skin.showcase.treeRoot'),
    children: [
      { id: 11, label: t('skin.showcase.treeChildA') },
      { id: 12, label: t('skin.showcase.treeChildB') },
    ],
  },
])

const tableData = computed(() => [
  { name: 'BrookFile-1.0.tar.gz', status: t('skin.showcase.statusSuccess'), type: 'success' as const, size: '84 MB' },
  { name: 'Ubuntu-20.04.iso', status: t('skin.showcase.statusPending'), type: 'warning' as const, size: '2.1 GB' },
  { name: 'failed-download.zip', status: t('skin.showcase.statusError'), type: 'danger' as const, size: '12 MB' },
])

const systemComponents = [
  'el-alert', 'el-avatar', 'el-breadcrumb', 'el-breadcrumb-item', 'el-button', 'el-button-group',
  'el-checkbox', 'el-checkbox-group', 'el-date-picker', 'el-dialog', 'el-divider', 'el-drawer',
  'el-dropdown', 'el-dropdown-item', 'el-dropdown-menu', 'el-empty', 'el-form', 'el-form-item',
  'el-icon', 'el-image-viewer', 'el-input', 'el-input-number', 'el-link', 'el-option', 'el-pagination',
  'el-popover', 'el-progress', 'el-radio', 'el-radio-button', 'el-radio-group', 'el-result', 'el-select',
  'el-slider', 'el-step', 'el-steps', 'el-switch', 'el-table', 'el-table-column', 'el-tab-pane',
  'el-tabs', 'el-tag', 'el-time-picker', 'el-tooltip', 'el-tree', 'el-tree-select',
]

const serviceComponents = ['ElMessage', 'ElMessageBox']

const builtinGroups = computed(() => [
  {
    label: t('skin.showcase.builtinDownloads'),
    components: ['el-alert', 'el-button', 'el-checkbox', 'el-dialog', 'el-empty', 'el-icon', 'el-input', 'el-progress', 'el-radio-button', 'el-radio-group', 'el-tag'],
  },
  {
    label: t('skin.showcase.builtinSchedule'),
    components: ['el-button', 'el-checkbox', 'el-date-picker', 'el-icon', 'el-input', 'el-option', 'el-select', 'el-time-picker', 'el-time-select'],
  },
  {
    label: t('skin.showcase.builtinVideos'),
    components: ['el-alert', 'el-button', 'el-button-group', 'el-dialog', 'el-empty', 'el-icon', 'el-input', 'el-option', 'el-progress', 'el-select', 'el-slider', 'el-switch'],
  },
  {
    label: t('skin.showcase.builtinOthers'),
    components: [],
  },
])

function openMessageBox(): void {
  ElMessageBox.alert(t('skin.showcase.boxBody'), t('skin.showcase.boxTitle'), {
    confirmButtonText: t('common.confirm'),
  }).catch(() => {})
}

function openMessage(): void {
  ElMessage.success(t('skin.showcase.messageText'))
}
</script>

<style scoped>
.skin-showcase {
  height: 100%;
  overflow-y: auto;
  padding: 20px 24px 28px;
  background: var(--el-bg-color-page);
  color: var(--el-text-color-primary);
}

.showcase-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
}

.showcase-title {
  margin: 0 0 4px;
  font-size: 20px;
  font-weight: 700;
  color: var(--el-text-color-primary);
}

.showcase-subtitle {
  margin: 0;
  font-size: 12px;
  line-height: 1.55;
  color: var(--el-text-color-secondary);
}

.showcase-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
}

.showcase-card {
  min-width: 0;
  padding: 16px;
  border-radius: 12px;
  border: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.04);
}

.showcase-card--wide {
  grid-column: 1 / -1;
}

.card-title {
  margin: 0 0 12px;
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.card-hint {
  margin: 0 0 10px;
  font-size: 12px;
  line-height: 1.55;
  color: var(--el-text-color-secondary);
}

.row-wrap {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
}

.row-wrap:last-child {
  margin-bottom: 0;
}

.popover-body,
.dialog-body {
  font-size: 13px;
  line-height: 1.55;
  color: var(--el-text-color-regular);
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 4px 16px;
}

.demo-form {
  width: 100%;
}

.data-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.25fr) minmax(240px, 0.75fr);
  gap: 18px;
}

.data-table {
  min-width: 0;
}

.data-side {
  min-width: 0;
  padding: 12px;
  border-radius: 10px;
  border: 1px solid var(--el-border-color-lighter);
  background: var(--el-fill-color-extra-light);
}

.progress-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
  margin: 12px 0;
}

.avatar-row {
  margin-top: 4px;
}

.alert-stack {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-bottom: 8px;
}

.inventory-block {
  min-width: 0;
}

.inventory-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 18px;
}

.inventory-title {
  margin-bottom: 8px;
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.chip-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.builtin-group {
  margin-top: 10px;
}

.builtin-label {
  margin-bottom: 6px;
  font-size: 12px;
  color: var(--el-text-color-secondary);
}

@media (max-width: 860px) {
  .showcase-grid,
  .data-layout,
  .inventory-grid,
  .form-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>