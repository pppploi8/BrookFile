<template>
  <div class="schedule-app">
    <header class="schedule-head">
      <nav class="tabs" role="tablist">
        <button
          class="tab-button"
          :class="{ active: activeTab === 'calendar' }"
          type="button"
          role="tab"
          :aria-selected="activeTab === 'calendar'"
          @click="switchTab('calendar')"
        >
          {{ t('tabCalendar') }}
        </button>
        <button
          class="tab-button"
          :class="{ active: activeTab === 'agenda' }"
          type="button"
          role="tab"
          :aria-selected="activeTab === 'agenda'"
          @click="switchTab('agenda')"
        >
          {{ t('tabAgenda') }}
        </button>
      </nav>

      <div class="head-actions">
        <span class="calendar-tag"><i class="tag-dot"></i>{{ t('calendarLabel') }}</span>
        <button class="new-event-button" type="button" @click="openCreate()">
          <el-icon><Plus /></el-icon>
          {{ t('newEvent') }}
        </button>
      </div>
    </header>

    <div class="app-body">
      <div v-if="bindingError" class="binding-state">
        <div class="binding-icon">▦</div>
        <p>{{ t('bindData') }}</p>
      </div>

      <template v-else-if="activeTab === 'calendar'">
        <section class="calendar-pane">
          <div class="month-bar">
            <h1>{{ monthLabel }}</h1>
            <div class="month-actions">
              <button class="month-button" type="button" :aria-label="t('previousMonth')" @click="goMonth(-1)">
                <el-icon><ArrowLeft /></el-icon>
              </button>
              <button class="today-button" type="button" @click="goToday">{{ t('today') }}</button>
              <button class="month-button" type="button" :aria-label="t('nextMonth')" @click="goMonth(1)">
                <el-icon><ArrowRight /></el-icon>
              </button>
            </div>
          </div>

          <CalendarGrid
            :cells="calendarCells"
            :weekdays="weekdays"
            :events-by-date="eventsByDate"
            :holidays="holidayMap"
            :selected-date="selectedDate"
            :today="today"
            @select="selectDay"
            @create="openCreate"
            @open="openEdit"
          />
        </section>

        <DayPanel
          :date="selectedDate"
          :events="dayEvents"
          :holiday="holidayMap[selectedDate]"
          @open="openEdit"
        />
      </template>

      <section v-else class="agenda-pane">
        <div class="agenda-head">
          <div>
            <h1>{{ fullDateTitle(selectedDate) }}</h1>
            <span class="agenda-range">{{ t('upcoming', { days: agendaDays }) }}</span>
          </div>
          <el-icon class="agenda-head-icon"><Calendar /></el-icon>
        </div>
        <div class="agenda-toolbar">
          <span class="agenda-filter">{{ t('tabAgenda') }} · {{ t('upcoming', { days: agendaDays }) }}</span>
        </div>
        <AgendaList :groups="agendaGroups" :holidays="holidayMap" @open="openEdit" />
      </section>
    </div>

    <EventDialog ref="dialogRef" @saved="refreshAll" @deleted="refreshAll" />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { ArrowLeft, ArrowRight, Calendar, Plus } from '@element-plus/icons-vue'
import CalendarGrid from './components/CalendarGrid.vue'
import DayPanel from './components/DayPanel.vue'
import AgendaList from './components/AgendaList.vue'
import EventDialog from './components/EventDialog.vue'
import { getHolidays, listOccurrences, type AgendaGroup, type HolidayDay, type Occurrence } from './api'
import { addMonths, dateKey, monthCells, monthRange, parseDateKey, rangeEnd, todayKey } from './date'
import { fullDateTitle, list, monthGroupTitle, monthTitle, t } from './i18n'

const activeTab = ref<'calendar' | 'agenda'>('calendar')
const today = todayKey()
const selectedDate = ref(today)
const initial = parseDateKey(today)
const viewYear = ref(initial.getFullYear())
const viewMonth = ref(initial.getMonth())
const monthOccurrences = ref<Occurrence[]>([])
const agendaOccurrences = ref<Occurrence[]>([])
const holidayMap = ref<Record<string, HolidayDay>>({})
const holidayLoadedYears = new Set<number>()
const holidayLoadingYears = new Set<number>()
const bindingError = ref(false)
const dialogRef = ref<any>(null)
const agendaDays = 120

let monthSeq = 0
let agendaSeq = 0

const calendarCells = computed(() => monthCells(viewYear.value, viewMonth.value))
const monthLabel = computed(() => monthTitle(viewYear.value, viewMonth.value))
const weekdays = computed(() => list('weekdays'))
const dayEvents = computed(() => eventsByDate.value.get(selectedDate.value) || [])

const eventsByDate = computed(() => {
  const map = new Map<string, Occurrence[]>()
  for (const item of monthOccurrences.value) {
    const existing = map.get(item.date)
    if (existing) existing.push(item)
    else map.set(item.date, [item])
  }
  return map
})

const agendaGroups = computed<AgendaGroup[]>(() => {
  const groups: AgendaGroup[] = []
  for (const item of agendaOccurrences.value) {
    const label = monthGroupTitle(item.date)
    const last = groups[groups.length - 1]
    if (last && last.label === label) last.items.push(item)
    else groups.push({ label, items: [item] })
  }
  return groups
})

function isMissingDir(error: any): boolean {
  return error && (error.fail_code === 'APP_NO_DATA_DIR' || error.message === 'APP_NO_DATA_DIR')
}

async function ensureHolidayYear(year: number): Promise<void> {
  if (holidayLoadedYears.has(year) || holidayLoadingYears.has(year)) return
  holidayLoadingYears.add(year)
  try {
    const days = await getHolidays(year)
    const next = { ...holidayMap.value }
    for (const day of days) next[day.date] = day
    holidayMap.value = next
    holidayLoadedYears.add(year)
  } catch {
  } finally {
    holidayLoadingYears.delete(year)
  }
}

function loadHolidayYears(start: string, end: string): void {
  const startYear = Number(start.slice(0, 4))
  const endYear = Number(end.slice(0, 4))
  for (let year = startYear; year <= endYear; year += 1) {
    if (year >= 1900 && year <= 2100) ensureHolidayYear(year)
  }
}

async function refreshMonth(): Promise<void> {
  const seq = ++monthSeq
  try {
    const range = monthRange(viewYear.value, viewMonth.value)
    loadHolidayYears(range.start, range.end)
    const items = await listOccurrences(range.start, range.end)
    if (seq === monthSeq) {
      monthOccurrences.value = items
      bindingError.value = false
    }
  } catch (error) {
    if (seq === monthSeq && isMissingDir(error)) bindingError.value = true
    else if (seq === monthSeq) ElMessage.error(t('loadFailed'))
  }
}

async function refreshAgenda(): Promise<void> {
  const seq = ++agendaSeq
  try {
    const start = selectedDate.value
    const end = rangeEnd(start, agendaDays)
    loadHolidayYears(start, end)
    const items = await listOccurrences(start, end)
    if (seq === agendaSeq) {
      agendaOccurrences.value = items
      bindingError.value = false
    }
  } catch (error) {
    if (seq === agendaSeq && isMissingDir(error)) bindingError.value = true
    else if (seq === agendaSeq) ElMessage.error(t('loadFailed'))
  }
}

async function refreshAll(): Promise<void> {
  await Promise.all([refreshMonth(), refreshAgenda()])
}

function switchTab(tab: 'calendar' | 'agenda'): void {
  activeTab.value = tab
  if (tab === 'agenda') refreshAgenda()
}

function goMonth(offset: number): void {
  const next = addMonths(new Date(viewYear.value, viewMonth.value, 1), offset)
  viewYear.value = next.getFullYear()
  viewMonth.value = next.getMonth()
  const selected = parseDateKey(selectedDate.value)
  if (selected.getFullYear() !== viewYear.value || selected.getMonth() !== viewMonth.value) {
    selectedDate.value = dateKey(new Date(viewYear.value, viewMonth.value, 1))
  }
}

function goToday(): void {
  const current = parseDateKey(today)
  viewYear.value = current.getFullYear()
  viewMonth.value = current.getMonth()
  selectedDate.value = today
}

function selectDay(date: string): void {
  selectedDate.value = date
  const selected = parseDateKey(date)
  if (selected.getFullYear() !== viewYear.value || selected.getMonth() !== viewMonth.value) {
    viewYear.value = selected.getFullYear()
    viewMonth.value = selected.getMonth()
  }
}

function openCreate(date?: string): void {
  dialogRef.value?.openCreate(date || selectedDate.value)
}

function openEdit(id: string): void {
  dialogRef.value?.openEdit(id)
}

onMounted(refreshAll)

watch([viewYear, viewMonth], refreshMonth)
watch(selectedDate, refreshAgenda)
</script>

<style scoped>
.schedule-app {
  display: flex;
  width: 100%;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
  background: var(--el-bg-color-page);
  color: var(--el-text-color-primary);
}

.schedule-head {
  display: flex;
  flex: 0 0 56px;
  align-items: center;
  justify-content: space-between;
  padding: 0 24px;
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
}

.tabs {
  display: flex;
  height: 100%;
  gap: 26px;
}

.tab-button {
  position: relative;
  border: 0;
  background: transparent;
  color: var(--el-text-color-secondary);
  font-size: 14px;
  cursor: pointer;
}

.tab-button.active {
  color: var(--el-text-color-primary);
  font-weight: 600;
}

.tab-button.active::after {
  position: absolute;
  right: 0;
  bottom: 0;
  left: 0;
  height: 2px;
  border-radius: 2px;
  background: var(--el-color-primary);
  content: '';
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 18px;
}

.calendar-tag {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--el-text-color-secondary);
  font-size: 13px;
}

.tag-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--el-color-primary);
}

.new-event-button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 7px 13px;
  border: 0;
  border-radius: 5px;
  background: var(--el-color-primary);
  color: #fff;
  font-size: 13px;
  cursor: pointer;
}

.new-event-button:hover {
  background: var(--el-color-primary-light-3);
}

.app-body {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.calendar-pane {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  padding: 0 20px 16px;
}

.month-bar {
  display: flex;
  flex: 0 0 64px;
  align-items: center;
  justify-content: space-between;
}

.month-bar h1 {
  margin: 0;
  font-size: 28px;
  font-weight: 500;
  letter-spacing: -0.02em;
}

.month-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.month-button,
.today-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--el-border-color);
  border-radius: 4px;
  background: var(--el-bg-color);
  color: var(--el-text-color-primary);
  font-size: 12px;
  cursor: pointer;
}

.month-button {
  width: 32px;
  padding: 0;
}

.month-button:hover,
.today-button:hover {
  border-color: var(--el-color-primary);
  color: var(--el-color-primary);
}

.agenda-pane {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  padding: 0 20px;
}

.agenda-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  padding: 22px 0 8px;
}

.agenda-head h1 {
  margin: 0;
  font-size: 26px;
  font-weight: 500;
  letter-spacing: -0.02em;
}

.agenda-range {
  display: inline-block;
  margin-top: 4px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.agenda-head-icon {
  margin-top: 8px;
  color: var(--el-text-color-placeholder);
  font-size: 22px;
}

.agenda-toolbar {
  display: flex;
  flex: 0 0 38px;
  align-items: center;
  border-bottom: 1px solid var(--el-border-color-lighter);
}

.agenda-filter {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.binding-state {
  display: flex;
  flex: 1;
  align-items: center;
  justify-content: center;
  flex-direction: column;
  gap: 10px;
  color: var(--el-text-color-secondary);
  text-align: center;
}

.binding-icon {
  color: var(--el-text-color-placeholder);
  font-size: 38px;
}

@media (max-width: 900px) {
  .schedule-head {
    padding: 0 14px;
  }

  .calendar-tag {
    display: none;
  }

  .calendar-pane {
    flex: 0 0 auto;
    padding: 0 8px 8px;
  }

  .month-bar {
    flex-basis: 50px;
  }

  .month-bar h1 {
    font-size: 22px;
  }

  .app-body {
    flex-direction: column;
    overflow-y: auto;
  }

  .agenda-pane {
    flex: 0 0 auto;
    padding: 0 10px;
  }

  .agenda-head h1 {
    font-size: 20px;
  }
}
</style>
