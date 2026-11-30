/**
 * SQLite persistence and queue logic for cross-account label/message copy
 * jobs (the `transfers` table): enqueue, claim-next for two connected
 * accounts, mark done/failed with backoff, recover interrupted jobs, dedupe
 * already-copied messages against still-existing target labels, and forget
 * transfers tied to a deleted label.
 */

import type { DB } from './db'
import type { TransferRow } from '../../shared/types'

export const TRANSFER_MAX_ATTEMPTS = 5
export const TRANSFER_BACKOFF_BASE_MS = 30_000

interface Raw {
  id: number
  source_account_id: number
  target_account_id: number
  message_id: string
  thread_subject: string
  target_label_id: string
  unread: number
  kind: string
  target_message_id: string | null
  state: string
  attempts: number
  last_error: string | null
}

const COLS = 'id, source_account_id, target_account_id, message_id, thread_subject, target_label_id, unread, kind, target_message_id, state, attempts, last_error'

function toRow(r: Raw): TransferRow {
  return {
    id: r.id,
    sourceAccountId: r.source_account_id,
    targetAccountId: r.target_account_id,
    messageId: r.message_id,
    threadSubject: r.thread_subject,
    targetLabelId: r.target_label_id,
    unread: r.unread === 1,
    kind: r.kind === 'label' ? 'label' : 'copy',
    targetMessageId: r.target_message_id,
    state: r.state as TransferRow['state'],
    attempts: r.attempts,
    lastError: r.last_error,
  }
}

export type EnqueueTransfer = Omit<TransferRow, 'id' | 'state' | 'attempts' | 'lastError' | 'kind' | 'targetMessageId'> & {
  kind?: 'copy' | 'label'
  targetMessageId?: string | null
}

export function enqueueTransfers(db: DB, rows: EnqueueTransfer[]): void {
  const stmt = db.prepare(
    `INSERT INTO transfers (source_account_id, target_account_id, message_id, thread_subject, target_label_id, unread, kind, target_message_id)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
  )
  db.transaction(() => {
    for (const r of rows) {
      stmt.run(
        r.sourceAccountId, r.targetAccountId, r.messageId, r.threadSubject, r.targetLabelId,
        r.unread ? 1 : 0, r.kind ?? 'copy', r.targetMessageId ?? null,
      )
    }
  })()
}

export function claimNextTransfer(db: DB, now: number): TransferRow | null {
  const r = db
    .prepare(
      `UPDATE transfers SET state = 'copying', attempts = attempts + 1
       WHERE id = (
         SELECT t.id FROM transfers t
         JOIN accounts src ON src.id = t.source_account_id
         JOIN accounts tgt ON tgt.id = t.target_account_id
         WHERE t.state = 'pending' AND t.next_attempt_at <= ?
           AND src.connection_state = 'connected' AND tgt.connection_state = 'connected'
         ORDER BY t.id LIMIT 1
       )
       RETURNING ${COLS}`,
    )
    .get(now) as Raw | undefined
  return r ? toRow(r) : null
}

export function markTransferDone(db: DB, id: number, targetMessageId?: string | null): void {
  if (targetMessageId != null) {
    db.prepare(`UPDATE transfers SET state = 'done', last_error = NULL, target_message_id = ? WHERE id = ?`).run(targetMessageId, id)
  } else {
    db.prepare(`UPDATE transfers SET state = 'done', last_error = NULL WHERE id = ?`).run(id)
  }
}

/** Backfill the resolved target-account message id onto a row (used by 'label' rows). */
export function setTargetMessageId(db: DB, id: number, targetMessageId: string): void {
  db.prepare(`UPDATE transfers SET target_message_id = ? WHERE id = ?`).run(targetMessageId, id)
}

export function markTransferFailed(db: DB, id: number, error: string, now: number): void {
  const r = db.prepare(`SELECT attempts FROM transfers WHERE id = ?`).get(id) as { attempts: number } | undefined
  if (!r) return
  if (r.attempts >= TRANSFER_MAX_ATTEMPTS) {
    db.prepare(`UPDATE transfers SET state = 'failed', last_error = ? WHERE id = ?`).run(error, id)
  } else {
    db.prepare(`UPDATE transfers SET state = 'pending', last_error = ?, next_attempt_at = ? WHERE id = ?`).run(
      error, now + TRANSFER_BACKOFF_BASE_MS * 2 ** (r.attempts - 1), id,
    )
  }
}

export function retryTransfer(db: DB, id: number): void {
  db.prepare(`UPDATE transfers SET state = 'pending', attempts = 0, next_attempt_at = 0 WHERE id = ? AND state = 'failed'`).run(id)
}

export function discardTransfer(db: DB, id: number): void {
  db.prepare(`DELETE FROM transfers WHERE id = ? AND state = 'failed'`).run(id)
}

export function recoverInterruptedTransfers(db: DB): number {
  return db
    .prepare(
      `UPDATE transfers SET state = 'failed',
         last_error = 'interrupted — the copy may or may not have completed; retry manually'
       WHERE state = 'copying'`,
    )
    .run().changes
}

export interface LabelDragTargets {
  /** Source messages not yet in the target account — import them under the label. */
  toImport: string[]
  /** Source messages already in the target account under some OTHER label — just add this label. */
  toApply: { messageId: string; targetMessageId: string | null }[]
}

export function planLabelTargets(
  db: DB,
  sourceAccountId: number,
  targetAccountId: number,
  messageIds: string[],
  targetLabelId: string,
): LabelDragTargets {
  const empty: LabelDragTargets = { toImport: [], toApply: [] }
  if (messageIds.length === 0) return empty
  // Every still-live copy row for these messages (a copy counts only while the
  // label it landed under still exists — a deleted label means the copy is gone).
  const rows = db
    .prepare(
      `SELECT t.message_id, t.target_label_id, t.target_message_id FROM transfers t
       WHERE t.source_account_id = ? AND t.target_account_id = ?
         AND t.state IN ('pending', 'copying', 'done')
         AND t.message_id IN (SELECT value FROM json_each(?))
         AND EXISTS (
           SELECT 1 FROM labels l
           WHERE l.account_id = t.target_account_id AND l.id = t.target_label_id
         )`,
    )
    .all(sourceAccountId, targetAccountId, JSON.stringify(messageIds)) as {
    message_id: string
    target_label_id: string
    target_message_id: string | null
  }[]

  const byMessage = new Map<string, { underLabel: boolean; targetMessageId: string | null }>()
  for (const r of rows) {
    const prev = byMessage.get(r.message_id) ?? { underLabel: false, targetMessageId: null }
    byMessage.set(r.message_id, {
      underLabel: prev.underLabel || r.target_label_id === targetLabelId,
      targetMessageId: prev.targetMessageId ?? r.target_message_id,
    })
  }

  const toImport: string[] = []
  const toApply: { messageId: string; targetMessageId: string | null }[] = []
  for (const messageId of messageIds) {
    const hit = byMessage.get(messageId)
    if (!hit) toImport.push(messageId) // never copied here yet
    else if (hit.underLabel) continue // already under (or queued for) this label — nothing to do
    else toApply.push({ messageId, targetMessageId: hit.targetMessageId })
  }
  return { toImport, toApply }
}

export function forgetTransfersForLabel(
  db: DB,
  targetAccountId: number,
  targetLabelId: string,
): number {
  return db
    .prepare(`DELETE FROM transfers WHERE target_account_id = ? AND target_label_id = ?`)
    .run(targetAccountId, targetLabelId).changes
}

export function listActiveTransfers(db: DB): TransferRow[] {
  const rows = db.prepare(`SELECT ${COLS} FROM transfers WHERE state != 'done' ORDER BY id DESC`).all() as Raw[]
  return rows.map(toRow)
}
