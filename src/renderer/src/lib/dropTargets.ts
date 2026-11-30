/**
 * Drag-and-drop target resolution for cross-account thread copying.
 * Computes which connected accounts a dragged thread can be dropped onto.
 */

import type { AccountRow } from '../../../shared/types'

/**
 * Accounts a dragged thread may be copied *to*: every account except the
 * active one (the drag source is always the active account's list). Order is
 * preserved so the drop bar mirrors the switcher menu ordering.
 */
export function dropTargets(accounts: AccountRow[], activeAccountId: number | null): AccountRow[] {
  return accounts.filter((a) => a.id !== activeAccountId)
}
