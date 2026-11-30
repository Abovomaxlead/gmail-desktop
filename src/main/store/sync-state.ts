/**
 * SQLite persistence for the `sync_state` table, one row per account tracking
 * Gmail sync progress: the latest history ID for incremental sync, and the
 * backfill cursor/completion flag for the initial full-mailbox backfill.
 */

import type { DB } from './db'

export interface SyncStateRow {
  historyId: string | null
  backfillCursor: string | null
  backfillDone: boolean
}

export function getSyncState(db: DB, accountId: number): SyncStateRow {
  const r = db
    .prepare(`SELECT history_id, backfill_cursor, backfill_done FROM sync_state WHERE account_id = ?`)
    .get(accountId) as { history_id: string | null; backfill_cursor: string | null; backfill_done: number } | undefined
  return {
    historyId: r?.history_id ?? null,
    backfillCursor: r?.backfill_cursor ?? null,
    backfillDone: r?.backfill_done === 1,
  }
}

function upsert(db: DB, accountId: number, col: string, value: string | number | null): void {
  db.prepare(
    `INSERT INTO sync_state (account_id, ${col}) VALUES (?, ?)
     ON CONFLICT(account_id) DO UPDATE SET ${col} = excluded.${col}`,
  ).run(accountId, value)
}

export function setHistoryId(db: DB, accountId: number, historyId: string): void {
  upsert(db, accountId, 'history_id', historyId)
}

export function setBackfillCursor(db: DB, accountId: number, cursor: string | null): void {
  upsert(db, accountId, 'backfill_cursor', cursor)
}

export function markBackfillDone(db: DB, accountId: number): void {
  upsert(db, accountId, 'backfill_done', 1)
}
