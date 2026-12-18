import { sqlite, notify, log, http, push } from 'bf';

const KEY = 'data';
const DB_PATH = 'schedule.db';
const REPEATS = ['none', 'daily', 'weekly', 'monthly', 'yearly'];
const REMINDER_TIMED = [-1, 0, 5, 10, 15, 30, 60, 120, 1440];
const DAY_MS = 24 * 60 * 60 * 1000;
const HOLIDAY_CDN = 'https://cdn.jsdelivr.net/gh/NateScarlet/holiday-cn@master/';
const HOLIDAY_FALLBACK = 'https://pinjia.day/api/v1/holidays?year=';

let dbPromise = null;

function notifyScheduleChanged() {
  try {
    push.send({ type: 'schedule.changed' });
  } catch (e) {}
}

function fail(message, code) {
  const err = new Error(message);
  err.code = code || 'APP_METHOD_FAILED';
  throw err;
}

function pad(value) {
  return value < 10 ? '0' + value : String(value);
}

function formatDate(date) {
  return date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate());
}

function formatTime(date) {
  return pad(date.getHours()) + ':' + pad(date.getMinutes());
}

function formatDateTime(date) {
  return formatDate(date) + ' ' + formatTime(date);
}

function parseDateOnly(value) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(value || '').trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const date = new Date(year, month - 1, day);
  if (Number.isNaN(date.getTime())) return null;
  if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day) return null;
  return date;
}

function parseDateTime(value) {
  const match = /^(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{2}):(\d{2})(?::(\d{2}))?(Z|[+-]\d{2}:?\d{2})?)?$/.exec(String(value || '').trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4] || 0);
  const minute = Number(match[5] || 0);
  const second = Number(match[6] || 0);
  if (month < 1 || month > 12 || day < 1 || day > 31) return null;
  if (hour > 23 || minute > 59 || second > 59) return null;
  const calendarDate = new Date(year, month - 1, day);
  if (calendarDate.getFullYear() !== year || calendarDate.getMonth() !== month - 1 || calendarDate.getDate() !== day) return null;
  const date = match[7]
    ? new Date(year + '-' + pad(month) + '-' + pad(day) + 'T' + pad(hour) + ':' + pad(minute) + ':' + pad(second) + match[7])
    : new Date(year, month - 1, day, hour, minute, second);
  if (Number.isNaN(date.getTime())) return null;
  return date;
}

function addDays(date, days) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + days, date.getHours(), date.getMinutes());
}

function addMonths(date, months) {
  return new Date(date.getFullYear(), date.getMonth() + months, date.getDate(), date.getHours(), date.getMinutes());
}

function startOfDay(date) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

function daysInMonth(year, month) {
  return new Date(year, month + 1, 0).getDate();
}

function dayDiff(from, to) {
  return Math.floor((startOfDay(to).getTime() - startOfDay(from).getTime()) / DAY_MS);
}

function nowText() {
  return formatDateTime(new Date());
}

async function openDb() {
  if (dbPromise) return dbPromise;
  dbPromise = sqlite.open(KEY, DB_PATH);
  await dbPromise.exec(
    'CREATE TABLE IF NOT EXISTS events (' +
    'id TEXT PRIMARY KEY, ' +
    'title TEXT NOT NULL, ' +
    'start_at TEXT NOT NULL, ' +
    'duration_minutes INTEGER NOT NULL DEFAULT 60, ' +
    'all_day INTEGER NOT NULL DEFAULT 0, ' +
    'repeat_rule TEXT NOT NULL DEFAULT \'none\', ' +
    'reminder_minutes INTEGER NOT NULL DEFAULT -1, ' +
    'reminder_day INTEGER NOT NULL DEFAULT 0, ' +
    'reminder_time TEXT NOT NULL DEFAULT \'09:00\', ' +
    'location TEXT NOT NULL DEFAULT \'\', ' +
    'description TEXT NOT NULL DEFAULT \'\', ' +
    'created_at TEXT NOT NULL, ' +
    'updated_at TEXT NOT NULL, ' +
    'last_reminded_at TEXT NOT NULL DEFAULT \'\'' +
    ')'
  );
  try { await dbPromise.exec('ALTER TABLE events ADD COLUMN reminder_day INTEGER NOT NULL DEFAULT 0'); } catch (error) {}
  try { await dbPromise.exec('ALTER TABLE events ADD COLUMN reminder_time TEXT NOT NULL DEFAULT \'09:00\''); } catch (error) {}
  await dbPromise.exec('CREATE INDEX IF NOT EXISTS idx_events_start ON events(start_at)');
  await dbPromise.exec('CREATE TABLE IF NOT EXISTS event_completions (event_id TEXT NOT NULL, occurrence_id TEXT NOT NULL, completed_at TEXT NOT NULL, PRIMARY KEY (event_id, occurrence_id))');
  await dbPromise.exec('CREATE TABLE IF NOT EXISTS holiday_cache (year INTEGER PRIMARY KEY, data TEXT NOT NULL, fetched_at TEXT NOT NULL)');
  return dbPromise;
}

function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

function normalizeClock(value) {
  const match = /^(\d{1,2}):(\d{2})$/.exec(String(value || '').trim());
  if (!match) return '09:00';
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour > 23 || minute > 59) return '09:00';
  return pad(hour) + ':' + pad(minute);
}

function normalizeEvent(payload, existing) {
  const source = existing ? Object.assign({}, rawEvent(existing), payload) : (payload || {});
  const allDay = !!source.all_day;
  const title = String(source.title || '').trim().slice(0, 200);
  if (!title) fail('请输入日程主题', 'INVALID_TITLE');

  let start = parseDateTime(source.start);
  if (!start) fail('开始时间无效', 'INVALID_START');
  if (allDay) start = new Date(start.getFullYear(), start.getMonth(), start.getDate());

  const repeat = String(source.repeat || 'none');
  if (REPEATS.indexOf(repeat) < 0) fail('重复规则无效', 'INVALID_REPEAT');

  let reminder = Number(source.reminder);
  let reminderDay = 0;
  let reminderTime = '';
  if (allDay) {
    if (!Number.isFinite(reminder) || reminder < 0) {
      reminder = -1;
      reminderTime = '09:00';
    } else {
      reminderDay = Number(source.reminder_day) === -1 || reminder === 1440 ? -1 : 0;
      reminderTime = normalizeClock(source.reminder_time);
      reminder = 0;
    }
  } else {
    if (!Number.isFinite(reminder)) reminder = 15;
    reminder = Math.floor(reminder);
    if (REMINDER_TIMED.indexOf(reminder) < 0) reminder = 15;
  }

  let duration = allDay ? 1440 : (Number(source.duration) || 60);
  duration = Math.floor(clamp(duration, 1, 1440));

  return {
    id: String(source.id || (existing && existing.id) || '').trim(),
    title: title,
    start_at: formatDateTime(start),
    duration_minutes: duration,
    all_day: allDay ? 1 : 0,
    repeat_rule: repeat,
    reminder_minutes: reminder,
    reminder_day: reminderDay,
    reminder_time: reminderTime,
    location: String(source.location || '').trim().slice(0, 200),
    description: String(source.description || '').trim().slice(0, 1000)
  };
}

function makeOccurrence(event, start, duration) {
  const allDay = !!event.all_day;
  const end = new Date(start.getTime() + duration * 60000);
  return {
    id: String(event.id),
    occurrence_id: formatDate(start) + '|' + (allDay ? 'ALL' : formatTime(start)),
    title: String(event.title || ''),
    start: formatDateTime(start),
    end: formatDateTime(end),
    date: formatDate(start),
    time: allDay ? '' : formatTime(start),
    all_day: allDay,
    duration: duration,
    repeat: String(event.repeat_rule || 'none'),
    reminder: Number(event.reminder_minutes),
    location: String(event.location || ''),
    description: String(event.description || '')
  };
}

function occurrencesInRange(event, rangeStart, rangeEnd) {
  const base = parseDateTime(event.start_at);
  if (!base) return [];
  const duration = Number(event.duration_minutes) || 60;
  const rule = String(event.repeat_rule || 'none');
  const out = [];

  if (rule === 'none') {
    if (base >= rangeStart && base < rangeEnd) out.push(makeOccurrence(event, base, duration));
    return out;
  }

  if (rule === 'daily') {
    let start = base;
    if (start < rangeStart) start = addDays(base, Math.max(0, dayDiff(base, rangeStart)));
    while (start < rangeEnd) {
      if (start >= rangeStart) out.push(makeOccurrence(event, start, duration));
      start = addDays(start, 1);
    }
    return out;
  }

  if (rule === 'weekly') {
    let start = base;
    if (start < rangeStart) {
      const diff = Math.max(0, dayDiff(base, rangeStart));
      start = addDays(base, Math.floor(diff / 7) * 7);
      while (start < rangeStart) start = addDays(start, 7);
    }
    while (start < rangeEnd) {
      out.push(makeOccurrence(event, start, duration));
      start = addDays(start, 7);
    }
    return out;
  }

  if (rule === 'monthly') {
    const baseMonth = base.getFullYear() * 12 + base.getMonth();
    const rangeMonth = rangeStart.getFullYear() * 12 + rangeStart.getMonth();
    const endMonth = rangeEnd.getFullYear() * 12 + rangeEnd.getMonth();
    let monthIndex = Math.max(baseMonth, rangeMonth);
    while (monthIndex <= endMonth) {
      const year = Math.floor(monthIndex / 12);
      const month = monthIndex % 12;
      const day = Math.min(base.getDate(), daysInMonth(year, month));
      const start = new Date(year, month, day, base.getHours(), base.getMinutes());
      if (start >= rangeStart && start < rangeEnd) out.push(makeOccurrence(event, start, duration));
      monthIndex += 1;
    }
    return out;
  }

  if (rule === 'yearly') {
    let year = Math.max(base.getFullYear(), rangeStart.getFullYear());
    const endYear = rangeEnd.getFullYear();
    while (year <= endYear) {
      const day = Math.min(base.getDate(), daysInMonth(year, base.getMonth()));
      const start = new Date(year, base.getMonth(), day, base.getHours(), base.getMinutes());
      if (start >= rangeStart && start < rangeEnd) out.push(makeOccurrence(event, start, duration));
      year += 1;
    }
  }

  return out;
}

function sortOccurrences(items) {
  items.sort(function (a, b) {
    if (a.start < b.start) return -1;
    if (a.start > b.start) return 1;
    if (!!a.all_day !== !!b.all_day) return a.all_day ? -1 : 1;
    return String(a.title).localeCompare(String(b.title));
  });
  return items;
}

function rawEvent(row) {
  return {
    id: row.id,
    title: row.title,
    start: row.start_at,
    duration: row.duration_minutes,
    all_day: !!row.all_day,
    repeat: row.repeat_rule || 'none',
    reminder: row.reminder_minutes,
    reminder_day: Number(row.reminder_day) === -1 ? -1 : 0,
    reminder_time: row.reminder_time || '09:00',
    location: row.location || '',
    description: row.description || ''
  };
}

function safeJson(text) {
  try {
    return JSON.parse(text);
  } catch (error) {
    return null;
  }
}

function appendHolidayRange(out, startText, endText, name, off) {
  const start = parseDateOnly(startText);
  const end = parseDateOnly(endText);
  if (!start || !end || end < start) return;
  let date = start;
  for (let index = 0; index < 370 && date <= end; index += 1) {
    out.push({ date: formatDate(date), name: String(name || ''), off: !!off });
    date = addDays(date, 1);
  }
}

function normalizeHolidayDays(items) {
  const seen = {};
  const out = [];
  for (const item of Array.isArray(items) ? items : []) {
    const parsed = parseDateOnly(item && item.date);
    if (!parsed) continue;
    const date = formatDate(parsed);
    if (seen[date]) continue;
    seen[date] = true;
    out.push({
      date: date,
      name: String((item && item.name) || ''),
      off: item && item.off !== undefined ? !!item.off : !!(item && item.isOffDay)
    });
  }
  out.sort(function (a, b) {
    return a.date < b.date ? -1 : a.date > b.date ? 1 : 0;
  });
  return out;
}

async function requestJson(url) {
  try {
    const response = await http.request({ url: url });
    if (!response || response.status < 200 || response.status >= 300) return null;
    return safeJson(response.body);
  } catch (error) {
    return null;
  }
}

async function fetchHolidayDays(year) {
  const cdn = await requestJson(HOLIDAY_CDN + year + '.json');
  if (cdn && Array.isArray(cdn.days)) {
    const days = normalizeHolidayDays(cdn.days);
    if (days.length) return days;
  }

  const fallback = await requestJson(HOLIDAY_FALLBACK + year);
  if (!fallback) return [];
  const out = [];
  const names = {};
  for (const holiday of fallback.holidays || []) {
    if (holiday && holiday.id) names[holiday.id] = holiday.name;
    if (holiday && holiday.from && holiday.to) {
      appendHolidayRange(out, holiday.from, holiday.to, holiday.name, true);
    }
  }
  for (const workday of fallback.makeupWorkdays || []) {
    if (!workday || !workday.date) continue;
    const name = names[workday.makeupFor] || workday.makeupFor || '';
    out.push({ date: workday.date, name: name, off: false });
  }
  return normalizeHolidayDays(out);
}

function holidayCacheFresh(value) {
  const fetched = parseDateTime(value);
  return !!fetched && Date.now() - fetched.getTime() < 6 * 60 * 60 * 1000;
}

async function loadHolidayDays(year) {
  const db = await openDb();
  const rows = (await db.query('SELECT * FROM holiday_cache WHERE year = ?', [year]).rows) || [];
  if (rows.length) {
    const cached = normalizeHolidayDays(safeJson(rows[0].data) || []);
    if (cached.length || holidayCacheFresh(rows[0].fetched_at)) {
      return { days: cached, cached: true, known: cached.length > 0 };
    }
  }
  const days = await fetchHolidayDays(year);
  await db.exec(
    'INSERT OR REPLACE INTO holiday_cache (year, data, fetched_at) VALUES (?, ?, ?)',
    [year, JSON.stringify(days), nowText()]
  );
  return { days: days, cached: false, known: days.length > 0 };
}

export async function holidayGet(payload) {
  payload = payload || {};
  const requested = Number(payload.year);
  if (!Number.isFinite(requested) || requested < 1900 || requested > 2100) {
    fail('年份无效', 'INVALID_PARAMETER');
  }
  const year = Math.floor(requested);
  const loaded = await loadHolidayDays(year);
  return { success: true, year: year, days: loaded.days, cached: loaded.cached };
}

async function workdayInfo(dateText) {
  const date = parseDateOnly(dateText);
  if (!date) fail('日期无效，需为 YYYY-MM-DD', 'INVALID_DATE');
  const normalized = formatDate(date);
  const year = date.getFullYear();
  let loaded = { days: [], cached: true, known: false };
  try {
    loaded = await loadHolidayDays(year);
  } catch (error) {
    log.warn('读取节假日数据失败：' + (error && error.message ? error.message : String(error)));
  }
  const hit = loaded.days.find(function (item) { return item.date === normalized; });
  const weekday = date.getDay();
  const weekend = weekday === 0 || weekday === 6;
  return {
    date: normalized,
    workday: hit ? !hit.off : !weekend,
    weekend: weekend,
    holiday: !!hit && hit.off,
    makeup: !!hit && !hit.off,
    name: hit ? hit.name : '',
    holidayKnown: loaded.known,
    cached: loaded.cached
  };
}

export async function workdayGet(payload) {
  payload = payload || {};
  const dateText = payload.date ? String(payload.date) : formatDate(new Date());
  return await workdayInfo(dateText);
}

export async function workdayRange(payload) {
  payload = payload || {};
  const start = parseDateOnly(payload.start);
  const end = parseDateOnly(payload.end);
  if (!start || !end || end < start) {
    fail('区间无效，需为 YYYY-MM-DD 且 end 不早于 start', 'INVALID_RANGE');
  }
  const span = dayDiff(start, end) + 1;
  if (span > 366) fail('区间最多 366 天', 'INVALID_RANGE');
  const years = {};
  const days = [];
  let workdays = 0;
  let date = start;
  for (let index = 0; index < span; index += 1) {
    const year = date.getFullYear();
    if (!years[year]) {
      try {
        years[year] = (await loadHolidayDays(year)).days;
      } catch (error) {
        years[year] = [];
      }
    }
    const text = formatDate(date);
    const hit = years[year].find(function (item) { return item.date === text; });
    const weekday = date.getDay();
    const weekend = weekday === 0 || weekday === 6;
    const workday = hit ? !hit.off : !weekend;
    if (workday) workdays += 1;
    days.push({
      date: text,
      workday: workday,
      weekend: weekend,
      holiday: !!hit && hit.off,
      makeup: !!hit && !hit.off,
      name: hit ? hit.name : ''
    });
    date = addDays(date, 1);
  }
  return {
    success: true,
    start: formatDate(start),
    end: formatDate(end),
    workdays: workdays,
    restdays: days.length - workdays,
    days: days
  };
}

export async function eventList(payload) {
  payload = payload || {};
  let start = parseDateOnly(payload.start);
  let end = parseDateOnly(payload.end);
  if (!start) start = parseDateOnly(formatDate(new Date()));
  if (!end) end = start;
  if (end < start) fail('结束日期早于开始日期', 'INVALID_RANGE');
  const rangeStart = startOfDay(start);
  const rangeEnd = addDays(startOfDay(end), 1);

  const db = await openDb();
  const rows = (await db.query('SELECT * FROM events ORDER BY start_at ASC')).rows || [];
  const completedRows = (await db.query('SELECT event_id, occurrence_id FROM event_completions')).rows || [];
  const completedSet = {};
  for (const item of completedRows) completedSet[item.event_id + '|' + item.occurrence_id] = true;
  const items = [];
  for (const row of rows) {
    const occurrences = occurrencesInRange(row, rangeStart, rangeEnd);
    for (const occurrence of occurrences) {
      occurrence.completed = !!completedSet[occurrence.id + '|' + occurrence.occurrence_id];
      items.push(occurrence);
    }
  }
  sortOccurrences(items);
  return { success: true, items: items };
}

export async function eventSetCompleted(payload) {
  payload = payload || {};
  const id = String(payload.id || '').trim();
  const occurrenceId = String(payload.occurrence_id || '').trim();
  if (!id) fail('缺少日程 ID', 'INVALID_ID');
  if (!occurrenceId) fail('缺少日程实例 ID', 'INVALID_OCCURRENCE');
  const db = await openDb();
  const rows = (await db.query('SELECT * FROM events WHERE id = ?', [id])).rows || [];
  if (!rows.length) fail('日程不存在', 'NOT_FOUND');
  const dateText = occurrenceId.split('|')[0];
  const date = parseDateOnly(dateText);
  if (!date) fail('日程实例无效', 'INVALID_OCCURRENCE');
  const rangeStart = startOfDay(date);
  const rangeEnd = addDays(rangeStart, 1);
  const match = occurrencesInRange(rows[0], rangeStart, rangeEnd).find(function (item) {
    return item.occurrence_id === occurrenceId;
  });
  if (!match) fail('日程实例不存在', 'NOT_FOUND');
  const completed = payload.completed === true;
  if (completed) {
    await db.exec(
      'INSERT INTO event_completions (event_id, occurrence_id, completed_at) VALUES (?, ?, ?) ON CONFLICT(event_id, occurrence_id) DO UPDATE SET completed_at = excluded.completed_at',
      [id, occurrenceId, nowText()]
    );
  } else {
    await db.exec('DELETE FROM event_completions WHERE event_id = ? AND occurrence_id = ?', [id, occurrenceId]);
  }
  notifyScheduleChanged();
  return { success: true, id: id, occurrence_id: occurrenceId, completed: completed };
}

export async function eventGet(payload) {
  const id = String((payload && payload.id) || '').trim();
  if (!id) fail('缺少日程 ID', 'INVALID_ID');
  const db = await openDb();
  const rows = (await db.query('SELECT * FROM events WHERE id = ?', [id])).rows || [];
  if (!rows.length) fail('日程不存在', 'NOT_FOUND');
  return { success: true, event: rawEvent(rows[0]) };
}

export async function eventSave(payload) {
  payload = payload || {};
  const db = await openDb();
  const requestedId = String(payload.id || '').trim();
  let existing = null;
  if (requestedId) {
    const rows = (await db.query('SELECT * FROM events WHERE id = ?', [requestedId])).rows || [];
    existing = rows[0] || null;
    if (!existing) fail('日程不存在', 'NOT_FOUND');
  }
  const event = normalizeEvent(payload, existing);
  if (!event.id) {
    event.id = 'evt_' + Date.now().toString(36) + '_' + Math.random().toString(36).slice(2, 8);
  }
  const updatedAt = nowText();
  if (existing) {
    await db.exec(
      'UPDATE events SET title = ?, start_at = ?, duration_minutes = ?, all_day = ?, repeat_rule = ?, reminder_minutes = ?, reminder_day = ?, reminder_time = ?, location = ?, description = ?, updated_at = ?, last_reminded_at = \'\' WHERE id = ?',
      [
        event.title, event.start_at, event.duration_minutes, event.all_day, event.repeat_rule,
        event.reminder_minutes, event.reminder_day, event.reminder_time, event.location, event.description, updatedAt, event.id
      ]
    );
    await db.exec('DELETE FROM event_completions WHERE event_id = ?', [event.id]);
  } else {
    await db.exec(
      'INSERT INTO events (id, title, start_at, duration_minutes, all_day, repeat_rule, reminder_minutes, reminder_day, reminder_time, location, description, created_at, updated_at, last_reminded_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \'\')',
      [
        event.id, event.title, event.start_at, event.duration_minutes, event.all_day,
        event.repeat_rule, event.reminder_minutes, event.reminder_day, event.reminder_time,
        event.location, event.description, updatedAt, updatedAt
      ]
    );
  }
  notifyScheduleChanged();
  return { success: true, id: event.id };
}

export async function eventDelete(payload) {
  const id = String((payload && payload.id) || '').trim();
  if (!id) fail('缺少日程 ID', 'INVALID_ID');
  const db = await openDb();
  await db.exec('DELETE FROM events WHERE id = ?', [id]);
  await db.exec('DELETE FROM event_completions WHERE event_id = ?', [id]);
  notifyScheduleChanged();
  return { success: true };
}

function reminderAt(event, occurrence) {
  const start = parseDateTime(occurrence.start);
  if (!start) return null;
  if (event.all_day) {
    const dayOffset = Number(event.reminder_day) === -1 || Number(event.reminder_minutes) === 1440 ? -1 : 0;
    const parts = normalizeClock(event.reminder_time).split(':').map(Number);
    return new Date(start.getFullYear(), start.getMonth(), start.getDate() + dayOffset, parts[0], parts[1]);
  }
  return new Date(start.getTime() - Number(event.reminder_minutes) * 60000);
}

export async function reminderTick() {
  const db = await openDb();
  const rows = (await db.query('SELECT * FROM events WHERE reminder_minutes >= 0')).rows || [];
  const now = new Date();
  const windowStart = new Date(now.getTime() - 90 * 1000);
  const rangeStart = startOfDay(addDays(now, -2));
  const rangeEnd = addDays(startOfDay(now), 3);
  let sent = 0;

  for (const row of rows) {
    const occurrences = occurrencesInRange(row, rangeStart, rangeEnd);
    for (const occurrence of occurrences) {
      if (row.last_reminded_at === occurrence.occurrence_id) continue;
      const at = reminderAt(row, occurrence);
      if (!at || at < windowStart || at > now) continue;
      const body = [];
      body.push(occurrence.all_day ? '全天' : occurrence.time);
      if (occurrence.location) body.push(occurrence.location);
      if (occurrence.description) body.push(occurrence.description.slice(0, 120));
      try {
        await notify.send({
          title: '日程提醒：' + occurrence.title,
          body: body.join(' · '),
          level: 'info'
        });
        await db.exec('UPDATE events SET last_reminded_at = ? WHERE id = ?', [occurrence.occurrence_id, row.id]);
        sent += 1;
      } catch (error) {
        log.warn('日程提醒发送失败：' + (error && error.message ? error.message : String(error)));
      }
    }
  }
  return { success: true, sent: sent };
}
