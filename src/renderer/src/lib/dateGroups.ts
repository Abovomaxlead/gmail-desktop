/**
 * Thread-list date-grouping logic. Classifies message timestamps into
 * Today/Yesterday/This week/Earlier buckets (relative to an injectable "now")
 * and partitions a list of items into those groups in a fixed display order,
 * dropping empty groups.
 */

import type { InboxType } from '../../../shared/settings'

export type DateGroupLabel = 'Today' | 'Yesterday' | 'This week' | 'Earlier'

// Section tokens for the non-default inbox types. Like the date tokens, the
// English string doubles as a stable lookup id mapped to an i18n key in the UI.
export type InboxSectionLabel = 'Unread' | 'Starred' | 'Important' | 'Everything else'

/** Fixed render order for thread-list date group headers; only non-empty groups are shown. */
export const DATE_GROUP_ORDER: DateGroupLabel[] = ['Today', 'Yesterday', 'This week', 'Earlier']

const DAY_MS = 24 * 60 * 60 * 1000

function startOfCalendarDay(epochMs: number): number {
  const d = new Date(epochMs)
  d.setHours(0, 0, 0, 0)
  return d.getTime()
}

/**
 * Classifies a message timestamp into a thread-list date group, relative to `now`
 * (injected for testability rather than read from the clock here).
 *
 * Boundaries: Today = same calendar day as `now`; Yesterday = the previous calendar
 * day; This week = within the last 7 calendar days but not today/yesterday;
 * Earlier = anything older.
 */
export function dateGroupForTimestamp(epochMs: number, now: number = Date.now()): DateGroupLabel {
  const diffDays = Math.round((startOfCalendarDay(now) - startOfCalendarDay(epochMs)) / DAY_MS)
  if (diffDays <= 0) return 'Today'
  if (diffDays === 1) return 'Yesterday'
  if (diffDays <= 7) return 'This week'
  return 'Earlier'
}

/**
 * Partitions items into date groups, in the fixed DATE_GROUP_ORDER, dropping any
 * group that ends up empty. Item order within each group is preserved.
 */
export function groupByDate<T extends { lastMessageAt: number }>(
  items: readonly T[],
  now: number = Date.now(),
): { label: DateGroupLabel; items: T[] }[] {
  const buckets = new Map<DateGroupLabel, T[]>()
  for (const item of items) {
    const label = dateGroupForTimestamp(item.lastMessageAt, now)
    const bucket = buckets.get(label)
    if (bucket) bucket.push(item)
    else buckets.set(label, [item])
  }
  return DATE_GROUP_ORDER.filter((label) => buckets.has(label)).map((label) => ({
    label,
    items: buckets.get(label) as T[],
  }))
}

// The priority predicate + section header for each non-default inbox type.
const INBOX_SECTION: Record<Exclude<InboxType, 'default'>, { label: InboxSectionLabel; hit: (t: { unread: boolean; labelIds: string[] }) => boolean }> = {
  unread: { label: 'Unread', hit: (t) => t.unread },
  starred: { label: 'Starred', hit: (t) => t.labelIds.includes('STARRED') },
  important: { label: 'Important', hit: (t) => t.labelIds.includes('IMPORTANT') },
}

/**
 * Groups the loaded thread page for display. For the default inbox type this is
 * the date-bucket grouping; the other types float a priority section (unread /
 * starred / important) above an "Everything else" section, preserving input
 * order within each. Empty sections are dropped. The returned `label` is a
 * stable token (date or section) that the UI maps to an i18n key.
 */
export function groupThreads<T extends { lastMessageAt: number; unread: boolean; labelIds: string[] }>(
  items: readonly T[],
  inboxType: InboxType,
  now: number = Date.now(),
): { label: DateGroupLabel | InboxSectionLabel; items: T[] }[] {
  if (inboxType === 'default') return groupByDate(items, now)
  const { label, hit } = INBOX_SECTION[inboxType]
  const primary: T[] = []
  const rest: T[] = []
  for (const item of items) (hit(item) ? primary : rest).push(item)
  const groups: { label: DateGroupLabel | InboxSectionLabel; items: T[] }[] = []
  if (primary.length) groups.push({ label, items: primary })
  if (rest.length) groups.push({ label: 'Everything else', items: rest })
  return groups
}
