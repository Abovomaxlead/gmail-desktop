// Tests: free/busy slot maths — workday windows and busy-interval subtraction.

import { expect, test } from 'vitest'
import { openSlots, workdayWindows } from '../src/main/calendar/freebusy'
import type { Interval } from '../src/shared/types'

const H = 60 * 60 * 1000
const M = 60 * 1000

// A fixed Monday 08:00 UTC. Tests use UTC hours so they are timezone-stable.
const MON_08 = Date.UTC(2026, 6, 27, 8, 0, 0)

function win(startMs: number, hours: number): Interval {
  return { start: startMs, end: startMs + hours * H }
}

test('an empty calendar yields back-to-back slots across the window', () => {
  const slots = openSlots([win(MON_08, 2)], [], 30)
  expect(slots).toHaveLength(4)
  expect(slots[0]).toEqual({ start: MON_08, end: MON_08 + 30 * M })
  expect(slots[3]).toEqual({ start: MON_08 + 90 * M, end: MON_08 + 2 * H })
})

test('a busy block in the middle splits the window', () => {
  const busy = [{ start: MON_08 + 30 * M, end: MON_08 + 60 * M }]
  const slots = openSlots([win(MON_08, 2)], busy, 30)
  expect(slots).toEqual([
    { start: MON_08, end: MON_08 + 30 * M },
    { start: MON_08 + 60 * M, end: MON_08 + 90 * M },
    { start: MON_08 + 90 * M, end: MON_08 + 2 * H },
  ])
})

test('overlapping busy blocks are merged, not double-subtracted', () => {
  const busy = [
    { start: MON_08 + 30 * M, end: MON_08 + 90 * M },
    { start: MON_08 + 60 * M, end: MON_08 + 120 * M },
  ]
  expect(openSlots([win(MON_08, 3)], busy, 30)).toEqual([
    { start: MON_08, end: MON_08 + 30 * M },
    { start: MON_08 + 2 * H, end: MON_08 + 150 * M },
    { start: MON_08 + 150 * M, end: MON_08 + 3 * H },
  ])
})

test('adjacent busy blocks leave no phantom gap', () => {
  const busy = [
    { start: MON_08, end: MON_08 + 30 * M },
    { start: MON_08 + 30 * M, end: MON_08 + 60 * M },
  ]
  expect(openSlots([win(MON_08, 2)], busy, 30)).toEqual([
    { start: MON_08 + 60 * M, end: MON_08 + 90 * M },
    { start: MON_08 + 90 * M, end: MON_08 + 2 * H },
  ])
})

test('a fully busy window yields nothing', () => {
  expect(openSlots([win(MON_08, 2)], [win(MON_08, 2)], 30)).toEqual([])
})

test('a busy block covering the whole day yields nothing', () => {
  const allDay = [{ start: MON_08 - 8 * H, end: MON_08 + 16 * H }]
  expect(openSlots([win(MON_08, 2)], allDay, 30)).toEqual([])
})

test('a remainder shorter than the slot length is dropped', () => {
  const busy = [{ start: MON_08 + 40 * M, end: MON_08 + 2 * H }]
  expect(openSlots([win(MON_08, 2)], busy, 30)).toEqual([
    { start: MON_08, end: MON_08 + 30 * M },
  ])
})

test('busy blocks outside the window are ignored', () => {
  const busy = [{ start: MON_08 - 3 * H, end: MON_08 - 1 * H }]
  expect(openSlots([win(MON_08, 1)], busy, 30)).toHaveLength(2)
})

test('workdayWindows skips weekends', () => {
  // Friday 2026-07-31 06:00 UTC → next 4 days covers Sat and Sun.
  const fri = Date.UTC(2026, 6, 31, 6, 0, 0)
  const windows = workdayWindows(fri, 4, 9, 17)
  const days = windows.map((w) => new Date(w.start).getDay())
  expect(days).not.toContain(0)
  expect(days).not.toContain(6)
})

test('workdayWindows clips the first window when the day is already underway', () => {
  const midday = Date.UTC(2026, 6, 27, 12, 0, 0)
  const [first] = workdayWindows(midday, 1, 9, 17)
  expect(first.start).toBeGreaterThanOrEqual(midday)
})

test('workdayWindows drops a day that is already over', () => {
  // 20:00 local is past a 17:00 end, so today contributes no window.
  const evening = Date.UTC(2026, 6, 27, 20, 0, 0)
  const windows = workdayWindows(evening, 1, 9, 17)
  const today = new Date(evening).toDateString()
  expect(windows.some((w) => new Date(w.start).toDateString() === today)).toBe(false)
})

test('every produced window has positive length', () => {
  const windows = workdayWindows(Date.UTC(2026, 6, 27, 6, 0, 0), 7, 9, 17)
  expect(windows.length).toBeGreaterThan(0)
  for (const w of windows) expect(w.end).toBeGreaterThan(w.start)
})

// These fixtures cross an actual EU DST transition, so they are only
// meaningful (and only run) in a Europe-style zone; skip elsewhere so the
// suite is not flaky on a machine in a different timezone.
const TZ = Intl.DateTimeFormat().resolvedOptions().timeZone
const isEuZone = TZ === 'Europe/Amsterdam' || TZ === 'Europe/Brussels' || TZ === 'Europe/Berlin' || TZ === 'Europe/Paris'
const dstTest = isEuZone ? test : test.skip

dstTest('keeps a full working week across the autumn DST fall-back', () => {
  // 2026-10-25 is the EU fall-back. Starting early on the Friday before it,
  // fixed 24h steps would repeat Sunday and drop the final Thursday.
  const start = new Date('2026-10-23T00:30:00').getTime()
  const windows = workdayWindows(start, 7, 9, 17)
  expect(windows).toHaveLength(5)
  const dates = windows.map((w) => new Date(w.start).toDateString())
  expect(new Set(dates).size).toBe(5) // no repeated day
})

dstTest('keeps a full working week across the spring DST jump forward', () => {
  const start = new Date('2026-03-27T00:30:00').getTime()
  const windows = workdayWindows(start, 7, 9, 17)
  expect(windows).toHaveLength(5)
  expect(new Set(windows.map((w) => new Date(w.start).toDateString())).size).toBe(5)
})

dstTest('every window still starts at 09:00 local across a DST week', () => {
  // The whole point of building from a local Date + setHours: 09:00 stays
  // 09:00 wall-clock on both sides of the transition.
  const windows = workdayWindows(new Date('2026-10-23T12:00:00').getTime(), 7, 9, 17)
  const notClipped = windows.slice(1) // the first day is clipped to `now`
  for (const w of notClipped) expect(new Date(w.start).getHours()).toBe(9)
})

test('a non-positive slot length yields no slots instead of looping forever', () => {
  // slotMinutes is hardcoded to 30 by the IPC layer today, but openSlots is
  // exported and the design spec lists a configurable slot length as a future
  // iteration — a zero or negative length must terminate, not spin.
  expect(openSlots([win(MON_08, 2)], [], 0)).toEqual([])
  expect(openSlots([win(MON_08, 2)], [], -30)).toEqual([])
  expect(openSlots([win(MON_08, 2)], [win(MON_08 + 30 * M, 0.5)], 0)).toEqual([])
})
