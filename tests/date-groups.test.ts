// Tests: Message date grouping — classifies timestamps into Today/Yesterday/This week/Earlier.

import { expect, test } from 'vitest'
import { dateGroupForTimestamp, groupByDate } from '../src/renderer/src/lib/dateGroups'

const NOW = new Date('2026-07-13T15:00:00').getTime()
const DAY = 24 * 60 * 60 * 1000

test('classifies a timestamp from today as Today', () => {
  const todayMorning = new Date('2026-07-13T06:00:00').getTime()
  expect(dateGroupForTimestamp(todayMorning, NOW)).toBe('Today')
})

test('classifies a timestamp from the previous calendar day as Yesterday', () => {
  const yesterday = new Date('2026-07-12T23:59:00').getTime()
  expect(dateGroupForTimestamp(yesterday, NOW)).toBe('Yesterday')
})

test('classifies 2 calendar days back as This week', () => {
  expect(dateGroupForTimestamp(NOW - 2 * DAY, NOW)).toBe('This week')
})

test('classifies exactly 7 calendar days back as This week', () => {
  const sevenDaysBack = new Date('2026-07-06T09:00:00').getTime()
  expect(dateGroupForTimestamp(sevenDaysBack, NOW)).toBe('This week')
})

test('classifies 8 calendar days back as Earlier', () => {
  const eightDaysBack = new Date('2026-07-05T23:00:00').getTime()
  expect(dateGroupForTimestamp(eightDaysBack, NOW)).toBe('Earlier')
})

test('classifies a timestamp from months ago as Earlier', () => {
  const monthsAgo = new Date('2026-04-02T16:40:00').getTime()
  expect(dateGroupForTimestamp(monthsAgo, NOW)).toBe('Earlier')
})

test('treats a future timestamp as Today (defensive default)', () => {
  expect(dateGroupForTimestamp(NOW + DAY, NOW)).toBe('Today')
})

test('groupByDate buckets items in the fixed group order, dropping empty groups', () => {
  const items = [
    { id: 'a', lastMessageAt: NOW },
    { id: 'b', lastMessageAt: NOW - 8 * DAY },
    { id: 'c', lastMessageAt: NOW - 1 * DAY },
    { id: 'd', lastMessageAt: NOW - 3 * DAY },
  ]
  const groups = groupByDate(items, NOW)
  expect(groups.map((g) => g.label)).toEqual(['Today', 'Yesterday', 'This week', 'Earlier'])
  expect(groups.map((g) => g.items.map((i) => i.id))).toEqual([['a'], ['c'], ['d'], ['b']])
})

test('groupByDate omits groups with no items', () => {
  const items = [{ id: 'a', lastMessageAt: NOW }]
  const groups = groupByDate(items, NOW)
  expect(groups).toEqual([{ label: 'Today', items: [{ id: 'a', lastMessageAt: NOW }] }])
})

test('groupByDate returns an empty array for an empty list', () => {
  expect(groupByDate([], NOW)).toEqual([])
})
