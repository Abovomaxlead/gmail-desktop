/**
 * Notification gating logic: decides whether a fresh-mail notification
 * should fire right now given a Do Not Disturb flag and a (possibly
 * overnight-wrapping) quiet-hours window.
 */
import type { Settings } from './settings'

export type NotifyGateSettings = Pick<Settings, 'dnd' | 'quietHours'>

/**
 * Whether a fresh-mail notification should be dispatched right now.
 *
 * - `dnd` wins over everything: true means never notify, regardless of
 *   quiet hours.
 * - Quiet hours are evaluated against the LOCAL time of `now`. The window is
 *   start-inclusive, end-exclusive: `start` itself is suppressed, `end`
 *   itself is allowed again.
 * - Windows may wrap past midnight (e.g. 22:00 -> 08:00): the suppressed
 *   range is [start, 24:00) union [00:00, end).
 * - `start === end` denotes an empty window (there is no way to express
 *   "suppress all day" this way) — treated as disabled even if `enabled`
 *   is true.
 */
export function notificationsAllowed(s: NotifyGateSettings, now: Date): boolean {
  if (s.dnd) return false
  if (!s.quietHours.enabled) return true

  const start = toMinutes(s.quietHours.start)
  const end = toMinutes(s.quietHours.end)
  if (start === end) return true // empty window == disabled

  const t = now.getHours() * 60 + now.getMinutes()
  const inWindow = start < end ? t >= start && t < end : t >= start || t < end // overnight wrap
  return !inWindow
}

function toMinutes(hhmm: string): number {
  const [h, m] = hhmm.split(':').map(Number)
  return h * 60 + m
}
