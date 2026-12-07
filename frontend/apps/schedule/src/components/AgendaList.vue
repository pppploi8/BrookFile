<template>
  <div class="agenda-list">
    <template v-if="groups.length">
      <section v-for="group in groups" :key="group.label" class="agenda-group">
        <div class="group-label">{{ group.label }}</div>
        <button
          v-for="event in group.items"
          :key="event.occurrence_id"
          class="agenda-row"
          type="button"
          @click="emit('open', event.id)"
        >
          <div class="agenda-date">
            <span class="date-number">{{ dayNumber(event.date) }}</span>
            <span class="date-week">{{ weekdayName(event.date) }}</span>
            <span
              v-if="holidayFor(event.date)"
              class="holiday-mark mini"
              :class="{ work: isHolidayWork(event.date) }"
              :title="holidayTitle(event.date)"
            >{{ holidayLabel(event.date) }}</span>
          </div>
          <div class="agenda-main">
            <div class="agenda-title">
              <i class="dot" :class="{ allDay: event.all_day }"></i>
              <span>{{ event.title }}</span>
              <span v-if="event.repeat !== 'none'" class="repeat-mark">{{ t('repeatMark') }}</span>
            </div>
            <div class="agenda-meta">
              <span class="agenda-time" :class="{ allDay: event.all_day }">
                {{ event.all_day ? t('allDay') : event.time }}
              </span>
              <span v-if="event.location" class="agenda-location">
                <el-icon><Location /></el-icon>{{ event.location }}
              </span>
            </div>
          </div>
          <el-icon class="row-arrow"><ArrowRight /></el-icon>
        </button>
      </section>
    </template>
    <div v-else class="agenda-empty">
      <div class="empty-calendar">▦</div>
      <p>{{ t('noEvents') }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ArrowRight, Location } from '@element-plus/icons-vue'
import type { AgendaGroup, HolidayDay } from '../api'
import { dayNumber } from '../date'
import { t, weekdayName } from '../i18n'

const props = defineProps<{
  groups: AgendaGroup[]
  holidays: Record<string, HolidayDay>
}>()

const emit = defineEmits<{
  open: [id: string]
}>()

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
</script>

<style scoped>
.agenda-list {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 0 18px 24px;
}

.agenda-group {
  margin-top: 10px;
}

.group-label {
  padding: 10px 4px 8px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  letter-spacing: 0.03em;
}

.agenda-row {
  display: flex;
  align-items: center;
  width: 100%;
  gap: 16px;
  padding: 13px 4px;
  border: 0;
  border-bottom: 1px solid var(--el-border-color-lighter);
  background: transparent;
  color: inherit;
  text-align: left;
  cursor: pointer;
}

.agenda-row:hover {
  background: var(--el-fill-color-light);
}

.agenda-date {
  display: flex;
  flex: 0 0 52px;
  align-items: center;
  flex-direction: column;
  justify-content: center;
  color: var(--el-text-color-secondary);
}

.date-number {
  color: var(--el-text-color-primary);
  font-size: 24px;
  line-height: 28px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.date-week {
  margin-top: 2px;
  font-size: 11px;
}

.holiday-mark {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 17px;
  margin-top: 3px;
  padding: 0 3px;
  border-radius: 3px;
  background: rgba(229, 77, 66, 0.12);
  color: #e54d42;
  font-size: 10px;
  font-weight: 600;
  line-height: 14px;
}

.holiday-mark.work {
  background: rgba(64, 158, 255, 0.14);
  color: var(--el-color-primary);
}

.agenda-main {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 4px;
}

.agenda-title {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  font-size: 14px;
  line-height: 20px;
}

.agenda-title span:nth-child(2) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dot {
  flex: 0 0 7px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--el-color-primary);
}

.dot.allDay {
  background: #e54d42;
}

.repeat-mark {
  flex: 0 0 auto;
  color: var(--el-text-color-placeholder);
  font-size: 10px;
}

.agenda-meta {
  display: flex;
  align-items: center;
  gap: 12px;
  overflow: hidden;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.agenda-time {
  font-variant-numeric: tabular-nums;
}

.agenda-time.allDay {
  color: #e54d42;
}

.agenda-location {
  display: flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-arrow {
  flex: 0 0 auto;
  color: var(--el-text-color-placeholder);
}

.agenda-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 300px;
  flex-direction: column;
  gap: 8px;
  color: var(--el-text-color-secondary);
  text-align: center;
}

.empty-calendar {
  color: var(--el-text-color-placeholder);
  font-size: 34px;
  line-height: 1;
}

.agenda-empty p {
  margin: 0;
  font-size: 13px;
}

@media (max-width: 900px) {
  .agenda-list {
    overflow: visible;
  }
}
</style>
