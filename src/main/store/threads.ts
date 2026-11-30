/**
 * Core SQLite persistence for synced mail: the `threads` and `messages`
 * tables. Provides upserts for threads/messages, label-scoped listing and
 * counting (including the synthetic ARCHIVE and ALL views derived from label
 * union predicates), per-thread message lookup, label mutation, deletion, and
 * inbox unread count — the main read/write surface the rest of the app's mail
 * views are built on.
 */

import type { DB } from './db'
import type { MessageRow, ThreadRow, AttachmentMeta } from '../../shared/types'
import type { InboxType } from '../../shared/settings'

// The inbox-type sort floats a priority group to the top; the base order is
// always newest-first. STARRED/IMPORTANT presence is read from the label_ids
// JSON via json_each, matching labelPredicate's approach.
function sortPrefix(sort: InboxType): string {
  switch (sort) {
    case 'unread':
      return 'unread DESC, '
    case 'starred':
      return `(EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'STARRED')) DESC, `
    case 'important':
      return `(EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'IMPORTANT')) DESC, `
    default:
      return ''
  }
}

interface RawThread {
  id: string
  snippet: string
  subject: string
  participants: string
  last_message_at: number
  unread: number
  label_ids: string
}

interface RawMessage {
  id: string
  thread_id: string
  from_addr: string
  to_addrs: string
  cc_addrs: string
  subject: string
  date: number
  header_date: number | null
  message_id_header: string
  references_header: string
  body_html: string | null
  body_text: string | null
  attachments: string
  label_ids: string
}

const THREAD_COLS = 'id, snippet, subject, participants, last_message_at, unread, label_ids'
const MESSAGE_COLS =
  'id, thread_id, from_addr, to_addrs, cc_addrs, subject, date, header_date, message_id_header, references_header, body_html, body_text, attachments, label_ids'

function toThread(r: RawThread): ThreadRow {
  return {
    id: r.id,
    snippet: r.snippet,
    subject: r.subject,
    participants: r.participants,
    lastMessageAt: r.last_message_at,
    unread: r.unread === 1,
    labelIds: JSON.parse(r.label_ids) as string[],
  }
}

function toMessage(r: RawMessage): MessageRow {
  return {
    id: r.id,
    threadId: r.thread_id,
    from: r.from_addr,
    to: r.to_addrs,
    cc: r.cc_addrs,
    subject: r.subject,
    date: r.date,
    headerDate: r.header_date,
    messageIdHeader: r.message_id_header,
    referencesHeader: r.references_header,
    bodyHtml: r.body_html,
    bodyText: r.body_text,
    attachments: JSON.parse(r.attachments) as AttachmentMeta[],
    labelIds: JSON.parse(r.label_ids) as string[],
  }
}

export function upsertThread(db: DB, accountId: number, t: ThreadRow): void {
  db.prepare(
    `INSERT INTO threads (account_id, ${THREAD_COLS})
     VALUES (?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET
       snippet = excluded.snippet, subject = excluded.subject, participants = excluded.participants,
       last_message_at = excluded.last_message_at, unread = excluded.unread, label_ids = excluded.label_ids`,
  ).run(accountId, t.id, t.snippet, t.subject, t.participants, t.lastMessageAt, t.unread ? 1 : 0, JSON.stringify(t.labelIds))
}

export function upsertMessages(db: DB, accountId: number, msgs: MessageRow[]): void {
  const stmt = db.prepare(
    `INSERT INTO messages (account_id, ${MESSAGE_COLS})
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET
       thread_id = excluded.thread_id, from_addr = excluded.from_addr, to_addrs = excluded.to_addrs,
       cc_addrs = excluded.cc_addrs, subject = excluded.subject, date = excluded.date,
       header_date = excluded.header_date,
       message_id_header = excluded.message_id_header, references_header = excluded.references_header,
       body_html = excluded.body_html, body_text = excluded.body_text, attachments = excluded.attachments,
       label_ids = excluded.label_ids`,
  )
  db.transaction(() => {
    for (const m of msgs) {
      stmt.run(
        accountId, m.id, m.threadId, m.from, m.to, m.cc, m.subject, m.date, m.headerDate,
        m.messageIdHeader, m.referencesHeader, m.bodyHtml, m.bodyText, JSON.stringify(m.attachments),
        JSON.stringify(m.labelIds),
      )
    }
  })()
}

// ARCHIVE is a synthetic view (no such Gmail label exists): a thread is
// "archived" when its label union carries none of INBOX/SPAM/TRASH/DRAFT
// *and* it isn't purely mail you sent — i.e. at least one message in the
// thread lacks the SENT label. That per-message check is why this can't be
// derived from the thread-level label union alone (which only tells you
// SENT is present *somewhere* in the thread, not that it's on every message).
const ARCHIVE_PREDICATE = `
  NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value IN ('INBOX','SPAM','TRASH','DRAFT'))
  AND EXISTS (
    SELECT 1 FROM messages
    WHERE messages.account_id = threads.account_id AND messages.thread_id = threads.id
      AND NOT EXISTS (SELECT 1 FROM json_each(messages.label_ids) WHERE json_each.value = 'SENT')
  )
`

function labelPredicate(labelId: string): { sql: string; params: Record<string, unknown> } {
  if (labelId === 'ALL') {
    return {
      sql: `NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value IN ('SPAM','TRASH'))`,
      params: {},
    }
  }
  if (labelId === 'ARCHIVE') {
    return { sql: ARCHIVE_PREDICATE, params: {} }
  }
  return {
    sql: `EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = @labelId)`,
    params: { labelId },
  }
}

export function listThreadsByLabel(
  db: DB,
  accountId: number,
  labelId: string,
  limit = 50,
  offset = 0,
  sort: InboxType = 'default',
): ThreadRow[] {
  const { sql, params } = labelPredicate(labelId)
  const rows = db
    .prepare(
      `SELECT ${THREAD_COLS} FROM threads
       WHERE account_id = @accountId AND ${sql}
       ORDER BY ${sortPrefix(sort)}last_message_at DESC, id DESC LIMIT @limit OFFSET @offset`,
    )
    .all({ accountId, limit, offset, ...params }) as RawThread[]
  return rows.map(toThread)
}

export function countThreadsByLabel(db: DB, accountId: number, labelId: string): number {
  const { sql, params } = labelPredicate(labelId)
  const r = db
    .prepare(`SELECT COUNT(*) AS n FROM threads WHERE account_id = @accountId AND ${sql}`)
    .get({ accountId, ...params }) as { n: number }
  return r.n
}

export function listThreads(db: DB, accountId: number, limit = 50, offset = 0, sort: InboxType = 'default'): ThreadRow[] {
  return listThreadsByLabel(db, accountId, 'INBOX', limit, offset, sort)
}

export function getThread(db: DB, accountId: number, threadId: string): ThreadRow | null {
  const r = db.prepare(`SELECT ${THREAD_COLS} FROM threads WHERE account_id = ? AND id = ?`).get(accountId, threadId) as
    | RawThread
    | undefined
  return r ? toThread(r) : null
}

export function getMessages(db: DB, accountId: number, threadId: string): MessageRow[] {
  const rows = db
    .prepare(`SELECT ${MESSAGE_COLS} FROM messages WHERE account_id = ? AND thread_id = ? ORDER BY date ASC`)
    .all(accountId, threadId) as RawMessage[]
  return rows.map(toMessage)
}

export function getMessageLabelIds(db: DB, accountId: number, messageId: string): string[] | null {
  const r = db.prepare(`SELECT label_ids FROM messages WHERE account_id = ? AND id = ?`).get(accountId, messageId) as
    | { label_ids: string }
    | undefined
  return r ? (JSON.parse(r.label_ids) as string[]) : null
}

// Label ids of the thread a message belongs to. In-app label changes are written
// to threads.label_ids (see setThreadLabels), while messages.label_ids only
// refreshes on a full Gmail message sync — so a freshly applied label lives here.
export function getThreadLabelIdsForMessage(db: DB, accountId: number, messageId: string): string[] | null {
  const r = db
    .prepare(
      `SELECT t.label_ids FROM messages m
       JOIN threads t ON t.account_id = m.account_id AND t.id = m.thread_id
       WHERE m.account_id = ? AND m.id = ?`,
    )
    .get(accountId, messageId) as { label_ids: string } | undefined
  return r ? (JSON.parse(r.label_ids) as string[]) : null
}

export function setThreadLabels(db: DB, accountId: number, threadId: string, add: string[], remove: string[]): void {
  const t = getThread(db, accountId, threadId)
  if (!t) return
  const labels = new Set(t.labelIds)
  for (const l of add) labels.add(l)
  for (const l of remove) labels.delete(l)
  db.prepare(`UPDATE threads SET label_ids = ?, unread = ? WHERE account_id = ? AND id = ?`).run(
    JSON.stringify([...labels]),
    labels.has('UNREAD') ? 1 : 0,
    accountId,
    threadId,
  )
}

export function deleteThreadRows(db: DB, accountId: number, threadId: string): void {
  db.transaction(() => {
    db.prepare(`DELETE FROM messages WHERE account_id = ? AND thread_id = ?`).run(accountId, threadId)
    db.prepare(`DELETE FROM threads WHERE account_id = ? AND id = ?`).run(accountId, threadId)
  })()
}

export function inboxUnreadCount(db: DB, accountId: number): number {
  const r = db
    .prepare(
      `SELECT COUNT(*) AS n FROM threads
       WHERE account_id = ? AND unread = 1
         AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'INBOX')`,
    )
    .get(accountId) as { n: number }
  return r.n
}
