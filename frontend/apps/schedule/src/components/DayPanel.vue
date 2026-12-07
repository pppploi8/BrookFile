<template>
  <aside class="day-panel">
    <div class="day-panel-head">
      <div>
        <div class="day-title-line">
          <h2>{{ dayTitle(date) }}</h2>
          <span
            v-if="holiday"
            class="holiday-mark"
            :class="{ work: !holiday.off }"
            :title="t(holiday.off ? 'holidayOffTip' : 'holidayWorkTip', { name: holiday.name })"
          >{{ holiday.off ? t('holidayOff') : t('holidayWork') }}</span>
        </div>
        <span class="weekday">{{ weekdayName(date) }}<template v-if="holiday"> · {{ holiday.name }}</template></span>
      </div>
    </div>

    <div v-if="events.length === 0" class="day-empty">
      <div class="empty-calendar">▦</div>
      <p>{{ t('emptyDay') }}</p>
      <span class="empty-hint">{{ t('doubleClickCreate') }}</span>
    </div>

    <div v-else class="day-events">
      <button
        v-for="event in events"
        :key="event.occurrence_id"
        class="day-event"
        type="button"
        @click="emit('open', event.id)"
      >
        <div class="day-event-time" :class="{ allDay: event.all_day }">
          {{ event.all_day ? t('allDay') : event.time }}
        </div>
        <div class="day-event-main">
          <div class="day-event-title">
            <i class="dot" :class="{ allDay: event.all_day }"></i>
            <span>{{ event.title }}</span>
            <span v-if="event.repeat !== 'none'" class="repeat-mark">{{ t('repeatMark') }}</span>
          </div>
          <div v-if="event.location" class="day-event-meta">
            <el-icon><Location /></el-icon>
            <span>{{ event.location }}</span>
          </div>
        </div>
      </button>
    </div>
  </aside>
</template>

<script setup lang="ts">
import { Location } from '@element-plus/icons-vue'
import type { HolidayDay, Occurrence } from '../api'
import { dayTitle, t, weekdayName } from '../i18n'

defineProps<{
  date: string
  events: Occurrence[]
  holiday?: HolidayDay
}>()

const emit = defineEmits<{
  open: [id: string]
}>()
</script>

<style scoped>
.day-panel {
  display: flex;
  flex: 0 0 320px;
  flex-direction: column;
  min-height: 0;
  padding: 0 18px;
  border-left: 1px solid var(--el-border-color-lighter);
  background: var(--el-bg-color);
}

.day-panel-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  padding: 22px 0 14px;
}

.day-title-line {
  display: flex;
  align-items: center;
  gap: 8px;
}

.day-panel-head h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}

.holiday-mark {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 18px;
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

.weekday {
  display: inline-block;
  margin-top: 4px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.day-empty {
  display: flex;
  flex: 1;
  align-items: center;
  justify-content: center;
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

.day-empty p {
  margin: 0;
  font-size: 13px;
}

.empty-hint {
  color: var(--el-text-color-placeholder);
  font-size: 12px;
}

.day-events {
  display: flex;
  overflow: auto;
  flex-direction: column;
  gap: 4px;
  padding-bottom: 16px;
}

.day-event {
  display: flex;
  width: 100%;
  gap: 12px;
  padding: 11px 10px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: inherit;
  text-align: left;
  cursor: pointer;
}

.day-event:hover {
  background: var(--el-fill-color-light);
}

.day-event-time {
  flex: 0 0 48px;
  padding-top: 1px;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.day-event-time.allDay {
  color: #e54d42;
}

.day-event-main {
  min-width: 0;
}

.day-event-title {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: 14px;
  line-height: 20px;
  font-weight: 500;
}

.day-event-title span:nth-child(2) {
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
  font-weight: 400;
}

.day-event-meta {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-top: 3px;
  overflow: hidden;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 900px) {
  .day-panel {
    flex: 0 0 auto;
    max-height: none;
    border-top: 1px solid var(--el-border-color-lighter);
    border-left: 0;
    padding-bottom: 12px;
  }

  .day-panel-head {
    padding-top: 14px;
    padding-bottom: 8px;
  }

  .day-events {
    overflow: visible;
  }
}
</style>
