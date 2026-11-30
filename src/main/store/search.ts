/**
 * Local full-text thread search over the SQLite store. Translates a parsed
 * search query (free-text terms with OR/negation, from/to/cc/subject, label and
 * `in:` scope, filename, unread/read/starred/important/muted flags,
 * hasAttachment and a date range) into a query against the messages_fts FTS5
 * index joined with threads/messages, returning matching ThreadRows ordered by
 * most recent activity.
 */

import type { DB } from './db'
import type { ThreadRow } from '../../shared/types'
import type { ParsedQuery } from '../../shared/search'
import { getThread } from './threads'

// FTS5 columns: subject, from_addr, to_addrs, body. `cc` and attachment
// filenames are not indexed, so those two filters run as SQL LIKEs instead.
function ftsExpr(pq: ParsedQuery): string {
  const quote = (v: string) => `"${v.replace(/"/g, '')}"`
  // Free text: ALL terms by default, ANY of them when the query used `OR`.
  const terms = pq.text.map(quote)
  const textExpr = terms.length > 1 && pq.anyText ? `(${terms.join(' OR ')})` : terms.join(' ')

  const parts: string[] = []
  if (textExpr) parts.push(textExpr)
  if (pq.from) parts.push(`from_addr:${quote(pq.from)}`)
  if (pq.to) parts.push(`to_addrs:${quote(pq.to)}`)
  if (pq.subject) parts.push(`subject:${quote(pq.subject)}`)
  let expr = parts.join(' ')
  // FTS5 NOT needs something on its left, so an exclude-only query has to match
  // everything first. Nothing to exclude from an empty expression, so skip it.
  if (expr && pq.notText.length > 0) expr += ` NOT (${pq.notText.map(quote).join(' OR ')})`
  return expr
}

// Which label a `in:` scope pins the search to. 'anywhere' deliberately returns
// null: it is how a search reaches spam and trash.
function scopeLabel(scope: ParsedQuery['scope']): string | null {
  if (scope === 'inbox') return 'INBOX'
  if (scope === 'spam') return 'SPAM'
  if (scope === 'trash') return 'TRASH'
  return null
}

const hasLabel = (param: string) =>
  `EXISTS (SELECT 1 FROM json_each(t.label_ids) WHERE json_each.value = @${param})`

export function searchThreads(db: DB, accountId: number, pq: ParsedQuery, limit = 50): ThreadRow[] {
  const fts = ftsExpr(pq)
  // The messages table is needed for anything message-scoped: FTS matches,
  // attachments, cc, and filenames all live there rather than on the thread.
  const needMessages = fts.length > 0 || pq.hasAttachment === true || !!pq.cc || !!pq.filename
  const where: string[] = ['t.account_id = @accountId']
  const params: Record<string, unknown> = { accountId, limit }

  if (fts) {
    where.push('f.messages_fts MATCH @fts')
    params['fts'] = fts
  }
  if (pq.hasAttachment) where.push(`json_array_length(m.attachments) > 0`)
  if (pq.cc) {
    where.push(`m.cc_addrs LIKE @cc`)
    params['cc'] = `%${pq.cc}%`
  }
  if (pq.filename) {
    // attachments is a JSON array of {filename, mimeType, ...}; match any entry.
    where.push(
      `EXISTS (SELECT 1 FROM json_each(m.attachments)
               WHERE json_extract(json_each.value, '$.filename') LIKE @filename)`,
    )
    params['filename'] = `%${pq.filename}%`
  }
  if (pq.unread === true) where.push('t.unread = 1')
  if (pq.unread === false) where.push('t.unread = 0')
  if (pq.starred) {
    where.push(hasLabel('starredLabel'))
    params['starredLabel'] = 'STARRED'
  }
  if (pq.important) {
    where.push(hasLabel('importantLabel'))
    params['importantLabel'] = 'IMPORTANT'
  }
  if (pq.muted) {
    where.push(hasLabel('mutedLabel'))
    params['mutedLabel'] = 'MUTE'
  }
  if (pq.label) {
    where.push(hasLabel('label'))
    params['label'] = pq.label
  }
  const scoped = scopeLabel(pq.scope)
  if (scoped) {
    where.push(hasLabel('scopeLabel'))
    params['scopeLabel'] = scoped
  }
  if (pq.notLabel) {
    where.push(`NOT ${hasLabel('notLabel')}`)
    params['notLabel'] = pq.notLabel
  }
  if (pq.after !== undefined) {
    where.push('t.last_message_at >= @after')
    params['after'] = pq.after
  }
  if (pq.before !== undefined) {
    where.push('t.last_message_at < @before')
    params['before'] = pq.before
  }

  const source = needMessages
    ? `${fts ? 'messages_fts f JOIN messages m ON m.rowid = f.rowid' : 'messages m'}
       JOIN threads t ON t.account_id = m.account_id AND t.id = m.thread_id`
    : 'threads t'
  const rows = db
    .prepare(
      `SELECT DISTINCT t.id FROM ${source} WHERE ${where.join(' AND ')}
       ORDER BY t.last_message_at DESC LIMIT @limit`,
    )
    .all(params) as { id: string }[]
  return rows
    .map((r) => getThread(db, accountId, r.id))
    .filter((t): t is ThreadRow => t !== null)
}
