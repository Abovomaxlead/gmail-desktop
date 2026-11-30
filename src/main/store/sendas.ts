/**
 * Per-account send-as alias cache. Stores the account's verified From addresses
 * in the existing key/value `settings` table under `sendas:<accountId>` (the
 * same pattern as the signature cache), so the composer's From picker opens
 * instantly and keeps working offline instead of waiting on a Gmail round-trip.
 */

import type { DB } from './db'
import type { SendAsAlias } from '../../shared/sendAs'

function sendAsCacheKey(accountId: number): string {
  return `sendas:${accountId}`
}

// Narrow an untrusted parsed value to a SendAsAlias. The cache is our own JSON,
// but a shape change between app versions must degrade to "no cache" rather than
// hand the composer a half-typed alias.
function asAlias(v: unknown): SendAsAlias | null {
  if (typeof v !== 'object' || v === null) return null
  const o = v as Record<string, unknown>
  if (typeof o.email !== 'string' || !o.email) return null
  return {
    email: o.email,
    displayName: typeof o.displayName === 'string' ? o.displayName : '',
    isPrimary: o.isPrimary === true,
    isDefault: o.isDefault === true,
    verified: o.verified === true,
    signature: typeof o.signature === 'string' ? o.signature : '',
  }
}

// The cached alias list, or an empty list when nothing is cached yet. Never
// throws: a missing or corrupt row reads as "no aliases known", which the
// composer treats as "account address only".
export function getSendAsCache(db: DB, accountId: number): SendAsAlias[] {
  const row = db.prepare(`SELECT value FROM settings WHERE key = ?`).get(sendAsCacheKey(accountId)) as
    | { value: string }
    | undefined
  if (!row) return []
  try {
    const parsed: unknown = JSON.parse(row.value)
    if (!Array.isArray(parsed)) return []
    return parsed.map(asAlias).filter((a): a is SendAsAlias => a !== null)
  } catch {
    return []
  }
}

export function setSendAsCache(db: DB, accountId: number, aliases: SendAsAlias[]): void {
  db.prepare(
    `INSERT INTO settings (key, value) VALUES (?, ?)
     ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
  ).run(sendAsCacheKey(accountId), JSON.stringify(aliases))
}

// Dropped together with the account so a re-added address never inherits stale
// aliases (accounts.ts removes the account row itself).
export function clearSendAsCache(db: DB, accountId: number): void {
  db.prepare(`DELETE FROM settings WHERE key = ?`).run(sendAsCacheKey(accountId))
}
