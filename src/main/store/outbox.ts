/**
 * SQLite persistence and queue logic for the local send outbox (the `outbox`
 * table), backing the undo-send/offline-send flow: enqueue, cancel-while-
 * pending, claim-next-for-sending with attempt tracking, mark sent/failed with
 * exponential backoff, recover items stuck 'sending' after a crash, and list
 * an account's non-sent outbox items.
 */

import type { DB } from './db'
import { getSettings } from './settings'
import type { ComposePayload, OutboxRow, OutboxState } from '../../shared/types'

export const MAX_ATTEMPTS = 5
export const BACKOFF_BASE_MS = 30_000

// The undo-send hold applied to a freshly-enqueued message, read FRESH from
// the settings store at enqueue time so a changed "Undo send window" takes
// effect on the very next send (no cached constant).
export function undoWindowMs(db: DB): number {
  return getSettings(db).undoSendSeconds * 1000
}

interface RawOutbox {
  id: number
  account_id: number
  payload: string
  state: string
  attempts: number
  next_attempt_at: number
  last_error: string | null
}

const COLS = 'id, account_id, payload, state, attempts, next_attempt_at, last_error'

function toRow(r: RawOutbox): OutboxRow {
  return {
    id: r.id,
    accountId: r.account_id,
    payload: JSON.parse(r.payload) as ComposePayload,
    state: r.state as OutboxState,
    attempts: r.attempts,
    nextAttemptAt: r.next_attempt_at,
    lastError: r.last_error,
  }
}

export function enqueue(
  db: DB,
  accountId: number,
  payload: ComposePayload,
  delayMs = 0,
  now = Date.now(),
): number {
  const res = db
    .prepare(`INSERT INTO outbox (account_id, payload, state, next_attempt_at) VALUES (?, ?, 'pending', ?)`)
    .run(accountId, JSON.stringify(payload), delayMs > 0 ? now + delayMs : 0)
  return Number(res.lastInsertRowid)
}

export function cancelPending(db: DB, id: number): ComposePayload | null {
  const r = db
    .prepare(`DELETE FROM outbox WHERE id = ? AND state = 'pending' RETURNING payload`)
    .get(id) as { payload: string } | undefined
  return r ? (JSON.parse(r.payload) as ComposePayload) : null
}

export function discardOutboxItem(db: DB, id: number): void {
  db.prepare(`DELETE FROM outbox WHERE id = ? AND state = 'failed'`).run(id)
}

export function claimNext(db: DB, accountId: number, now: number): OutboxRow | null {
  const r = db
    .prepare(
      `UPDATE outbox SET state = 'sending', attempts = attempts + 1
       WHERE id = (
         SELECT id FROM outbox
         WHERE account_id = ? AND state = 'pending' AND next_attempt_at <= ?
         ORDER BY id LIMIT 1
       )
       RETURNING ${COLS}`,
    )
    .get(accountId, now) as RawOutbox | undefined
  return r ? toRow(r) : null
}

export function markSent(db: DB, id: number): void {
  db.prepare(`UPDATE outbox SET state = 'sent', last_error = NULL WHERE id = ?`).run(id)
}

export function markFailed(db: DB, id: number, error: string, now: number): void {
  const r = db.prepare(`SELECT attempts FROM outbox WHERE id = ?`).get(id) as { attempts: number } | undefined
  if (!r) return
  if (r.attempts >= MAX_ATTEMPTS) {
    db.prepare(`UPDATE outbox SET state = 'failed', last_error = ? WHERE id = ?`).run(error, id)
  } else {
    db.prepare(`UPDATE outbox SET state = 'pending', last_error = ?, next_attempt_at = ? WHERE id = ?`).run(
      error,
      now + BACKOFF_BASE_MS * 2 ** (r.attempts - 1),
      id,
    )
  }
}

export function retryOutboxItem(db: DB, id: number): void {
  db.prepare(`UPDATE outbox SET state = 'pending', attempts = 0, next_attempt_at = 0 WHERE id = ? AND state = 'failed'`).run(id)
}

export function recoverInterrupted(db: DB): number {
  return db
    .prepare(
      `UPDATE outbox SET state = 'failed',
         last_error = 'interrupted — may or may not have been sent; retry manually'
       WHERE state = 'sending'`,
    )
    .run().changes
}

export function listOutbox(db: DB, accountId: number): OutboxRow[] {
  const rows = db
    .prepare(`SELECT ${COLS} FROM outbox WHERE account_id = ? AND state != 'sent' ORDER BY id DESC`)
    .all(accountId) as RawOutbox[]
  return rows.map(toRow)
}
