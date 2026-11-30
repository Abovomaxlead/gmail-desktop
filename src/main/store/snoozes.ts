/**
 * SQLite persistence for the `snoozes` table: schedule/cancel a thread's
 * snooze wake time, list an account's currently snoozed threads (joined with
 * thread data), count snoozes, and find snoozes across all accounts whose
 * wake time has passed (for the snooze-wake background job).
 */

import type { DB } from './db'
import type { SnoozedThread } from '../../shared/types'
import { getThread } from './threads'

export function addSnooze(db: DB, accountId: number, threadId: string, wakeAt: number): void {
  db.prepare(
    `INSERT INTO snoozes (account_id, thread_id, wake_at) VALUES (?, ?, ?)
     ON CONFLICT(account_id, thread_id) DO UPDATE SET wake_at = excluded.wake_at`,
  ).run(accountId, threadId, wakeAt)
}

export function removeSnooze(db: DB, accountId: number, threadId: string): void {
  db.prepare(`DELETE FROM snoozes WHERE account_id = ? AND thread_id = ?`).run(accountId, threadId)
}

export function listSnoozedThreads(db: DB, accountId: number): SnoozedThread[] {
  const rows = db
    .prepare(`SELECT thread_id, wake_at FROM snoozes WHERE account_id = ? ORDER BY wake_at`)
    .all(accountId) as { thread_id: string; wake_at: number }[]
  return rows
    .map((r) => {
      const t = getThread(db, accountId, r.thread_id)
      return t ? { ...t, wakeAt: r.wake_at } : null
    })
    .filter((t): t is SnoozedThread => t !== null)
}

export function countSnoozes(db: DB, accountId: number): number {
  const r = db.prepare(`SELECT COUNT(*) AS n FROM snoozes WHERE account_id = ?`).get(accountId) as { n: number }
  return r.n
}

export function dueSnoozes(db: DB, now: number): { accountId: number; threadId: string }[] {
  const rows = db
    .prepare(`SELECT account_id, thread_id FROM snoozes WHERE wake_at <= ? ORDER BY wake_at`)
    .all(now) as { account_id: number; thread_id: string }[]
  return rows.map((r) => ({ accountId: r.account_id, threadId: r.thread_id }))
}
