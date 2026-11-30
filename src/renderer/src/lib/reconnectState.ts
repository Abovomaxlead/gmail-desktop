/**
 * Derives the reconnect UI's state from the account list: which accounts Google
 * has disconnected, and whether the blocking modal should open. The modal is
 * shown once per account per app run — "Later" records the currently broken
 * accounts, so it reappears only when a different account drops out. Pure
 * functions so this is testable without a DOM.
 */

import type { AccountRow, ReconnectResult } from '../../../shared/types'
import type { TFunction } from '../i18n'

export type ConnectionAccount = Pick<AccountRow, 'id' | 'email' | 'connectionState'>

/**
 * Localized message for a failed reconnect, or null when it succeeded. Shared by
 * the dialog (inline, per row) and the bar/account-switcher path (toast) so both
 * word the same failure identically. `t` is threaded in rather than imported so
 * this stays a pure function.
 */
export function reconnectErrorMessage(result: ReconnectResult, t: TFunction): string | null {
  if (result.ok) return null
  switch (result.reason) {
    case 'wrong_account':
      return t('reconnect.wrongAccount', { actual: result.actual, expected: result.expected })
    case 'unknown_account':
      return t('reconnect.unknownAccount')
    case 'failed':
      // result.message is Google's / the flow's own wording — interpolated, not translated.
      return t('reconnect.failed', { error: result.message })
  }
}

export function disconnectedAccounts<T extends ConnectionAccount>(accounts: T[]): T[] {
  return accounts.filter((a) => a.connectionState === 'reconnect_needed')
}

export function unpromptedDisconnected<T extends ConnectionAccount>(
  accounts: T[],
  promptedIds: ReadonlySet<number>,
): T[] {
  return disconnectedAccounts(accounts).filter((a) => !promptedIds.has(a.id))
}

export function shouldPromptReconnect(accounts: ConnectionAccount[], promptedIds: ReadonlySet<number>): boolean {
  return unpromptedDisconnected(accounts, promptedIds).length > 0
}
