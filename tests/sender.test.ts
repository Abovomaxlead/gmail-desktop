// Tests: Message sender — MIME construction and send operations.

import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { enqueue, listOutbox } from '../src/main/store/outbox'
import { processOutbox, type MessageSender } from '../src/main/sync/sender'
import type { ComposePayload } from '../src/shared/types'

const payload: ComposePayload = {
  from: 'me@example.com',
  to: ['a@x.com'],
  cc: [],
  bcc: [],
  subject: 'hi',
  text: 'body',
  html: '<p>body</p>',
  attachments: [],
  threadId: 'thread-9',
}

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  return { db, accountId: upsertAccount(db, 'a@example.com', Buffer.from('rt')).id }
}

test('processOutbox sends the mime raw with the threadId and marks sent', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  const sent: { raw: string; threadId?: string }[] = []
  const sender: MessageSender = {
    sendMessage: async (raw, threadId) => {
      sent.push({ raw, threadId })
      return { id: 'm-new' }
    },
    deleteDraft: async () => ({}),
    modifyMessage: async () => ({}),
  }
  let notified = 0
  await processOutbox(db, accountId, sender, () => notified++, 1000)
  expect(sent).toHaveLength(1)
  expect(sent[0].threadId).toBe('thread-9')
  const mime = Buffer.from(sent[0].raw, 'base64url').toString('utf8')
  expect(mime).toContain('Subject: hi')
  expect(listOutbox(db, accountId)).toHaveLength(0) // sent → hidden
  expect(notified).toBeGreaterThanOrEqual(2) // sending + sent transitions
})

test('a send failure surfaces as a pending retry with the error recorded', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  const sender: MessageSender = {
    sendMessage: async () => {
      throw new Error('quota exceeded')
    },
    deleteDraft: async () => ({}),
    modifyMessage: async () => ({}),
  }
  await processOutbox(db, accountId, sender, () => {}, 1000)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('pending')
  expect(row.lastError).toContain('quota exceeded')
  expect(row.nextAttemptAt).toBeGreaterThan(1000)
})

test('processOutbox drains multiple due items in one run', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  enqueue(db, accountId, { ...payload, subject: 'second' })
  let count = 0
  const sender: MessageSender = {
    sendMessage: async () => ({ id: `m-${++count}` }),
    deleteDraft: async () => ({}),
    modifyMessage: async () => ({}),
  }
  await processOutbox(db, accountId, sender, () => {}, 1000)
  expect(count).toBe(2)
  expect(listOutbox(db, accountId)).toHaveLength(0)
})

test('a sent item is never re-sent by a subsequent drain', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  let count = 0
  const sender: MessageSender = {
    sendMessage: async () => ({ id: `m-${++count}` }),
    deleteDraft: async () => ({}),
    modifyMessage: async () => ({}),
  }
  await processOutbox(db, accountId, sender, () => {}, 1000)
  await processOutbox(db, accountId, sender, () => {}, 10_000_000)
  expect(count).toBe(1)
  expect(listOutbox(db, accountId)).toHaveLength(0)
})
