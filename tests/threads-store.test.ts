// Tests: Thread/message storage — database operations and queries.

import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import {
  countThreadsByLabel,
  deleteThreadRows,
  getMessages,
  getThread,
  inboxUnreadCount,
  listThreads,
  listThreadsByLabel,
  setThreadLabels,
  upsertMessages,
  upsertThread,
} from '../src/main/store/threads'
import { mapThread } from '../src/main/gmail/mapping'
import { threadFull } from './fixtures/thread-full'
import type { MessageRow, ThreadRow } from '../src/shared/types'

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  return { db, accountId: upsertAccount(db, 'a@example.com', Buffer.from('rt')).id }
}

const mkThread = (over: Partial<ThreadRow>): ThreadRow => ({
  id: 'tX',
  snippet: 's',
  subject: 'subj',
  participants: 'p',
  lastMessageAt: 1,
  unread: false,
  labelIds: ['INBOX'],
  ...over,
})

const mkMessage = (over: Partial<MessageRow>): MessageRow => ({
  id: 'mX',
  threadId: 'tX',
  from: 'someone@example.com',
  to: 'me@example.com',
  cc: '',
  subject: 'subj',
  date: 1,
  headerDate: null,
  messageIdHeader: '',
  referencesHeader: '',
  bodyHtml: null,
  bodyText: null,
  attachments: [],
  labelIds: [],
  ...over,
})

test('upsert + listThreads returns INBOX threads newest first', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't-old', lastMessageAt: 100 }))
  upsertThread(db, accountId, mkThread({ id: 't-new', lastMessageAt: 200 }))
  upsertThread(db, accountId, mkThread({ id: 't-archived', lastMessageAt: 300, labelIds: ['SENT'] }))
  expect(listThreads(db, accountId).map((t) => t.id)).toEqual(['t-new', 't-old'])
})

test('upsertThread twice keeps one row with updated fields', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', snippet: 'first' }))
  upsertThread(db, accountId, mkThread({ id: 't1', snippet: 'second', unread: true }))
  const t = getThread(db, accountId, 't1')!
  expect(t.snippet).toBe('second')
  expect(t.unread).toBe(true)
  expect(listThreads(db, accountId)).toHaveLength(1)
})

test('messages round-trip through the store', () => {
  const { db, accountId } = setup()
  const { thread, messages } = mapThread(threadFull)
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  const back = getMessages(db, accountId, 't1')
  expect(back).toHaveLength(2)
  expect(back[0].id).toBe('m1') // oldest first
  expect(back[1].bodyHtml).toBe('<p>Reply html</p>')
  expect(back[1].attachments[0].filename).toBe('q3.pdf')
  expect(back[0].labelIds).toEqual(['INBOX'])
  expect(back[1].labelIds).toEqual(['INBOX', 'UNREAD'])
  expect(back[1].headerDate).toBe(Date.parse('Tue, 03 Jul 2024 10:15:00 +0000'))
  expect(back[0].headerDate).toBeNull() // m1 has no Date header
})

test('setThreadLabels updates labels and derives unread', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', unread: true, labelIds: ['INBOX', 'UNREAD'] }))
  setThreadLabels(db, accountId, 't1', [], ['UNREAD'])
  expect(getThread(db, accountId, 't1')!.unread).toBe(false)
  setThreadLabels(db, accountId, 't1', ['UNREAD'], [])
  expect(getThread(db, accountId, 't1')!.unread).toBe(true)
  setThreadLabels(db, accountId, 't1', [], ['INBOX'])
  expect(listThreads(db, accountId)).toHaveLength(0) // archived → out of inbox
})

test('deleteThreadRows removes the thread and its messages', () => {
  const { db, accountId } = setup()
  const { thread, messages } = mapThread(threadFull)
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  deleteThreadRows(db, accountId, 't1')
  expect(getThread(db, accountId, 't1')).toBeNull()
  expect(getMessages(db, accountId, 't1')).toHaveLength(0)
})

test('inboxUnreadCount counts unread INBOX threads only', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', unread: true, labelIds: ['INBOX', 'UNREAD'] }))
  upsertThread(db, accountId, mkThread({ id: 't2', unread: false }))
  upsertThread(db, accountId, mkThread({ id: 't3', unread: true, labelIds: ['UNREAD'] }))
  expect(inboxUnreadCount(db, accountId)).toBe(1)
})

test('accounts are isolated from each other', () => {
  const { db, accountId } = setup()
  const other = upsertAccount(db, 'b@example.com', Buffer.from('rt2')).id
  upsertThread(db, accountId, mkThread({ id: 't1' }))
  expect(listThreads(db, other)).toHaveLength(0)
})

test('ARCHIVE synthetic view: received thread with no inbox/spam/trash/draft label is archived', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', labelIds: [] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm1', threadId: 't1', labelIds: [] })])
  expect(listThreadsByLabel(db, accountId, 'ARCHIVE').map((t) => t.id)).toEqual(['t1'])
  expect(countThreadsByLabel(db, accountId, 'ARCHIVE')).toBe(1)
})

test('ARCHIVE synthetic view: a thread you replied to is archived (SENT on one message, not all)', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', labelIds: ['SENT'] }))
  upsertMessages(db, accountId, [
    mkMessage({ id: 'm1', threadId: 't1', labelIds: [] }),
    mkMessage({ id: 'm2', threadId: 't1', labelIds: ['SENT'] }),
  ])
  expect(listThreadsByLabel(db, accountId, 'ARCHIVE').map((t) => t.id)).toEqual(['t1'])
  expect(countThreadsByLabel(db, accountId, 'ARCHIVE')).toBe(1)
})

test('ARCHIVE synthetic view: a sent-only thread (all messages SENT) is excluded', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', labelIds: ['SENT'] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm1', threadId: 't1', labelIds: ['SENT'] })])
  expect(listThreadsByLabel(db, accountId, 'ARCHIVE').map((t) => t.id)).toEqual([])
  expect(countThreadsByLabel(db, accountId, 'ARCHIVE')).toBe(0)
})

test('ARCHIVE synthetic view excludes inboxed, spammed, trashed, and draft threads', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't-inbox', labelIds: ['INBOX'] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm-inbox', threadId: 't-inbox', labelIds: [] })])
  upsertThread(db, accountId, mkThread({ id: 't-spam', labelIds: ['SPAM'] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm-spam', threadId: 't-spam', labelIds: [] })])
  upsertThread(db, accountId, mkThread({ id: 't-trash', labelIds: ['TRASH'] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm-trash', threadId: 't-trash', labelIds: [] })])
  upsertThread(db, accountId, mkThread({ id: 't-draft', labelIds: ['DRAFT'] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm-draft', threadId: 't-draft', labelIds: ['DRAFT'] })])
  expect(listThreadsByLabel(db, accountId, 'ARCHIVE')).toEqual([])
  expect(countThreadsByLabel(db, accountId, 'ARCHIVE')).toBe(0)
})

test('countThreadsByLabel matches listThreadsByLabel for a plain label', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', labelIds: ['SENT'] }))
  upsertThread(db, accountId, mkThread({ id: 't2', labelIds: ['INBOX'] }))
  expect(countThreadsByLabel(db, accountId, 'SENT')).toBe(1)
  expect(listThreadsByLabel(db, accountId, 'SENT').map((t) => t.id)).toEqual(['t1'])
})

// --- Task 3c: pagination (offset windowing, totals, empty view, last partial page) ---

test('listThreadsByLabel offset windowing: stable ordering, no dup/skip across page boundaries', () => {
  const { db, accountId } = setup()
  for (let i = 1; i <= 5; i++) {
    upsertThread(db, accountId, mkThread({ id: `t${i}`, lastMessageAt: i, labelIds: ['INBOX'] }))
  }
  const page0 = listThreadsByLabel(db, accountId, 'INBOX', 2, 0).map((t) => t.id)
  const page1 = listThreadsByLabel(db, accountId, 'INBOX', 2, 2).map((t) => t.id)
  const page2 = listThreadsByLabel(db, accountId, 'INBOX', 2, 4).map((t) => t.id) // last partial page
  expect(page0).toEqual(['t5', 't4'])
  expect(page1).toEqual(['t3', 't2'])
  expect(page2).toEqual(['t1'])
  // concatenated pages match the unpaginated full ordering exactly: no dup, no skip
  expect([...page0, ...page1, ...page2]).toEqual(
    listThreadsByLabel(db, accountId, 'INBOX', 50, 0).map((t) => t.id),
  )
})

test('listThreadsByLabel last-page partial window returns only the remaining rows', () => {
  const { db, accountId } = setup()
  for (let i = 1; i <= 3; i++) {
    upsertThread(db, accountId, mkThread({ id: `t${i}`, lastMessageAt: i, labelIds: ['INBOX'] }))
  }
  expect(listThreadsByLabel(db, accountId, 'INBOX', 2, 2).map((t) => t.id)).toEqual(['t1'])
})

test('listThreadsByLabel offset beyond total returns empty, count is unaffected', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', labelIds: ['INBOX'] }))
  expect(listThreadsByLabel(db, accountId, 'INBOX', 50, 50)).toEqual([])
  expect(countThreadsByLabel(db, accountId, 'INBOX')).toBe(1)
})

test('listThreadsByLabel + countThreadsByLabel on an empty view return [] and 0', () => {
  const { db, accountId } = setup()
  expect(listThreadsByLabel(db, accountId, 'INBOX', 50, 0)).toEqual([])
  expect(countThreadsByLabel(db, accountId, 'INBOX')).toBe(0)
})

test('ARCHIVE pagination: total via countThreadsByLabel matches paginated listing across pages', () => {
  const { db, accountId } = setup()
  for (let i = 1; i <= 3; i++) {
    upsertThread(db, accountId, mkThread({ id: `a${i}`, lastMessageAt: i, labelIds: [] }))
    upsertMessages(db, accountId, [mkMessage({ id: `am${i}`, threadId: `a${i}`, labelIds: [] })])
  }
  expect(countThreadsByLabel(db, accountId, 'ARCHIVE')).toBe(3)
  expect(listThreadsByLabel(db, accountId, 'ARCHIVE', 2, 0).map((t) => t.id)).toEqual(['a3', 'a2'])
  expect(listThreadsByLabel(db, accountId, 'ARCHIVE', 2, 2).map((t) => t.id)).toEqual(['a1']) // last partial page
})

test('listThreads (inbox convenience wrapper) supports offset too', () => {
  const { db, accountId } = setup()
  for (let i = 1; i <= 3; i++) {
    upsertThread(db, accountId, mkThread({ id: `t${i}`, lastMessageAt: i, labelIds: ['INBOX'] }))
  }
  expect(listThreads(db, accountId, 2, 2).map((t) => t.id)).toEqual(['t1'])
})

// Review finding: no ORDER BY tiebreaker means threads sharing one
// last_message_at have no stable relative order guaranteed by SQL alone, so
// adjacent pages could duplicate or skip a row. Five threads share one
// timestamp here; paging through with a window smaller than the group must
// still visit every id exactly once.
test('listThreadsByLabel offset windowing is stable when several threads share one last_message_at (tiebreaker)', () => {
  const { db, accountId } = setup()
  for (let i = 1; i <= 5; i++) {
    upsertThread(db, accountId, mkThread({ id: `t${i}`, lastMessageAt: 100, labelIds: ['INBOX'] }))
  }
  const page0 = listThreadsByLabel(db, accountId, 'INBOX', 2, 0).map((t) => t.id)
  const page1 = listThreadsByLabel(db, accountId, 'INBOX', 2, 2).map((t) => t.id)
  const page2 = listThreadsByLabel(db, accountId, 'INBOX', 2, 4).map((t) => t.id)
  const union = [...page0, ...page1, ...page2]
  expect(union).toHaveLength(5) // no duplicates across adjacent pages
  expect([...union].sort()).toEqual(['t1', 't2', 't3', 't4', 't5']) // no skips: every id visited once
})

test('listThreads floats unread/starred/important first when a sort is requested', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't-read', unread: false, lastMessageAt: 300, labelIds: ['INBOX'] }))
  upsertThread(db, accountId, mkThread({ id: 't-unread', unread: true, lastMessageAt: 100, labelIds: ['INBOX'] }))
  upsertThread(db, accountId, mkThread({ id: 't-star', unread: false, lastMessageAt: 200, labelIds: ['INBOX', 'STARRED'] }))
  upsertThread(db, accountId, mkThread({ id: 't-imp', unread: false, lastMessageAt: 150, labelIds: ['INBOX', 'IMPORTANT'] }))

  // default: strictly newest-first
  expect(listThreads(db, accountId, 50, 0).map((t) => t.id)).toEqual(['t-read', 't-star', 't-imp', 't-unread'])
  // unread first, then newest-first among the rest
  expect(listThreads(db, accountId, 50, 0, 'unread').map((t) => t.id)).toEqual(['t-unread', 't-read', 't-star', 't-imp'])
  // starred first
  expect(listThreads(db, accountId, 50, 0, 'starred').map((t) => t.id)).toEqual(['t-star', 't-read', 't-imp', 't-unread'])
  // important first
  expect(listThreads(db, accountId, 50, 0, 'important').map((t) => t.id)).toEqual(['t-imp', 't-read', 't-star', 't-unread'])
})
