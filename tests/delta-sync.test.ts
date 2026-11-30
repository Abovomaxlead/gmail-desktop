// Tests: Delta sync from Gmail — baseline from historyId and processes Gmail history API.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getMessages, getThread, listThreads, upsertThread } from '../src/main/store/threads'
import { getSyncState, setHistoryId } from '../src/main/store/sync-state'
import { runDelta, type DeltaClient } from '../src/main/sync/delta'
import { GmailApiError } from '../src/main/gmail/client'
import type { GmailApiThread, GmailHistoryResponse } from '../src/main/gmail/api-types'
import { threadMetadata } from './fixtures/thread-metadata'
import { threadFull } from './fixtures/thread-full'

function fakeClient(pages: GmailHistoryResponse[] | 'expired', full: GmailApiThread = threadMetadata): DeltaClient {
  let call = 0
  return {
    getProfile: async () => ({ emailAddress: 'me@example.com', historyId: '500' }),
    listHistory: async () => {
      if (pages === 'expired') throw new GmailApiError('expired', 404)
      return pages[call++]
    },
    listInboxThreads: async () => [],
    getThreadMetadata: async () => threadMetadata,
    getThreadFull: async () => full,
  }
}

function seedAccount(db: ReturnType<typeof openDb>) {
  return upsertAccount(db, 'me@example.com', Buffer.from('rt')).id
}

test('first run baselines from profile historyId and does a full refresh', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  const news = await runDelta(db, accountId, fakeClient([]), () => {})
  expect(getSyncState(db, accountId).historyId).toBe('500')
  expect(news).toEqual([])
})

test('messagesAdded upserts the thread and reports new inbox mail', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  const page: GmailHistoryResponse = {
    historyId: '200',
    history: [
      {
        id: '150',
        messagesAdded: [{ message: { id: 'm-new', threadId: threadMetadata.id, labelIds: ['INBOX', 'UNREAD'] } }],
      },
    ],
  }
  const news = await runDelta(db, accountId, fakeClient([page]), () => {})
  expect(getThread(db, accountId, threadMetadata.id)).not.toBeNull()
  expect(getSyncState(db, accountId).historyId).toBe('200')
  expect(news).toHaveLength(1)
  expect(news[0].threadId).toBe(threadMetadata.id)
})

test('messagesAdded fetches full message bodies so delta mail is locally searchable', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  const page: GmailHistoryResponse = {
    historyId: '200',
    history: [
      {
        id: '150',
        messagesAdded: [{ message: { id: 'm2', threadId: threadFull.id, labelIds: ['INBOX', 'UNREAD'] } }],
      },
    ],
  }
  await runDelta(db, accountId, fakeClient([page], threadFull), () => {})
  const messages = getMessages(db, accountId, threadFull.id)
  expect(messages.length).toBeGreaterThan(0)
  expect(messages.some((m) => m.bodyText || m.bodyHtml)).toBe(true)
})

test('labelsRemoved INBOX drops the thread from the inbox without a fetch', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  upsertThread(db, accountId, {
    id: 't9', snippet: '', subject: 'x', participants: '', lastMessageAt: 5, unread: false, labelIds: ['INBOX'],
  })
  const page: GmailHistoryResponse = {
    historyId: '200',
    history: [{ id: '150', labelsRemoved: [{ message: { id: 'm9', threadId: 't9' }, labelIds: ['INBOX'] }] }],
  }
  await runDelta(db, accountId, fakeClient([page]), () => {})
  expect(listThreads(db, accountId).map((t) => t.id)).not.toContain('t9')
})

test('labelsAdded for a thread with no local row refetches it instead of dropping the change', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  const page: GmailHistoryResponse = {
    historyId: '200',
    history: [
      {
        id: '150',
        labelsAdded: [{ message: { id: 'mX', threadId: threadMetadata.id }, labelIds: ['INBOX'] }],
      },
    ],
  }
  await runDelta(db, accountId, fakeClient([page]), () => {})
  expect(getThread(db, accountId, threadMetadata.id)).not.toBeNull()
})

test('expired history (404) re-baselines instead of throwing', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  const news = await runDelta(db, accountId, fakeClient('expired'), () => {})
  expect(news).toEqual([])
  expect(getSyncState(db, accountId).historyId).toBe('500')
})

test('new-inbox thread is fetched first and notified incrementally', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '1')

  const fetchOrder: string[] = []
  const client: DeltaClient = {
    getProfile: async () => ({ emailAddress: 'me@example.com', historyId: '2' }),
    listHistory: async () => ({
      historyId: '2',
      history: [
        { id: 'h1', labelsAdded: [{ message: { id: 'm0', threadId: 'labelOnly' }, labelIds: ['IMPORTANT'] }] },
        { id: 'h2', messagesAdded: [{ message: { id: 'm1', threadId: 'newmail', labelIds: ['INBOX'] } }] },
      ],
    }),
    listInboxThreads: async () => [],
    getThreadMetadata: async () => threadMetadata,
    getThreadFull: async (id: string) => {
      fetchOrder.push(id)
      return { id, messages: [{ id: 'm1', threadId: id }] }
    },
  }

  const notified: string[] = []
  const news = await runDelta(db, accountId, client, () => {}, (n) => notified.push(n.threadId))

  expect(fetchOrder[0]).toBe('newmail') // inbox thread refetched before the label-only one
  expect(notified).toEqual(['newmail']) // incremental callback fired for the new message
  expect(news.map((n) => n.threadId)).toEqual(['newmail'])
})
