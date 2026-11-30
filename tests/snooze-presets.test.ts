// Tests: Snooze presets — time offset and label generation.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { snoozePresets } from '../src/renderer/src/lib/snoozePresets'

const NOW = new Date(2026, 0, 7, 12, 0, 0).getTime() // Wednesday, noon

test('three presets with stable ids, in menu order', () => {
  expect(snoozePresets(NOW, t).map((p) => p.id)).toEqual(['laterToday', 'tomorrow', 'nextWeek'])
})

test('laterToday is exactly three hours out', () => {
  const p = snoozePresets(NOW, t).find((x) => x.id === 'laterToday')!
  expect(p.at).toBe(NOW + 3 * 60 * 60 * 1000)
})

test('tomorrow is the next calendar day at 09:00 local', () => {
  const p = snoozePresets(NOW, t).find((x) => x.id === 'tomorrow')!
  const d = new Date(p.at)
  expect([d.getFullYear(), d.getMonth(), d.getDate()]).toEqual([2026, 0, 8])
  expect([d.getHours(), d.getMinutes()]).toEqual([9, 0])
})

test('nextWeek is the following Monday at 09:00 local', () => {
  const p = snoozePresets(NOW, t).find((x) => x.id === 'nextWeek')!
  const d = new Date(p.at)
  expect(d.getDay()).toBe(1)
  expect([d.getFullYear(), d.getMonth(), d.getDate()]).toEqual([2026, 0, 12])
  expect([d.getHours(), d.getMinutes()]).toEqual([9, 0])
})

test('labels come from i18n', () => {
  const labels = snoozePresets(NOW, t).map((p) => p.label)
  expect(labels).toEqual(['Later today (+3h)', 'Tomorrow 9:00', 'Next week Mon 9:00'])
})
