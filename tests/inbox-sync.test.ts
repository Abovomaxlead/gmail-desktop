// Tests: Inbox sync from Gmail — fetches inbox threads and updates local database.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getMessages, getThread, listThreads, upsertThread } from '../src/main/store/threads'
import { openThread, refreshInbox, type ThreadFetcher } from '../src/main/sync/inbox'
import { threadFull } from './fixtures/thread-full'
import { threadMetadata } from './fixtures/thread-metadata'

function fakeFetcher(): ThreadFetcher {
  return {
    listInboxThreads: async () => [{ id: 't1', snippet: 'First message' }],
    getThreadMetadata: async () => threadMetadata,
    getThreadFull: async () => threadFull,
  }
}

test('refreshInbox upserts thread rows and notifies', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  let notified = 0
  await refreshInbox(db, accountId, fakeFetcher(), () => notified++)
  const threads = listThreads(db, accountId)
  expect(threads).toHaveLength(1)
  expect(threads[0].subject).toBe('Quarterly numbers')
  expect(notified).toBe(1)
  const state = db.prepare(`SELECT inbox_fetched_at FROM sync_state WHERE account_id = ?`).get(accountId) as {
    inbox_fetched_at: number
  }
  expect(state.inbox_fetched_at).toBeGreaterThan(0)
})

test('refreshInbox reconciles ghost threads no longer in the fetched set', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  upsertThread(db, accountId, {
    id: 't-gone',
    snippet: 'stale',
    subject: 'stale',
    participants: 'a@example.com',
    lastMessageAt: 1,
    unread: false,
    labelIds: ['INBOX'],
  })
  await refreshInbox(db, accountId, fakeFetcher(), () => {})
  const ids = listThreads(db, accountId).map((t) => t.id)
  expect(ids).not.toContain('t-gone')
  expect(ids).toContain('t1')
  expect(getThread(db, accountId, 't-gone')).not.toBeNull()
})

test('refreshInbox does NOT overwrite full message bodies already stored', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  await openThread(db, accountId, 't1', fakeFetcher(), () => {})
  await refreshInbox(db, accountId, fakeFetcher(), () => {})
  expect(getMessages(db, accountId, 't1')[1].bodyHtml).toBe('<p>Reply html</p>')
})

test('openThread stores full bodies and the thread row', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  let notified = 0
  await openThread(db, accountId, 't1', fakeFetcher(), () => notified++)
  expect(getThread(db, accountId, 't1')!.snippet).toBe('Latest reply')
  expect(getMessages(db, accountId, 't1')).toHaveLength(2)
  expect(notified).toBe(1)
})
