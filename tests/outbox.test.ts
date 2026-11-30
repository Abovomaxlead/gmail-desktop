// Tests: Outbox queue — enqueue, send, retry, and undo operations.

import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import {
  BACKOFF_BASE_MS,
  cancelPending,
  claimNext,
  discardOutboxItem,
  enqueue,
  listOutbox,
  markFailed,
  markSent,
  MAX_ATTEMPTS,
  recoverInterrupted,
  retryOutboxItem,
  undoWindowMs,
} from '../src/main/store/outbox'
import { setSettings } from '../src/main/store/settings'
import type { ComposePayload } from '../src/shared/types'

const payload: ComposePayload = {
  from: 'me@example.com',
  to: ['a@x.com'],
  cc: [],
  bcc: [],
  subject: 's',
  text: 't',
  html: '<p>t</p>',
  attachments: [],
}

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  return { db, accountId: upsertAccount(db, 'a@example.com', Buffer.from('rt')).id }
}

test('enqueue → claim → markSent lifecycle', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  const claimed = claimNext(db, accountId, 1000)!
  expect(claimed.id).toBe(id)
  expect(claimed.state).toBe('sending')
  expect(claimed.attempts).toBe(1)
  expect(claimed.payload).toEqual(payload)
  expect(claimNext(db, accountId, 1000)).toBeNull() // nothing else pending
  markSent(db, id)
  expect(listOutbox(db, accountId)).toHaveLength(0) // sent rows are hidden
})

test('markFailed schedules an exponential-backoff retry', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  claimNext(db, accountId, 1000)
  markFailed(db, id, 'network down', 1000)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('pending')
  expect(row.lastError).toBe('network down')
  expect(row.nextAttemptAt).toBe(1000 + BACKOFF_BASE_MS) // attempt 1 → base * 2^0
  expect(claimNext(db, accountId, 1000)).toBeNull() // not due yet
  expect(claimNext(db, accountId, 1000 + BACKOFF_BASE_MS)?.id).toBe(id) // due now
})

test('after MAX_ATTEMPTS the item goes to failed and stays claimable-free', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  let now = 0
  for (let i = 0; i < MAX_ATTEMPTS; i++) {
    now += BACKOFF_BASE_MS * 2 ** MAX_ATTEMPTS
    expect(claimNext(db, accountId, now)).not.toBeNull()
    markFailed(db, id, `fail ${i + 1}`, now)
  }
  expect(listOutbox(db, accountId)[0].state).toBe('failed')
  expect(claimNext(db, accountId, now + BACKOFF_BASE_MS * 1000)).toBeNull()
})

test('retryOutboxItem revives a failed item', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  let now = 0
  for (let i = 0; i < MAX_ATTEMPTS; i++) {
    now += BACKOFF_BASE_MS * 2 ** MAX_ATTEMPTS
    claimNext(db, accountId, now)
    markFailed(db, id, 'fail', now)
  }
  retryOutboxItem(db, id)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('pending')
  expect(row.attempts).toBe(0)
  expect(claimNext(db, accountId, now)?.id).toBe(id)
})

test('recoverInterrupted marks orphaned sending rows as failed', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  claimNext(db, accountId, 1000) // row is now 'sending'
  expect(recoverInterrupted(db)).toBe(1)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('failed')
  expect(row.lastError).toBe('interrupted — may or may not have been sent; retry manually')
  expect(claimNext(db, accountId, 1000)).toBeNull()
  expect(recoverInterrupted(db)).toBe(0)
})

test('claims are per account and oldest-first', () => {
  const { db, accountId } = setup()
  const other = upsertAccount(db, 'b@example.com', Buffer.from('rt')).id
  const first = enqueue(db, accountId, payload)
  enqueue(db, accountId, { ...payload, subject: 'second' })
  expect(claimNext(db, other, 1000)).toBeNull()
  expect(claimNext(db, accountId, 1000)?.id).toBe(first)
})

test('enqueue with delay is invisible to claimNext until the window passes', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const id = enqueue(db, accountId, payload, 10_000, 1000)
  expect(claimNext(db, accountId, 5000)).toBeNull()
  expect(claimNext(db, accountId, 11_001)?.id).toBe(id)
})

test('cancelPending returns the payload and removes the row, but never after claim', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const id = enqueue(db, accountId, payload, 10_000, 1000)
  expect(cancelPending(db, id)?.subject).toBe(payload.subject)
  expect(cancelPending(db, id)).toBeNull()
  const id2 = enqueue(db, accountId, payload, 0, 1000)
  claimNext(db, accountId, 2000)
  expect(cancelPending(db, id2)).toBeNull() // already sending
})

test('undoWindowMs reflects the current undoSendSeconds setting and drives the enqueue delay', () => {
  const { db, accountId } = setup()
  expect(undoWindowMs(db)).toBe(10_000) // default 10s
  setSettings(db, { undoSendSeconds: 30 })
  expect(undoWindowMs(db)).toBe(30_000) // changed setting → changed delay
  // The changed window is honoured by enqueue: the row stays invisible to
  // claimNext until the full 30s has passed.
  const id = enqueue(db, accountId, payload, undoWindowMs(db), 1000)
  expect(claimNext(db, accountId, 30_000)).toBeNull()
  expect(claimNext(db, accountId, 31_001)?.id).toBe(id)
})

test('discardOutboxItem removes only failed rows', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const id = enqueue(db, accountId, payload, 0, 1000)
  discardOutboxItem(db, id)
  expect(listOutbox(db, accountId)).toHaveLength(1) // still pending, not discarded
  db.prepare(`UPDATE outbox SET state = 'failed' WHERE id = ?`).run(id)
  discardOutboxItem(db, id)
  expect(listOutbox(db, accountId)).toHaveLength(0)
})
