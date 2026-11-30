/**
 * Per-account Gmail settings-scope (gmail.settings.basic) state and the
 * typed error shapes settings IPC handlers return instead of throwing:
 * ScopeError (token lacks the scope — renderer shows a reconnect banner) and
 * Unavailable (API-surfaced but not applicable to this account). Includes
 * scopeInsufficient(), which detects a 403 insufficient-scope error.
 */
export type SettingsScopeState = 'ok' | 'insufficient' | 'unknown'

// Typed result returned by every settings IPC handler when the account's
// token lacks gmail.settings.basic — instead of throwing a raw API error the
// handler returns this so the renderer can render the reconnect banner.
export interface ScopeError {
  scopeError: true
}

export function isScopeError(v: unknown): v is ScopeError {
  return typeof v === 'object' && v !== null && (v as { scopeError?: unknown }).scopeError === true
}

// Typed result for a settings operation that the API surfaces but cannot be
// fulfilled for this account — e.g. the sendAs list has no primary alias, so
// there is no signature to read and nothing safe to PATCH. Distinct from a
// scope gap (reconnect fixes that); unavailable means "not applicable here".
export interface Unavailable {
  unavailable: true
}

export function isUnavailable(v: unknown): v is Unavailable {
  return typeof v === 'object' && v !== null && (v as { unavailable?: unknown }).unavailable === true
}

// True only when an error is BOTH a 403 AND carries an insufficient-scope
// marker. Google returns 403 with reason 'insufficientPermissions' or the
// detail 'ACCESS_TOKEN_SCOPE_INSUFFICIENT' when the access token is missing a
// required scope; any other 403 is a genuine permission denial, not a
// reconnect-fixable scope gap. Pure — accepts anything the catch block sees.
export function scopeInsufficient(err: unknown): boolean {
  if (typeof err !== 'object' || err === null) return false
  const e = err as { status?: unknown; message?: unknown }
  const message = typeof e.message === 'string' ? e.message : ''
  const has403 = e.status === 403 || /\b403\b/.test(message)
  const marker = message.includes('insufficientPermissions') || message.includes('ACCESS_TOKEN_SCOPE_INSUFFICIENT')
  return has403 && marker
}
