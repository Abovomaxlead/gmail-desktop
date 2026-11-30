// Tests: Notification gate — quiet hours and DND enforcement.

import { describe, expect, test } from 'vitest'
import { notificationsAllowed } from '../src/shared/notifyGate'

function at(hhmm: string): Date {
  const [h, m] = hhmm.split(':').map(Number)
  return new Date(2026, 0, 1, h, m, 0, 0)
}

describe('notificationsAllowed', () => {
  test.each([
    ['dnd wins over an otherwise-open window', true, { enabled: false, start: '22:00', end: '08:00' }, '12:00', false],
    ['dnd wins over an otherwise-suppressed window', true, { enabled: true, start: '22:00', end: '08:00' }, '23:00', false],
    ['quiet hours disabled -> always allowed', false, { enabled: false, start: '22:00', end: '08:00' }, '23:00', true],
    ['same-day window: inside is suppressed', false, { enabled: true, start: '12:00', end: '14:00' }, '13:00', false],
    ['same-day window: outside is allowed', false, { enabled: true, start: '12:00', end: '14:00' }, '15:00', true],
    ['same-day window: exactly at start is suppressed (inclusive)', false, { enabled: true, start: '12:00', end: '14:00' }, '12:00', false],
    ['same-day window: exactly at end is allowed (exclusive)', false, { enabled: true, start: '12:00', end: '14:00' }, '14:00', true],
    ['overnight wrap: before midnight is suppressed', false, { enabled: true, start: '22:00', end: '08:00' }, '23:30', false],
    ['overnight wrap: after midnight is suppressed', false, { enabled: true, start: '22:00', end: '08:00' }, '00:30', false],
    ['overnight wrap: daytime is allowed', false, { enabled: true, start: '22:00', end: '08:00' }, '12:00', true],
    ['overnight wrap: exactly at start is suppressed (inclusive)', false, { enabled: true, start: '22:00', end: '08:00' }, '22:00', false],
    ['overnight wrap: exactly at end is allowed (exclusive)', false, { enabled: true, start: '22:00', end: '08:00' }, '08:00', true],
    ['start === end is treated as a disabled (empty) window', false, { enabled: true, start: '09:00', end: '09:00' }, '09:00', true],
  ] as const)('%s', (_label, dnd, quietHours, nowHHMM, expected) => {
    expect(notificationsAllowed({ dnd, quietHours }, at(nowHHMM))).toBe(expected)
  })
})
