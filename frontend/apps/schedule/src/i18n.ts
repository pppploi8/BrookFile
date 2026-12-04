export type Lang = 'zh' | 'en'

const saved = typeof localStorage === 'undefined' ? '' : localStorage.getItem('locale')
export const lang: Lang = saved === 'en' ? 'en' : 'zh'

type Dict = Record<string, string | string[]>

const messages: Record<Lang, Dict> = {
  zh: {
    tabCalendar: '日历',
    tabAgenda: '日程',
    newEvent: '新建日程',
    editEvent: '编辑日程',
    calendarLabel: '日历',
    today: '今天',
    previousMonth: '上个月',
    nextMonth: '下个月',
    emptyDay: '当日暂无日程安排',
    doubleClickCreate: '双击日期新建日程',
    noEvents: '暂无日程',
    allDay: '全天',
    holidayOff: '休',
    holidayWork: '班',
    holidayOffTip: '{name} · 放假',
    holidayWorkTip: '{name} · 调休上班',
    more: '还有 {count} 项',
    moreShort: '+{count}',
    subject: '主题',
    start: '开始',
    duration: '持续',
    reminder: '提醒',
    repeat: '重复',
    location: '位置',
    description: '描述',
    subjectPlaceholder: '输入日程主题',
    locationPlaceholder: '输入地址',
    descriptionPlaceholder: '输入描述',
    save: '保存',
    cancel: '取消',
    delete: '删除',
    deleteTitle: '删除日程',
    deleteConfirm: '确定删除这个日程吗？',
    saved: '日程已保存',
    deleted: '日程已删除',
    loadFailed: '加载日程失败',
    saveFailed: '保存失败',
    deleteFailed: '删除失败',
    titleRequired: '请输入日程主题',
    bindData: '请先在轻应用页面绑定日程数据目录',
    endsAt: '结束 {time}',
    seriesHint: '修改重复日程会影响整个系列',
    reminderNone: '不提醒',
    reminderAtStart: '开始时',
    reminder5: '5 分钟前',
    reminder10: '10 分钟前',
    reminder15: '15 分钟前',
    reminder30: '30 分钟前',
    reminder60: '1 小时前',
    reminder120: '2 小时前',
    reminder1440: '1 天前',
    reminderEnabled: '定时提醒',
    reminderSameDay: '当天',
    reminderPrevDay: '前一天',
    repeatNever: '永不重复',
    repeatDaily: '每天',
    repeatWeekly: '每周',
    repeatMonthly: '每月',
    repeatYearly: '每年',
    duration15: '15 分钟',
    duration30: '30 分钟',
    duration45: '45 分钟',
    duration60: '1 小时',
    duration90: '1.5 小时',
    duration120: '2 小时',
    duration180: '3 小时',
    duration240: '4 小时',
    duration480: '8 小时',
    duration720: '12 小时',
    duration1440: '24 小时',
    upcoming: '未来 {days} 天',
    dayEvents: '当日日程',
    repeatMark: '重复',
    weekdays: ['周日', '周一', '周二', '周三', '周四', '周五', '周六'],
    months: ['1月', '2月', '3月', '4月', '5月', '6月', '7月', '8月', '9月', '10月', '11月', '12月'],
  },
  en: {
    tabCalendar: 'Calendar',
    tabAgenda: 'Agenda',
    newEvent: 'New event',
    editEvent: 'Edit event',
    calendarLabel: 'Calendar',
    today: 'Today',
    previousMonth: 'Previous month',
    nextMonth: 'Next month',
    emptyDay: 'No events for this day',
    doubleClickCreate: 'Double-click a date to add an event',
    noEvents: 'No events',
    allDay: 'All day',
    holidayOff: 'Off',
    holidayWork: 'Work',
    holidayOffTip: '{name} · off',
    holidayWorkTip: '{name} · makeup workday',
    more: '{count} more',
    moreShort: '+{count}',
    subject: 'Title',
    start: 'Starts',
    duration: 'Duration',
    reminder: 'Reminder',
    repeat: 'Repeat',
    location: 'Location',
    description: 'Description',
    subjectPlaceholder: 'Enter a title',
    locationPlaceholder: 'Enter a location',
    descriptionPlaceholder: 'Enter a description',
    save: 'Save',
    cancel: 'Cancel',
    delete: 'Delete',
    deleteTitle: 'Delete event',
    deleteConfirm: 'Delete this event?',
    saved: 'Event saved',
    deleted: 'Event deleted',
    loadFailed: 'Failed to load events',
    saveFailed: 'Failed to save event',
    deleteFailed: 'Failed to delete event',
    titleRequired: 'Please enter a title',
    bindData: 'Bind the schedule data folder first',
    endsAt: 'Ends {time}',
    seriesHint: 'Changes apply to the whole repeating series',
    reminderNone: 'No reminder',
    reminderAtStart: 'At start time',
    reminder5: '5 minutes before',
    reminder10: '10 minutes before',
    reminder15: '15 minutes before',
    reminder30: '30 minutes before',
    reminder60: '1 hour before',
    reminder120: '2 hours before',
    reminder1440: '1 day before',
    reminderEnabled: 'Timed reminder',
    reminderSameDay: 'On the day',
    reminderPrevDay: 'The day before',
    repeatNever: 'Never',
    repeatDaily: 'Every day',
    repeatWeekly: 'Every week',
    repeatMonthly: 'Every month',
    repeatYearly: 'Every year',
    duration15: '15 min',
    duration30: '30 min',
    duration45: '45 min',
    duration60: '1 hour',
    duration90: '1.5 hours',
    duration120: '2 hours',
    duration180: '3 hours',
    duration240: '4 hours',
    duration480: '8 hours',
    duration720: '12 hours',
    duration1440: '24 hours',
    upcoming: 'Next {days} days',
    dayEvents: 'Events',
    repeatMark: 'Repeats',
    weekdays: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],
    months: ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],
  },
}

export function t(key: string, params?: Record<string, string | number>): string {
  const value = messages[lang][key]
  const text = Array.isArray(value) ? value[0] || key : value || key
  if (!params) return text
  return text.replace(/\{(\w+)\}/g, (_, name: string) => String(params[name] ?? ''))
}

export function list(key: string): string[] {
  const value = messages[lang][key]
  return Array.isArray(value) ? value : []
}

export function weekdayName(date: string): string {
  const [year, month, day] = date.split('-').map(Number)
  return list('weekdays')[new Date(year, (month || 1) - 1, day || 1).getDay()] || ''
}

export function monthTitle(year: number, month: number): string {
  if (lang === 'zh') return `${year}年${month + 1}月`
  return `${list('months')[month]} ${year}`
}

export function dayTitle(date: string): string {
  const [year, month, day] = date.split('-').map(Number)
  return lang === 'zh' ? `${month}月${day}日` : `${list('months')[(month || 1) - 1]} ${day}`
}

export function fullDateTitle(date: string): string {
  const [year, month, day] = date.split('-').map(Number)
  return lang === 'zh' ? `${year}年${month}月${day}日` : `${list('months')[(month || 1) - 1]} ${day}, ${year}`
}

export function monthGroupTitle(date: string): string {
  const [year, month] = date.split('-').map(Number)
  return lang === 'zh' ? `${year}年${month}月` : `${list('months')[(month || 1) - 1]} ${year}`
}
