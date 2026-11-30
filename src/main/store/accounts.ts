/**
 * SQLite persistence for the `accounts` table: create/lookup accounts by
 * email, read/update the encrypted refresh token, connection state,
 * notification/badge/color/sound preferences, drag-to-reorder sort order, and
 * local account removal (which cascades to every account-scoped table).
 */

import type { DB } from './db'
import type { AccountRow } from '../../shared/types'
import { DEFAULT_NOTIFY_SOUND, isNotifySoundId, type NotifySoundId } from '../../shared/sound'

interface RawAccount {
  id: number
  email: string
  connection_state: string
  notifications_muted: number
  color: string | null
  badge_enabled: number
  notify_sound: string
}

const ACCOUNT_COLUMNS =
  'id, email, connection_state, notifications_muted, color, badge_enabled, notify_sound'

function toAccount(r: RawAccount): AccountRow {
  return {
    id: r.id,
    email: r.email,
    connectionState: r.connection_state as AccountRow['connectionState'],
    notificationsMuted: r.notifications_muted === 1,
    color: r.color,
    badgeEnabled: r.badge_enabled === 1,
    notifySound: isNotifySoundId(r.notify_sound) ? r.notify_sound : DEFAULT_NOTIFY_SOUND,
  }
}

export function upsertAccount(db: DB, email: string, refreshTokenEnc: Buffer): AccountRow {
  db.prepare(
    `INSERT INTO accounts (email, refresh_token_enc, connection_state)
     VALUES (?, ?, 'connected')
     ON CONFLICT(email) DO UPDATE SET
       refresh_token_enc = excluded.refresh_token_enc,
       connection_state = 'connected'`,
  ).run(email, refreshTokenEnc)
  return getAccountByEmail(db, email)!
}

export function listAccounts(db: DB): AccountRow[] {
  // sort_order is the user's drag-to-reorder position (Accounts settings);
  // it defaults to 0 for every account, so a store that has never been
  // reordered falls back to id (insertion) order — the historical behavior.
  const rows = db.prepare(`SELECT ${ACCOUNT_COLUMNS} FROM accounts ORDER BY sort_order, id`).all() as RawAccount[]
  return rows.map(toAccount)
}

/**
 * Persists a user-defined account order: sort_order becomes the index of each
 * id in `orderedIds`. Consumed by every view through listAccounts, so the
 * order shows up in the account switcher, drop bar, and settings alike.
 */
export function reorderAccounts(db: DB, orderedIds: number[]): void {
  const stmt = db.prepare(`UPDATE accounts SET sort_order = ? WHERE id = ?`)
  db.transaction(() => {
    orderedIds.forEach((id, i) => stmt.run(i, id))
  })()
}

export function getAccountByEmail(db: DB, email: string): AccountRow | null {
  const r = db.prepare(`SELECT ${ACCOUNT_COLUMNS} FROM accounts WHERE email = ?`).get(email) as
    | RawAccount
    | undefined
  return r ? toAccount(r) : null
}

export function getRefreshTokenEnc(db: DB, accountId: number): Buffer | null {
  const r = db.prepare(`SELECT refresh_token_enc FROM accounts WHERE id = ?`).get(accountId) as
    | { refresh_token_enc: Buffer | null }
    | undefined
  return r?.refresh_token_enc ?? null
}

export function setConnectionState(db: DB, accountId: number, state: AccountRow['connectionState']): void {
  db.prepare(`UPDATE accounts SET connection_state = ? WHERE id = ?`).run(state, accountId)
}

export function setNotificationsMuted(db: DB, accountId: number, muted: boolean): void {
  db.prepare(`UPDATE accounts SET notifications_muted = ? WHERE id = ?`).run(muted ? 1 : 0, accountId)
}

// null clears the override (deselect affordance in Settings) back to the
// default accent/hash-color behavior.
export function setColor(db: DB, accountId: number, color: string | null): void {
  db.prepare(`UPDATE accounts SET color = ? WHERE id = ?`).run(color, accountId)
}

export function setBadgeEnabled(db: DB, accountId: number, enabled: boolean): void {
  db.prepare(`UPDATE accounts SET badge_enabled = ? WHERE id = ?`).run(enabled ? 1 : 0, accountId)
}

export function setNotifySound(db: DB, accountId: number, sound: NotifySoundId): void {
  db.prepare(`UPDATE accounts SET notify_sound = ? WHERE id = ?`).run(sound, accountId)
}

// Local sign-out only: deletes the account row. Every account-scoped table
// (labels, threads, messages, outbox, sync_state, image_allowances,
// snoozes, drafts, transfers) references accounts(id) ON DELETE CASCADE, and
// `openDb` turns on `PRAGMA foreign_keys`, so this single delete cascades
// through all of them. Nothing is revoked remotely (no Google API call) —
// this only forgets the account locally.
export function removeAccount(db: DB, accountId: number): void {
  db.prepare(`DELETE FROM accounts WHERE id = ?`).run(accountId)
}
