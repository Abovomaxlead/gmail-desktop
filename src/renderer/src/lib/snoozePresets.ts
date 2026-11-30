/**
 * Computes the snooze preset options (Later today / Tomorrow / Next week)
 * with their resolved timestamps, shared by ThreadList's row-hover menu and
 * the `b` shortcut. Pure — the clock is injected so tests can pin a fixed date.
 */

import type { TFunction } from '../i18n'

// The snooze preset menu, shared by ThreadList's row-hover menu and the `b`
// shortcut (which snoozes straight to 'tomorrow'). Pure: the clock is
// injected so tests can pin a fixed Wednesday.
export type SnoozePresetId = 'laterToday' | 'tomorrow' | 'nextWeek'

export interface SnoozePreset {
  id: SnoozePresetId
  label: string
  at: number
}

export function snoozePresets(nowMs: number, t: TFunction): SnoozePreset[] {
  const now = new Date(nowMs)
  const later = new Date(now)
  later.setHours(now.getHours() + 3)
  const tomorrow = new Date(now)
  tomorrow.setDate(now.getDate() + 1)
  tomorrow.setHours(9, 0, 0, 0)
  const nextWeek = new Date(now)
  nextWeek.setDate(now.getDate() + ((8 - now.getDay()) % 7 || 7))
  nextWeek.setHours(9, 0, 0, 0)
  return [
    { id: 'laterToday', label: t('threadList.snoozeLaterToday'), at: later.getTime() },
    { id: 'tomorrow', label: t('threadList.snoozeTomorrow'), at: tomorrow.getTime() },
    { id: 'nextWeek', label: t('threadList.snoozeNextWeek'), at: nextWeek.getTime() },
  ]
}
