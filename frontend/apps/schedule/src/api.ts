export interface Occurrence {
  id: string
  occurrence_id: string
  title: string
  start: string
  end: string
  date: string
  time: string
  all_day: boolean
  duration: number
  repeat: string
  reminder: number
  location: string
  description: string
}

export interface RawEvent {
  id: string
  title: string
  start: string
  duration: number
  all_day: boolean
  repeat: string
  reminder: number
  reminder_day: number
  reminder_time: string
  location: string
  description: string
}

export interface EventPayload {
  id?: string
  title: string
  start: string
  duration: number
  all_day: boolean
  repeat: string
  reminder: number
  reminder_day: number
  reminder_time: string
  location: string
  description: string
}

export interface AgendaGroup {
  label: string
  items: Occurrence[]
}

export interface HolidayDay {
  date: string
  name: string
  off: boolean
}

function bridge(): any {
  const value = (window as any).bf
  if (!value || typeof value.call !== 'function') {
    const error: any = new Error('BF_SDK_MISSING')
    error.fail_code = 'BF_SDK_MISSING'
    throw error
  }
  return value
}

async function invoke(method: string, payload?: Record<string, unknown>): Promise<any> {
  return await bridge().call(method, payload || {})
}

export async function listOccurrences(start: string, end: string): Promise<Occurrence[]> {
  const result = await invoke('eventList', { start, end })
  if (result && result.success === false) throw result
  return Array.isArray(result && result.items) ? result.items : []
}

export async function getEvent(id: string): Promise<RawEvent> {
  const result = await invoke('eventGet', { id })
  if (result && result.success === false) throw result
  return result.event
}

export async function saveEvent(payload: EventPayload): Promise<string> {
  const result = await invoke('eventSave', payload as unknown as Record<string, unknown>)
  if (result && result.success === false) throw result
  return String((result && result.id) || '')
}

export async function deleteEvent(id: string): Promise<void> {
  const result = await invoke('eventDelete', { id })
  if (result && result.success === false) throw result
}

export async function getHolidays(year: number): Promise<HolidayDay[]> {
  const result = await invoke('holidayGet', { year })
  if (result && result.success === false) throw result
  return Array.isArray(result && result.days) ? result.days : []
}
