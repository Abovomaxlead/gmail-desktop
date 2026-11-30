/**
 * SQLite persistence for locally cached drafts (the `drafts` table): upsert,
 * list, delete, and count draft rows per account, plus replaceDraftRows which
 * reconciles a freshly-fetched remote snapshot with any drafts autosaved
 * locally after the snapshot was taken.
 */

import type { DB } from './db'
import type { ComposePayload, DraftRow } from '../../shared/types'

export function upsertDraftRow(db: DB, accountId: number, row: DraftRow): void {
  db.prepare(
    `INSERT INTO drafts (account_id, draft_id, payload, updated_at) VALUES (?, ?, ?, ?)
     ON CONFLICT(account_id, draft_id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at`,
  ).run(accountId, row.draftId, JSON.stringify(row.payload), row.updatedAt)
}

export function listDraftRows(db: DB, accountId: number): DraftRow[] {
  const rows = db
    .prepare(`SELECT draft_id, payload, updated_at FROM drafts WHERE account_id = ? ORDER BY updated_at DESC`)
    .all(accountId) as { draft_id: string; payload: string; updated_at: number }[]
  return rows.map((r) => ({ draftId: r.draft_id, payload: JSON.parse(r.payload) as ComposePayload, updatedAt: r.updated_at }))
}

export function deleteDraftRow(db: DB, accountId: number, draftId: string): void {
  db.prepare(`DELETE FROM drafts WHERE account_id = ? AND draft_id = ?`).run(accountId, draftId)
}

export function countDrafts(db: DB, accountId: number): number {
  const r = db.prepare(`SELECT COUNT(*) AS n FROM drafts WHERE account_id = ?`).get(accountId) as { n: number }
  return r.n
}

// Replaces the local snapshot with a freshly-fetched remote one, without
// clobbering drafts that were autosaved locally *after* the snapshot was
// taken (e.g. while the listDrafts/getDraft round trip was in flight).
// - Rows last touched at or before snapshotAt are stale and can be dropped.
// - Rows touched after snapshotAt are newer than what we just fetched and
//   must survive until the next refresh reconciles them.
export function replaceDraftRows(db: DB, accountId: number, rows: DraftRow[], snapshotAt: number): void {
  db.transaction(() => {
    db.prepare(`DELETE FROM drafts WHERE account_id = ? AND updated_at <= ?`).run(accountId, snapshotAt)
    const upsert = db.prepare(
      `INSERT INTO drafts (account_id, draft_id, payload, updated_at) VALUES (?, ?, ?, ?)
       ON CONFLICT(account_id, draft_id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at
       WHERE drafts.updated_at <= ?`,
    )
    for (const r of rows) upsert.run(accountId, r.draftId, JSON.stringify(r.payload), r.updatedAt, snapshotAt)
  })()
}
