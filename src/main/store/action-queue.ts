/**
 * SQLite persistence for the pending-actions queue: thread mutations that were
 * applied locally but could not reach Gmail because the machine was offline.
 * Mirrors the outbox's shape (enqueue, claim due rows, retry with backoff, drop)
 * so a queued archive survives an app restart and replays when the network
 * returns.
 */

import type { DB } from './db'

// A queued mutation. 'modify' carries the label delta (archive, star, read,
// spam, mute, important, move, label edits all reduce to one); 'trash' is
// Gmail's dedicated endpoint and carries no labels.
export type PendingKind = 'modify' | 'trash'

export interface PendingAction {
  id: number
  accountId: number
  threadId: string
  kind: PendingKind
  add: string[]
  remove: string[]
  attempts: number
  nextAttemptAt: number
  lastError: string | null
}

interface Row {
  id: number
  account_id: number
  thread_id: string
  kind: string
  add_labels: string
  remove_labels: string
  attempts: number
  next_attempt_at: number
  last_error: string | null
}

function parseLabels(json: string): string[] {
  try {
    const v: unknown = JSON.parse(json)
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []
  } catch {
    return []
  }
}

function toAction(r: Row): PendingAction {
  return {
    id: r.id,
    accountId: r.account_id,
    threadId: r.thread_id,
    kind: r.kind === 'trash' ? 'trash' : 'modify',
    add: parseLabels(r.add_labels),
    remove: parseLabels(r.remove_labels),
    attempts: r.attempts,
    nextAttemptAt: r.next_attempt_at,
    lastError: r.last_error,
  }
}

export function enqueueAction(
  db: DB,
  accountId: number,
  threadId: string,
  kind: PendingKind,
  add: string[] = [],
  remove: string[] = [],
  now: number = Date.now(),
): number {
  const info = db
    .prepare(
      `INSERT INTO pending_actions (account_id, thread_id, kind, add_labels, remove_labels, created_at, next_attempt_at)
       VALUES (?, ?, ?, ?, ?, ?, ?)`,
    )
    .run(accountId, threadId, kind, JSON.stringify(add), JSON.stringify(remove), now, now)
  return Number(info.lastInsertRowid)
}

/**
 * Queued actions for an account that are due to be retried, oldest first. Order
 * matters: two mutations on the same thread must replay in the order the user
 * made them, or an "archive then star" ends up as "star then archive".
 */
export function claimDueActions(db: DB, accountId: number, now: number = Date.now()): PendingAction[] {
  const rows = db
    .prepare(
      `SELECT * FROM pending_actions
       WHERE account_id = ? AND next_attempt_at <= ?
       ORDER BY id ASC`,
    )
    .all(accountId, now) as Row[]
  return rows.map(toAction)
}

export function countPendingActions(db: DB, accountId: number): number {
  const row = db.prepare(`SELECT COUNT(*) AS n FROM pending_actions WHERE account_id = ?`).get(accountId) as {
    n: number
  }
  return row.n
}

export function deleteAction(db: DB, id: number): void {
  db.prepare(`DELETE FROM pending_actions WHERE id = ?`).run(id)
}

// Exponential backoff capped at 5 minutes, so a long offline stretch does not
// spin the queue while still recovering quickly once the network is back.
export function backoffMs(attempts: number): number {
  return Math.min(5 * 60_000, 2_000 * 2 ** Math.max(0, attempts - 1))
}

export function failAction(db: DB, id: number, error: string, now: number = Date.now()): void {
  const row = db.prepare(`SELECT attempts FROM pending_actions WHERE id = ?`).get(id) as
    | { attempts: number }
    | undefined
  if (!row) return
  const attempts = row.attempts + 1
  db.prepare(`UPDATE pending_actions SET attempts = ?, next_attempt_at = ?, last_error = ? WHERE id = ?`).run(
    attempts,
    now + backoffMs(attempts),
    error,
    id,
  )
}

// Dropped with the account so a re-added address never replays the old one's
// mutations against it.
export function clearActionsForAccount(db: DB, accountId: number): void {
  db.prepare(`DELETE FROM pending_actions WHERE account_id = ?`).run(accountId)
}
