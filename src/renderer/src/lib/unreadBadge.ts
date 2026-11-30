/**
 * Unread-count badge helpers. Aggregates per-account unread counts into a
 * single total (respecting each account's badgeEnabled opt-out) and formats
 * that total into a capped badge string, shared by the in-app account
 * switcher badge and the OS taskbar overlay icon (see badge.ts).
 */

import type { AccountRow } from '../../../shared/types'

/**
 * Aggregates per-account unread counts (the `unread:counts` IPC path) into
 * the header's single aggregate badge number, excluding accounts that
 * opted out via `badgeEnabled=false`. This does NOT affect the per-account
 * numbers shown in the account-switcher menu — those read `counts[a.id]`
 * directly and stay visible regardless of badgeEnabled.
 */
export function aggregateUnreadBadge(
  accounts: Pick<AccountRow, 'id' | 'badgeEnabled'>[],
  counts: Record<number, number>,
): number {
  return accounts.reduce((sum, a) => (a.badgeEnabled ? sum + (counts[a.id] ?? 0) : sum), 0)
}

/**
 * Formats an unread total for a badge: empty when zero (badge hidden), the
 * number up to 99, and '99+' above that. Shared by the in-app account-switcher
 * badge and the OS taskbar overlay so both cap identically.
 */
export function badgeText(count: number): string {
  if (count <= 0) return ''
  return count > 99 ? '99+' : String(count)
}
