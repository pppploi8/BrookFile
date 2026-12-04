<template>
  <div class="calendar-shell">
    <div class="weekday-row">
      <div v-for="weekday in weekdays" :key="weekday" class="weekday-cell">{{ weekday }}</div>
    </div>
    <div class="calendar-grid">
      <div
        v-for="cell in cells"
        :key="cell.date"
        class="day-cell"
        :class="{ outside: !cell.inMonth, selected: cell.date === selectedDate, today: cell.date === today, rest: isRestDay(cell.date) }"
        role="button"
        tabindex="0"
        @click="emit('select', cell.date)"
        @dblclick.stop="emit('create', cell.date)"
        @keydown.enter="emit('select', cell.date)"
        @keydown.space.prevent="emit('select', cell.date)"
      >
        <div class="day-head">
          <span class="day-number">{{ cell.day }}</span>
          <span
            v-if="holidayFor(cell.date)"
            class="holiday-mark"
            :class="{ work: isHolidayWork(cell.date) }"
            :title="holidayTitle(cell.date)"
          >{{ holidayLabel(cell.date) }}</span>
        </div>
        <div class="cell-events">
          <button
            v-for="event in eventsFor(cell.date).slice(0, 3)"
            :key="event.occurrence_id"
            class="cell-event"
            :class="{ 'all-day': event.all_day }"
            type="button"
            @click.stop="emit('open', event.id)"
            @dblclick.stop
          >
            <i class="event-dot"></i>
            <span class="event-time">{{ event.all_day ? t('allDay') : event.time }}</span>
            <span class="event-title">{{ event.title }}</span>
          </button>
          <div v-if="eventsFor(cell.date).length > 3" class="more-events">
            {{ t('moreShort', { count: eventsFor(cell.date).length - 3 }) }}
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import type { CalendarCell } from '../date'
import { weekdayIndex } from '../date'
import type { HolidayDay, Occurrence } from '../api'
import { t } from '../i18n'

const props = defineProps<{
  cells: CalendarCell[]
  weekdays: string[]
  eventsByDate: Map<string, Occurrence[]>
  holidays: Record<string, HolidayDay>
  selectedDate: string
  today: string
}>()

const emit = defineEmits<{
  select: [date: string]
  create: [date: string]
  open: [id: string]
}>()

function eventsFor(date: string): Occurrence[] {
  return props.eventsByDate.get(date) || []
}

function holidayFor(date: string): HolidayDay | undefined {
  return props.holidays[date]
}

function holidayLabel(date: string): string {
  const holiday = holidayFor(date)
  if (!holiday) return ''
  return holiday.off ? t('holidayOff') : t('holidayWork')
}

function holidayTitle(date: string): string {
  const holiday = holidayFor(date)
  if (!holiday) return ''
  return t(holiday.off ? 'holidayOffTip' : 'holidayWorkTip', { name: holiday.name })
}

function isHolidayWork(date: string): boolean {
  const holiday = holidayFor(date)
  return !!holiday && !holiday.off
}

function isRestDay(date: string): boolean {
  const holiday = holidayFor(date)
  if (holiday) return holiday.off
  const index = weekdayIndex(date)
  return index === 0 || index === 6
}
</script>

<style scoped>
.calendar-shell {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
}

.weekday-row {
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  border-bottom: 1px solid var(--el-border-color-lighter);
}

.weekday-cell {
  padding: 8px 10px;
  font-size: 13px;
  color: var(--el-text-color-secondary);
  text-align: right;
}

.calendar-grid {
  display: grid;
  flex: 1;
  min-height: 0;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  grid-template-rows: repeat(6, minmax(84px, 1fr));
  border-left: 1px solid var(--el-border-color-lighter);
  border-top: 1px solid var(--el-border-color-lighter);
}

.day-cell {
  min-width: 0;
  overflow: hidden;
  padding: 7px 8px 5px;
  border-right: 1px solid var(--el-border-color-lighter);
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
  cursor: pointer;
  transition: background-color 0.15s ease, box-shadow 0.15s ease;
}

.day-cell:hover {
  background: var(--el-fill-color-lighter);
}

.day-cell.outside {
  background: var(--el-fill-color-lighter);
}

.day-cell.outside .day-number,
.day-cell.outside .cell-event {
  opacity: 0.55;
}

.day-cell.selected {
  background: var(--el-color-primary-light-9);
  box-shadow: inset 0 0 0 2px var(--el-color-primary);
}

.day-head {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  height: 24px;
}

.day-number {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 22px;
  height: 22px;
  border-radius: 50%;
  font-size: 13px;
  font-weight: 600;
  color: var(--el-text-color-primary);
}

.holiday-mark {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 18px;
  margin-left: 4px;
  padding: 0 4px;
  border-radius: 3px;
  background: rgba(229, 77, 66, 0.12);
  color: #e54d42;
  font-size: 10px;
  font-weight: 600;
  line-height: 15px;
}

.holiday-mark.work {
  background: rgba(64, 158, 255, 0.14);
  color: var(--el-color-primary);
}

.day-cell.rest:not(.today) .day-number {
  color: #e54d42;
}

.day-cell.today .day-number {
  background: var(--el-color-primary);
  color: #fff;
}

.cell-events {
  display: flex;
  flex-direction: column;
  gap: 3px;
  margin-top: 2px;
  overflow: hidden;
}

.cell-event {
  display: flex;
  align-items: center;
  gap: 4px;
  width: 100%;
  min-width: 0;
  padding: 2px 3px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--el-text-color-primary);
  font-size: 11px;
  line-height: 16px;
  text-align: left;
  cursor: pointer;
}

.cell-event:hover {
  background: var(--el-fill-color);
}

.event-dot {
  flex: 0 0 6px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--el-color-primary);
}

.cell-event.all-day .event-dot {
  background: #e54d42;
}

.event-time {
  flex: 0 0 auto;
  max-width: 42px;
  overflow: hidden;
  color: var(--el-text-color-secondary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.event-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.more-events {
  padding: 1px 3px;
  color: var(--el-text-color-secondary);
  font-size: 11px;
  line-height: 15px;
}

@media (max-width: 720px) {
  .weekday-cell {
    padding: 6px 4px;
    font-size: 11px;
    text-align: center;
  }

  .calendar-grid {
    grid-template-rows: repeat(6, minmax(70px, 1fr));
  }

  .day-cell {
    padding: 4px 4px 3px;
  }

  .day-number {
    min-width: 18px;
    height: 18px;
    font-size: 11px;
  }

  .holiday-mark {
    min-width: 14px;
    margin-left: 2px;
    padding: 0 2px;
    font-size: 9px;
    line-height: 13px;
  }

  .event-time {
    display: none;
  }

  .cell-event {
    font-size: 10px;
  }
}
</style>
