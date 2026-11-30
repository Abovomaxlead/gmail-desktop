/**
 * Targeted account reconnect: re-runs the OAuth consent flow with the broken
 * account's address as `login_hint`, then verifies that the account Google
 * actually signed in as is the one that needed reconnecting. On a mismatch it
 * persists nothing — otherwise picking the wrong account in Google's chooser
 * would silently add a second account and leave the broken one broken. Every
 * side effect is injected so the decision logic is testable without Electron.
 */

import type { ReconnectResult } from '../../shared/types'

export interface ReconnectDeps {
  /** Address of the account that needs reconnecting; also used as the login hint. */
  expectedEmail: string
  runFlow: (loginHint: string) => Promise<{ refreshToken: string; accessToken: string }>
  fetchEmail: (accessToken: string) => Promise<string>
  /** Only called on a verified match. */
  persist: (email: string, refreshToken: string) => void
}

export function sameEmail(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}

export async function performReconnect(deps: ReconnectDeps): Promise<ReconnectResult> {
  let refreshToken: string
  let accessToken: string
  try {
    ;({ refreshToken, accessToken } = await deps.runFlow(deps.expectedEmail))
  } catch (e) {
    // Covers the user closing the browser tab, the 5-minute loopback timeout,
    // and Google returning an error — all leave the store untouched.
    return { ok: false, reason: 'failed', message: String(e) }
  }

  let actual: string
  try {
    actual = await deps.fetchEmail(accessToken)
  } catch (e) {
    return { ok: false, reason: 'failed', message: String(e) }
  }

  if (!sameEmail(actual, deps.expectedEmail)) {
    return { ok: false, reason: 'wrong_account', expected: deps.expectedEmail, actual }
  }

  deps.persist(actual, refreshToken)
  return { ok: true, email: actual }
}
