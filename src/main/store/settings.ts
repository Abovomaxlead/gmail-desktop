/**
 * SQLite persistence for the global key/value `settings` table (JSON-encoded
 * values). getSettings/setSettings read/write the app-wide Settings struct,
 * falling back to DEFAULT_SETTINGS for missing or unrecognized keys; a
 * separate per-account signature cache (`signature:<accountId>` keys) is
 * stored in the same table for offline display and compose seeding.
 */

import type { DB } from './db'
import { DEFAULT_SETTINGS, type Settings } from '../../shared/settings'

// Global key/value settings table. Values are JSON-encoded. Unknown keys in the
// table are tolerated (ignored); missing keys fall back to DEFAULT_SETTINGS.
export function getSettings(db: DB): Settings {
  const rows = db.prepare(`SELECT key, value FROM settings`).all() as { key: string; value: string }[]
  const result: Settings = { ...DEFAULT_SETTINGS }
  for (const row of rows) {
    if (!(row.key in DEFAULT_SETTINGS)) continue // tolerate unknown keys
    try {
      ;(result as unknown as Record<string, unknown>)[row.key] = JSON.parse(row.value)
    } catch {
      // tolerate corrupt value — keep the default
    }
  }
  return result
}

export function setSettings(db: DB, partial: Partial<Settings>): void {
  const upsert = db.prepare(
    `INSERT INTO settings (key, value) VALUES (?, ?)
     ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
  )
  db.transaction(() => {
    for (const [key, value] of Object.entries(partial)) upsert.run(key, JSON.stringify(value))
  })()
}

// Per-account Gmail-signature cache (design Decision 4). Stored in the same
// key/value settings table under `signature:<accountId>` (JSON-encoded string),
// alongside the global keys but outside the typed Settings struct. Used for
// offline display in the General tab and for compose seeding when the active
// account has no fresh server value. Returns null when no cache exists yet.
function signatureCacheKey(accountId: number): string {
  return `signature:${accountId}`
}

export function getSignatureCache(db: DB, accountId: number): string | null {
  const row = db.prepare(`SELECT value FROM settings WHERE key = ?`).get(signatureCacheKey(accountId)) as
    | { value: string }
    | undefined
  if (!row) return null
  try {
    const v: unknown = JSON.parse(row.value)
    return typeof v === 'string' ? v : null
  } catch {
    return null
  }
}

export function setSignatureCache(db: DB, accountId: number, value: string): void {
  db.prepare(
    `INSERT INTO settings (key, value) VALUES (?, ?)
     ON CONFLICT(key) DO UPDATE SET value = excluded.value`,
  ).run(signatureCacheKey(accountId), JSON.stringify(value))
}
