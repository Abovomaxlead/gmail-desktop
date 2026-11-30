/**
 * SQLite persistence for the `image_allowances` table, which tracks which
 * senders (per account) the user has approved for auto-loading external
 * images in message bodies.
 */

import type { DB } from './db'

export function isImageAllowed(db: DB, accountId: number, senderEmail: string): boolean {
  return (
    db
      .prepare(`SELECT 1 FROM image_allowances WHERE account_id = ? AND sender_email = ?`)
      .get(accountId, senderEmail.toLowerCase()) !== undefined
  )
}

export function allowImages(db: DB, accountId: number, senderEmail: string): void {
  db.prepare(`INSERT OR IGNORE INTO image_allowances (account_id, sender_email) VALUES (?, ?)`).run(
    accountId,
    senderEmail.toLowerCase(),
  )
}
