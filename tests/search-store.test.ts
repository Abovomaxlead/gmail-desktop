// Tests: Local search — text and filter matching on stored threads.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { upsertMessages, upsertThread } from '../src/main/store/threads'
import { searchThreads } from '../src/main/store/search'
import { parseQuery } from '../src/shared/search'
import type { DB } from '../src/main/store/db'

function seed(db: DB, accountId: number) {
  upsertThread(db, accountId, {
    id: 't1', snippet: 'about the budget', subject: 'Budget Q3', participants: 'Bob',
    lastMessageAt: 2000, unread: true, labelIds: ['INBOX', 'Label_7'],
  })
  upsertMessages(db, accountId, [{
    id: 'm1', threadId: 't1', from: 'Bob <bob@x.com>', to: 'me@x.com', cc: '', subject: 'Budget Q3',
    date: 2000, headerDate: null, messageIdHeader: '', referencesHeader: '', bodyHtml: null,
    bodyText: 'the budget spreadsheet is attached', attachments: [{ filename: 'b.xlsx', mimeType: 'x', sizeBytes: 1, attachmentId: 'a1' }],
    labelIds: ['INBOX'],
  }])
  upsertThread(db, accountId, {
    id: 't2', snippet: 'lunch?', subject: 'Lunch', participants: 'Ann',
    lastMessageAt: 3000, unread: false, labelIds: ['INBOX'],
  })
  upsertMessages(db, accountId, [{
    id: 'm2', threadId: 't2', from: 'Ann <ann@x.com>', to: 'me@x.com', cc: '', subject: 'Lunch',
    date: 3000, headerDate: null, messageIdHeader: '', referencesHeader: '', bodyHtml: null, bodyText: 'lunch tomorrow?', attachments: [],
    labelIds: ['INBOX'],
  }])
}

test('body text matches, newest first, scoped to account', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const other = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
  seed(db, a)
  expect(searchThreads(db, a, parseQuery('budget')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, other, parseQuery('budget'))).toEqual([])
})

test('from:, is:unread, has:attachment, label:, and date filters compose', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  seed(db, a)
  expect(searchThreads(db, a, parseQuery('from:bob@x.com')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('is:unread')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('has:attachment')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('label:Label_7')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('before:1970/01/01'))).toEqual([]) // epoch-ms boundary
  expect(searchThreads(db, a, parseQuery('lunch budget'))).toEqual([]) // AND semantics
})

// --- extended operator set against the store ---

function extendedDb(): { db: DB; a: number } {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  seed(db, a)
  // A third thread: read, starred, important, muted, cc'd, spam-labelled.
  upsertThread(db, a, {
    id: 't3', snippet: 'offer', subject: 'Special offer', participants: 'Spammer',
    lastMessageAt: 4000, unread: false, labelIds: ['SPAM', 'STARRED', 'IMPORTANT', 'MUTE'],
  })
  upsertMessages(db, a, [{
    id: 'm3', threadId: 't3', from: 'Spam <spam@x.com>', to: 'me@x.com', cc: 'Ada <ada@x.com>',
    subject: 'Special offer', date: 4000, headerDate: null, messageIdHeader: '', referencesHeader: '',
    bodyHtml: null, bodyText: 'a special offer for you',
    attachments: [{ filename: 'flyer.pdf', mimeType: 'application/pdf', sizeBytes: 9, attachmentId: 'a2' }],
    labelIds: ['SPAM'],
  }])
  return { db, a }
}

test('is:read matches only read threads', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('is:read')).map((t) => t.id)).toEqual(['t3', 't2'])
})

test('is:starred, is:important and is:muted filter on their labels', () => {
  const { db, a } = extendedDb()
  for (const q of ['is:starred', 'is:important', 'is:muted']) {
    expect(searchThreads(db, a, parseQuery(q)).map((t) => t.id)).toEqual(['t3'])
  }
})

test('cc: matches a carbon-copied address', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('cc:ada@x.com')).map((t) => t.id)).toEqual(['t3'])
  expect(searchThreads(db, a, parseQuery('cc:nobody@x.com'))).toEqual([])
})

test('filename: matches an attachment by name fragment', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('filename:flyer')).map((t) => t.id)).toEqual(['t3'])
  expect(searchThreads(db, a, parseQuery('filename:.xlsx')).map((t) => t.id)).toEqual(['t1'])
})

test('in:spam reaches spam while in:inbox excludes it', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('in:spam')).map((t) => t.id)).toEqual(['t3'])
  expect(searchThreads(db, a, parseQuery('in:inbox')).map((t) => t.id)).toEqual(['t2', 't1'])
})

test('in:anywhere does not restrict', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('in:anywhere')).map((t) => t.id)).toEqual(['t3', 't2', 't1'])
})

test('a negated label excludes its threads', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('-label:SPAM')).map((t) => t.id)).toEqual(['t2', 't1'])
})

test('OR matches either term where AND matches neither', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('lunch OR budget')).map((t) => t.id)).toEqual(['t2', 't1'])
  expect(searchThreads(db, a, parseQuery('lunch budget'))).toEqual([])
})

test('an excluded term removes an otherwise matching thread', () => {
  const { db, a } = extendedDb()
  expect(searchThreads(db, a, parseQuery('offer')).map((t) => t.id)).toEqual(['t3'])
  expect(searchThreads(db, a, parseQuery('offer -special'))).toEqual([])
})

test('relative ages filter on the thread timestamp', () => {
  const { db, a } = extendedDb()
  // Everything in the fixture sits at epoch+seconds, so "newer than a day" from
  // a now of one day past the epoch excludes it all.
  expect(searchThreads(db, a, parseQuery('newer_than:1d', 86_400_000 * 2))).toEqual([])
  expect(searchThreads(db, a, parseQuery('older_than:1d', 86_400_000 * 2)).map((t) => t.id)).toEqual([
    't3', 't2', 't1',
  ])
})
