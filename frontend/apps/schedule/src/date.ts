export interface CalendarCell {
  date: string
  day: number
  inMonth: boolean
}

function pad2(value: number): string {
  return value < 10 ? `0${value}` : String(value)
}

export function dateKey(date: Date): string {
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`
}

export function parseDateKey(value: string): Date {
  const [year, month, day] = value.split('-').map(Number)
  return new Date(year, (month || 1) - 1, day || 1)
}

export function addDays(date: Date, days: number): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + days)
}

export function addMonths(date: Date, months: number): Date {
  return new Date(date.getFullYear(), date.getMonth() + months, 1)
}

export function todayKey(): string {
  return dateKey(new Date())
}

export function monthCells(year: number, month: number): CalendarCell[] {
  const first = new Date(year, month, 1)
  const start = addDays(first, -first.getDay())
  const cells: CalendarCell[] = []
  for (let index = 0; index < 42; index += 1) {
    const date = addDays(start, index)
    cells.push({
      date: dateKey(date),
      day: date.getDate(),
      inMonth: date.getMonth() === month,
    })
  }
  return cells
}

export function monthRange(year: number, month: number): { start: string; end: string } {
  const cells = monthCells(year, month)
  return { start: cells[0].date, end: cells[cells.length - 1].date }
}

export function weekdayIndex(value: string): number {
  return parseDateKey(value).getDay()
}

export function dayNumber(value: string): number {
  return parseDateKey(value).getDate()
}

export function timeLabel(date: Date): string {
  return `${pad2(date.getHours())}:${pad2(date.getMinutes())}`
}

export function nextHalfHour(): string {
  const date = new Date()
  const minutes = date.getMinutes()
  if (minutes < 30) {
    date.setMinutes(30, 0, 0)
  } else if (date.getHours() < 23 || minutes < 30) {
    date.setHours(date.getHours() + 1, 0, 0, 0)
  } else {
    date.setHours(23, 30, 0, 0)
  }
  return timeLabel(date)
}

export function rangeEnd(start: string, days: number): string {
  return dateKey(addDays(parseDateKey(start), days))
}

export function formatIsoLocal(value: string): string {
  return value.replace('T', ' ').slice(0, 16)
}
