/**
 * SQLite persistence for the `labels` table. replaceLabels reconciles a fresh
 * Gmail labels sync (upserting names/type/color while preserving locally-set
 * visibility when Gmail omits it, and deleting labels no longer present);
 * listLabelRows returns labels with per-label total/unread thread counts;
 * setLabelVisibility updates a label's list/message visibility.
 */

import type { DB } from './db'
import type { GmailApiLabel, LabelListVisibility, MessageListVisibility } from '../gmail/api-types'
import type { LabelRow } from '../../shared/types'

function normList(v: string | null): LabelListVisibility {
  return v === 'labelHide' || v === 'labelShowIfUnread' ? v : 'labelShow'
}
function normMsg(v: string | null): MessageListVisibility {
  return v === 'hide' ? 'hide' : 'show'
}

export function replaceLabels(db: DB, accountId: number, labels: GmailApiLabel[]): void {
  // COALESCE keeps any locally-set visibility when Gmail omits the field on a
  // later sync (Gmail only returns non-default visibility for some labels).
  const upsert = db.prepare(
    `INSERT INTO labels (account_id, id, name, type, color, label_list_visibility, message_list_visibility)
     VALUES (?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET
       name = excluded.name,
       type = excluded.type,
       color = excluded.color,
       label_list_visibility = COALESCE(excluded.label_list_visibility, labels.label_list_visibility),
       message_list_visibility = COALESCE(excluded.message_list_visibility, labels.message_list_visibility)`,
  )
  db.transaction(() => {
    for (const l of labels)
      upsert.run(
        accountId,
        l.id,
        l.name,
        l.type,
        l.color?.backgroundColor ?? null,
        l.labelListVisibility ?? null,
        l.messageListVisibility ?? null,
      )
    const keep = JSON.stringify(labels.map((l) => l.id))
    db.prepare(`DELETE FROM labels WHERE account_id = ? AND id NOT IN (SELECT value FROM json_each(?))`).run(accountId, keep)
  })()
}

export function setLabelVisibility(
  db: DB,
  accountId: number,
  labelId: string,
  labelList: LabelListVisibility,
  messageList: MessageListVisibility,
): void {
  db.prepare(
    `UPDATE labels SET label_list_visibility = ?, message_list_visibility = ? WHERE account_id = ? AND id = ?`,
  ).run(labelList, messageList, accountId, labelId)
}

export function listLabelRows(db: DB, accountId: number): LabelRow[] {
  const rows = db
    .prepare(
      `SELECT id, name, type, color, label_list_visibility, message_list_visibility
       FROM labels WHERE account_id = ? ORDER BY type DESC, name`,
    )
    .all(accountId) as {
    id: string
    name: string
    type: string
    color: string | null
    label_list_visibility: string | null
    message_list_visibility: string | null
  }[]
  // Total (non-trash) and unread thread counts carrying this label.
  const countStmt = db.prepare(
    `SELECT
       COUNT(*) AS n,
       COALESCE(SUM(CASE WHEN threads.unread = 1 THEN 1 ELSE 0 END), 0) AS u
     FROM threads
     WHERE account_id = ?
       AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = ?)
       AND NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'TRASH')`,
  )
  return rows.map((r) => {
    const c = countStmt.get(accountId, r.id) as { n: number; u: number }
    return {
      id: r.id,
      name: r.name,
      type: r.type === 'system' ? 'system' : 'user',
      color: r.color,
      count: c.n,
      unreadCount: c.u,
      labelListVisibility: normList(r.label_list_visibility),
      messageListVisibility: normMsg(r.message_list_visibility),
    }
  })
}
