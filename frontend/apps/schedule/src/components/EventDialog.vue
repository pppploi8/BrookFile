<template>
  <Teleport to="body">
    <transition name="dialog-fade">
      <div v-if="visible" class="modal-layer" @click.self="close">
        <div class="event-dialog" role="dialog" aria-modal="true">
          <div class="dialog-head">
            <h2>{{ editing ? t('editEvent') : t('newEvent') }}</h2>
            <button class="icon-button" type="button" :aria-label="t('cancel')" @click="close">
              <el-icon><Close /></el-icon>
            </button>
          </div>

          <div class="dialog-body">
            <div class="form-row">
              <label class="form-label">{{ t('subject') }}</label>
              <el-input
                v-model="form.title"
                class="form-control"
                maxlength="200"
                :placeholder="t('subjectPlaceholder')"
                @keyup.enter="save"
              />
            </div>

            <div class="form-row">
              <label class="form-label">{{ t('start') }}</label>
              <div class="start-fields">
                <el-date-picker
                  v-model="form.date"
                  type="date"
                  value-format="YYYY-MM-DD"
                  format="YYYY-MM-DD"
                  :clearable="false"
                  class="date-control"
                  :style="{ width: '100%' }"
                />
                <el-time-select
                  v-model="form.time"
                  class="time-control"
                  start="00:00"
                  end="23:30"
                  step="00:30"
                  :clearable="false"
                  :disabled="form.all_day"
                />
              </div>
            </div>

            <div class="form-row">
              <label class="form-label">{{ t('duration') }}</label>
              <el-select v-model="form.duration" class="form-control" :disabled="form.all_day">
                <el-option
                  v-for="option in durationOptions"
                  :key="option.value"
                  :label="option.label"
                  :value="option.value"
                />
              </el-select>
            </div>

            <div class="form-row compact-row">
              <label class="form-label"></label>
              <div class="check-line">
                <el-checkbox v-model="form.all_day" @change="onAllDayChange">{{ t('allDay') }}</el-checkbox>
                <span v-if="!form.all_day && endsAt" class="ends-at">{{ t('endsAt', { time: endsAt }) }}</span>
              </div>
            </div>

            <div class="form-row">
              <label class="form-label">{{ t('reminder') }}</label>
              <div v-if="form.all_day" class="all-day-reminder">
                <el-checkbox v-model="form.reminderEnabled" class="reminder-toggle">
                  {{ t('reminderEnabled') }}
                </el-checkbox>
                <template v-if="form.reminderEnabled">
                  <el-select v-model="form.reminderDay" class="reminder-day">
                    <el-option :value="0" :label="t('reminderSameDay')" />
                    <el-option :value="-1" :label="t('reminderPrevDay')" />
                  </el-select>
                  <el-time-picker
                    v-model="form.reminderTime"
                    class="reminder-time"
                    format="HH:mm"
                    value-format="HH:mm"
                    :clearable="false"
                  />
                </template>
                <span v-else class="reminder-off">{{ t('reminderNone') }}</span>
              </div>
              <el-select v-else v-model="form.reminder" class="form-control">
                <el-option
                  v-for="option in reminderOptions"
                  :key="option.value"
                  :label="option.label"
                  :value="option.value"
                />
              </el-select>
            </div>

            <div class="form-row">
              <label class="form-label">{{ t('repeat') }}</label>
              <div class="repeat-wrap">
                <el-select v-model="form.repeat" class="form-control">
                  <el-option
                    v-for="option in repeatOptions"
                    :key="option.value"
                    :label="option.label"
                    :value="option.value"
                  />
                </el-select>
                <p v-if="editing && form.repeat !== 'none'" class="form-hint">{{ t('seriesHint') }}</p>
              </div>
            </div>

            <div class="form-row">
              <label class="form-label">{{ t('location') }}</label>
              <el-input
                v-model="form.location"
                class="form-control"
                maxlength="200"
                :prefix-icon="Location"
                :placeholder="t('locationPlaceholder')"
              />
            </div>

            <div class="form-row description-row">
              <label class="form-label">{{ t('description') }}</label>
              <el-input
                v-model="form.description"
                class="form-control"
                type="textarea"
                :rows="3"
                maxlength="1000"
                :placeholder="t('descriptionPlaceholder')"
              />
            </div>
          </div>

          <div class="dialog-foot">
            <el-button
              v-if="editing"
              text
              type="danger"
              :disabled="saving"
              @click="remove"
            >
              <el-icon><Delete /></el-icon>
              {{ t('delete') }}
            </el-button>
            <span v-else></span>
            <div class="dialog-actions">
              <el-button :disabled="saving" @click="close">{{ t('cancel') }}</el-button>
              <el-button type="primary" :loading="saving" @click="save">{{ t('save') }}</el-button>
            </div>
          </div>
        </div>
      </div>
    </transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Close, Delete, Location } from '@element-plus/icons-vue'
import { deleteEvent, getEvent, saveEvent } from '../api'
import { nextHalfHour, parseDateKey, timeLabel, todayKey } from '../date'
import { t } from '../i18n'

interface EventForm {
  id: string
  title: string
  date: string
  time: string
  duration: number
  all_day: boolean
  repeat: string
  reminder: number
  reminderEnabled: boolean
  reminderDay: number
  reminderTime: string
  location: string
  description: string
}

const visible = ref(false)
const saving = ref(false)
const editing = ref(false)
const form = reactive<EventForm>({
  id: '',
  title: '',
  date: todayKey(),
  time: nextHalfHour(),
  duration: 60,
  all_day: false,
  repeat: 'none',
  reminder: 15,
  reminderEnabled: false,
  reminderDay: 0,
  reminderTime: '09:00',
  location: '',
  description: '',
})

const emit = defineEmits<{
  saved: [id: string]
  deleted: []
}>()

const durationValues = [15, 30, 45, 60, 90, 120, 180, 240, 480, 720, 1440]
const durationOptions = computed(() =>
  durationValues.map(value => ({ value, label: t(`duration${value}`) }))
)

const reminderOptions = computed(() => [
  { value: -1, label: t('reminderNone') },
  { value: 0, label: t('reminderAtStart') },
  { value: 5, label: t('reminder5') },
  { value: 10, label: t('reminder10') },
  { value: 15, label: t('reminder15') },
  { value: 30, label: t('reminder30') },
  { value: 60, label: t('reminder60') },
  { value: 120, label: t('reminder120') },
  { value: 1440, label: t('reminder1440') },
])

const repeatOptions = computed(() => [
  { value: 'none', label: t('repeatNever') },
  { value: 'daily', label: t('repeatDaily') },
  { value: 'weekly', label: t('repeatWeekly') },
  { value: 'monthly', label: t('repeatMonthly') },
  { value: 'yearly', label: t('repeatYearly') },
])

const endsAt = computed(() => {
  if (form.all_day || !form.date || !form.time) return ''
  const date = parseDateKey(form.date)
  const [hours, minutes] = form.time.split(':').map(Number)
  const end = new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate(),
    hours || 0,
    (minutes || 0) + form.duration
  )
  return timeLabel(end)
})

function openCreate(date?: string): void {
  const day = date || todayKey()
  form.id = ''
  form.title = ''
  form.date = day
  form.time = day === todayKey() ? nextHalfHour() : '09:00'
  form.duration = 60
  form.all_day = false
  form.repeat = 'none'
  form.reminder = 15
  form.reminderEnabled = false
  form.reminderDay = 0
  form.reminderTime = '09:00'
  form.location = ''
  form.description = ''
  editing.value = false
  visible.value = true
}

async function openEdit(id: string): Promise<void> {
  try {
    const event = await getEvent(id)
    const parts = event.start.split(' ')
    form.id = event.id
    form.title = event.title
    form.date = parts[0] || todayKey()
    form.time = parts[1] || '09:00'
    form.duration = event.duration || 60
    form.all_day = !!event.all_day
    form.repeat = event.repeat || 'none'
    form.reminder = event.reminder
    form.reminderEnabled = event.all_day ? event.reminder >= 0 : false
    form.reminderDay = event.all_day && (event.reminder === 1440 || event.reminder_day === -1) ? -1 : 0
    form.reminderTime = event.reminder_time || '09:00'
    form.location = event.location || ''
    form.description = event.description || ''
    editing.value = true
    visible.value = true
  } catch {
    ElMessage.error(t('loadFailed'))
  }
}

function onAllDayChange(value: boolean | string | number): void {
  if (value) {
    form.duration = 1440
    form.time = '00:00'
    form.reminderEnabled = true
    if (form.reminderDay !== -1) form.reminderDay = 0
    if (!form.reminderTime) form.reminderTime = '09:00'
  } else {
    if (form.duration === 1440) form.duration = 60
    if (form.time === '00:00') form.time = '09:00'
    if (form.reminder <= 0) form.reminder = 15
    form.reminderEnabled = false
  }
}

function close(): void {
  if (saving.value) return
  visible.value = false
}

async function save(): Promise<void> {
  if (!form.title.trim()) {
    ElMessage.warning(t('titleRequired'))
    return
  }
  saving.value = true
  try {
    const id = await saveEvent({
      id: form.id || undefined,
      title: form.title.trim(),
      start: form.all_day ? form.date : `${form.date} ${form.time || '09:00'}`,
      duration: form.all_day ? 1440 : form.duration,
      all_day: form.all_day,
      repeat: form.repeat,
      reminder: form.all_day ? (form.reminderEnabled ? 0 : -1) : form.reminder,
      reminder_day: form.all_day && form.reminderEnabled ? form.reminderDay : 0,
      reminder_time: form.all_day && form.reminderEnabled ? (form.reminderTime || '09:00') : '',
      location: form.location.trim(),
      description: form.description.trim(),
    })
    ElMessage.success(t('saved'))
    visible.value = false
    emit('saved', id)
  } catch {
    ElMessage.error(t('saveFailed'))
  } finally {
    saving.value = false
  }
}

async function remove(): Promise<void> {
  try {
    await ElMessageBox.confirm(t('deleteConfirm'), t('deleteTitle'), {
      type: 'warning',
      confirmButtonText: t('delete'),
      cancelButtonText: t('cancel'),
    })
  } catch {
    return
  }
  saving.value = true
  try {
    await deleteEvent(form.id)
    ElMessage.success(t('deleted'))
    visible.value = false
    emit('deleted')
  } catch {
    ElMessage.error(t('deleteFailed'))
  } finally {
    saving.value = false
  }
}

defineExpose({ openCreate, openEdit })
</script>

<style scoped>
.modal-layer {
  position: fixed;
  inset: 0;
  z-index: 1200;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: rgba(0, 0, 0, 0.38);
}

.event-dialog {
  display: flex;
  width: min(620px, 100%);
  max-height: min(90vh, 760px);
  flex-direction: column;
  border-radius: 12px;
  background: var(--el-bg-color-overlay);
  box-shadow: 0 18px 60px rgba(0, 0, 0, 0.2);
  color: var(--el-text-color-primary);
}

.dialog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 20px 24px 8px;
}

.dialog-head h2 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}

.icon-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--el-text-color-secondary);
  cursor: pointer;
}

.icon-button:hover {
  background: var(--el-fill-color-light);
}

.dialog-body {
  display: flex;
  overflow: auto;
  flex: 1;
  flex-direction: column;
  gap: 14px;
  padding: 10px 24px 18px;
}

.form-row {
  display: flex;
  flex: 0 0 auto;
  align-items: flex-start;
  gap: 14px;
  min-height: 34px;
}

.form-label {
  flex: 0 0 62px;
  padding-top: 7px;
  color: var(--el-text-color-regular);
  font-size: 13px;
}

.form-control {
  flex: 1;
  min-width: 0;
}

.start-fields {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 118px;
  flex: 1;
  min-width: 0;
  gap: 10px;
}

.date-control {
  width: 100%;
  min-width: 0;
  --el-date-editor-width: 100%;
}

.time-control {
  width: 100%;
  min-width: 0;
}

.compact-row {
  margin-top: -6px;
}

.check-line {
  display: flex;
  align-items: center;
  gap: 14px;
  min-height: 26px;
}

.ends-at {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.repeat-wrap {
  flex: 1;
  min-width: 0;
}

.form-hint {
  margin: 5px 0 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.all-day-reminder {
  display: flex;
  flex: 1;
  min-width: 0;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  min-height: 32px;
}

.reminder-toggle {
  margin-right: 2px;
}

.reminder-day {
  width: 120px;
}

.reminder-time {
  width: 130px;
}

.reminder-off {
  color: var(--el-text-color-secondary);
  font-size: 13px;
}

.description-row {
  margin-top: 2px;
}

.dialog-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 24px 20px;
  border-top: 1px solid var(--el-border-color-lighter);
}

.dialog-actions {
  display: flex;
  gap: 10px;
}

.dialog-fade-enter-active,
.dialog-fade-leave-active {
  transition: opacity 0.16s ease;
}

.dialog-fade-enter-from,
.dialog-fade-leave-to {
  opacity: 0;
}

@media (max-width: 620px) {
  .modal-layer {
    padding: 0;
    align-items: flex-end;
  }

  .event-dialog {
    width: 100%;
    max-height: 92vh;
    border-radius: 12px 12px 0 0;
  }

  .form-row {
    gap: 6px;
  }

  .form-label {
    flex-basis: 54px;
  }

  .start-fields {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }

  .date-control,
  .time-control {
    width: 100%;
  }
}
</style>
