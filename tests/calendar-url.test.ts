// Tests: Google Calendar event-template URL construction.

import { expect, test } from 'vitest'
import { templateEventUrl } from '../src/shared/calendarUrl'

const START = Date.UTC(2026, 6, 27, 9, 0, 0)
const END = Date.UTC(2026, 6, 27, 9, 30, 0)

test('points at the calendar template action', () => {
  const url = templateEventUrl({ title: 'Overleg', start: START, end: END })
  expect(url.startsWith('https://calendar.google.com/calendar/render?')).toBe(true)
  expect(url).toContain('action=TEMPLATE')
})

test('formats the range as compact UTC timestamps', () => {
  const url = templateEventUrl({ title: 'Overleg', start: START, end: END })
  expect(decodeURIComponent(url)).toContain('dates=20260727T090000Z/20260727T093000Z')
})

test('encodes the title', () => {
  const url = templateEventUrl({ title: 'Overleg & koffie', start: START, end: END })
  expect(url).toContain('text=Overleg+%26+koffie')
})

test('a title with a hash or slash survives a round trip', () => {
  const title = 'Sprint #4 / review'
  const url = templateEventUrl({ title, start: START, end: END })
  expect(new URL(url).searchParams.get('text')).toBe(title)
})

test('an empty title is still a valid url', () => {
  expect(() => new URL(templateEventUrl({ title: '', start: START, end: END }))).not.toThrow()
})
