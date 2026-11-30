/**
 * Free/busy lookup and the pure slot maths behind the compose "propose times"
 * picker. workdayWindows() turns "the next N workdays, 09:00-17:00 local" into
 * absolute intervals — the one place local time and DST are reasoned about —
 * and openSlots() subtracts busy intervals from those windows and chunks the
 * remainder into fixed-length slots. FreeBusyClient wraps the Calendar
 * freebusy.query endpoint. Read-only: nothing here creates or edits events.
 */

import type { TokenSource } from '../gmail/client'
import type { Interval } from '../../shared/types'

const BASE = 'https://www.googleapis.com/calendar/v3/freeBusy'

export class CalendarApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

// Local-time working windows for the next `days` calendar days, weekends
// skipped and the first window clipped to `nowMs`. Building each window from a
// local Date (rather than adding fixed offsets) is what keeps this correct
// across a DST transition: 09:00 stays 09:00 wall-clock either side of it.
export function workdayWindows(
  nowMs: number,
  days: number,
  startHour: number,
  endHour: number,
): Interval[] {
  const out: Interval[] = []
  for (let i = 0; i < days; i++) {
    // Calendar-day arithmetic, not nowMs + i * DAY_MS: adding a fixed 24h
    // drifts across a DST transition, repeating one local date and dropping
    // the last day of the span.
    const day = new Date(nowMs)
    day.setDate(day.getDate() + i)
    const weekday = day.getDay()
    if (weekday === 0 || weekday === 6) continue
    const start = new Date(day)
    start.setHours(startHour, 0, 0, 0)
    const end = new Date(day)
    end.setHours(endHour, 0, 0, 0)
    const from = Math.max(start.getTime(), nowMs)
    if (from < end.getTime()) out.push({ start: from, end: end.getTime() })
  }
  return out
}

// Merge overlapping/adjacent intervals so subtraction cannot double-count.
function merge(intervals: Interval[]): Interval[] {
  const sorted = [...intervals].sort((a, b) => a.start - b.start)
  const out: Interval[] = []
  for (const cur of sorted) {
    const last = out[out.length - 1]
    if (last && cur.start <= last.end) last.end = Math.max(last.end, cur.end)
    else out.push({ ...cur })
  }
  return out
}

// Subtract `busy` from each window, then chunk what is left into slots of
// `slotMinutes`. A trailing remainder shorter than a full slot is dropped —
// offering a 12-minute meeting is worse than offering nothing.
export function openSlots(windows: Interval[], busy: Interval[], slotMinutes: number): Interval[] {
  const slotMs = slotMinutes * 60 * 1000
  // A zero or negative slot length would make the chunking loops below never
  // advance past their bound — an infinite loop, not a wrong answer. Callers
  // hardcode 30 today, but this is exported and the slot length is slated to
  // become configurable, so refuse the input rather than hang.
  if (slotMs <= 0) return []
  const blocked = merge(busy)
  const out: Interval[] = []
  for (const w of windows) {
    let cursor = w.start
    for (const b of blocked) {
      if (b.end <= cursor || b.start >= w.end) continue
      for (let s = cursor; s + slotMs <= Math.min(b.start, w.end); s += slotMs) {
        out.push({ start: s, end: s + slotMs })
      }
      cursor = Math.max(cursor, b.end)
    }
    for (let s = cursor; s + slotMs <= w.end; s += slotMs) {
      out.push({ start: s, end: s + slotMs })
    }
  }
  return out
}

export class FreeBusyClient {
  constructor(
    private tokens: TokenSource,
    private fetchFn: typeof fetch = fetch,
  ) {}

  async query(timeMin: number, timeMax: number): Promise<Interval[]> {
    const token = await this.tokens.getAccessToken()
    const res = await this.fetchFn(BASE, {
      method: 'POST',
      headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
      body: JSON.stringify({
        timeMin: new Date(timeMin).toISOString(),
        timeMax: new Date(timeMax).toISOString(),
        items: [{ id: 'primary' }],
      }),
    })
    if (!res.ok) throw new CalendarApiError(await res.text(), res.status)
    const body = (await res.json()) as {
      calendars?: Record<string, { busy?: { start: string; end: string }[] }>
    }
    const busy = body.calendars?.primary?.busy ?? []
    return busy.map((b) => ({ start: Date.parse(b.start), end: Date.parse(b.end) }))
  }
}
