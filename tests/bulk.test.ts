// Tests: Bulk thread modifications — batches modify/trash operations for multiple threads.

import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, listThreads, upsertThread } from '../src/main/store/threads'
import { bulkModify } from '../src/main/sync/bulk'
import type { ThreadActor } from '../src/main/sync/actions'

function setup(ids: string[]): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  for (const id of ids)
    upsertThread(db, accountId, {
      id,
      snippet: 's',
      subject: 'subj',
      participants: 'p',
      lastMessageAt: 1,
      unread: true,
      labelIds: ['INBOX', 'UNREAD'],
    })
  return { db, accountId }
}

function recordingActor(calls: string[]): ThreadActor {
  return {
    modifyThread: async (id, add, remove) => calls.push(`modify ${id} +${add.join()} -${remove.join()}`),
    trashThread: async (id) => calls.push(`trash ${id}`),
  }
}

test('bulkModify archive: server call per id, then INBOX removed locally, returns all ok', async () => {
  const { db, accountId } = setup(['t1', 't2', 't3'])
  const calls: string[] = []
  const result = await bulkModify(db, accountId, ['t1', 't2', 't3'], 'archive', recordingActor(calls), () => {})
  expect(calls).toEqual(['modify t1 + -INBOX', 'modify t2 + -INBOX', 'modify t3 + -INBOX'])
  expect(result).toEqual({ ok: ['t1', 't2', 't3'], failed: [] })
  expect(listThreads(db, accountId)).toHaveLength(0) // all left the inbox
})

test('bulkModify trash: server call per id, then rows deleted, returns all ok', async () => {
  const { db, accountId } = setup(['t1', 't2'])
  const calls: string[] = []
  const result = await bulkModify(db, accountId, ['t1', 't2'], 'trash', recordingActor(calls), () => {})
  expect(calls).toEqual(['trash t1', 'trash t2'])
  expect(result).toEqual({ ok: ['t1', 't2'], failed: [] })
  expect(getThread(db, accountId, 't1')).toBeNull()
  expect(getThread(db, accountId, 't2')).toBeNull()
})

test('bulkModify markRead: server removes UNREAD per id, then unread cleared locally', async () => {
  const { db, accountId } = setup(['t1', 't2'])
  const calls: string[] = []
  const result = await bulkModify(db, accountId, ['t1', 't2'], 'markRead', recordingActor(calls), () => {})
  expect(calls).toEqual(['modify t1 + -UNREAD', 'modify t2 + -UNREAD'])
  expect(result).toEqual({ ok: ['t1', 't2'], failed: [] })
  expect(getThread(db, accountId, 't1')!.unread).toBe(false)
  expect(getThread(db, accountId, 't2')!.unread).toBe(false)
})

test('bulkModify aggregates partial failures and continues past them', async () => {
  const { db, accountId } = setup(['t1', 't2', 't3'])
  const actor: ThreadActor = {
    modifyThread: async (id) => {
      if (id === 't2') throw new Error('boom')
    },
    trashThread: async () => {},
  }
  const result = await bulkModify(db, accountId, ['t1', 't2', 't3'], 'archive', actor, () => {})
  expect(result.ok).toEqual(['t1', 't3'])
  expect(result.failed).toEqual([{ threadId: 't2', error: 'boom' }])
  // server-first: the failed id keeps INBOX, the successful ones lost it
  expect(getThread(db, accountId, 't2')!.labelIds).toContain('INBOX')
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('INBOX')
  expect(getThread(db, accountId, 't3')!.labelIds).not.toContain('INBOX')
})

test('bulkModify processes ids sequentially and server-first (store lags each server call)', async () => {
  const { db, accountId } = setup(['t1', 't2', 't3'])
  // For trash the store deletes rows; snapshotting the row count at each server
  // call proves both ordering (count drops as we advance) and server-first (the
  // current id is still present when its own server call runs).
  const remainingAtCall: number[] = []
  const actor: ThreadActor = {
    modifyThread: async () => {},
    trashThread: async () => {
      remainingAtCall.push(listThreads(db, accountId).length)
    },
  }
  await bulkModify(db, accountId, ['t1', 't2', 't3'], 'trash', actor, () => {})
  expect(remainingAtCall).toEqual([3, 2, 1])
})

test('bulkModify with no ids is a no-op that never notifies', async () => {
  const { db, accountId } = setup(['t1'])
  let notified = 0
  const result = await bulkModify(db, accountId, [], 'archive', recordingActor([]), () => notified++)
  expect(result).toEqual({ ok: [], failed: [] })
  expect(notified).toBe(0)
  expect(listThreads(db, accountId)).toHaveLength(1)
})

test('bulkModify notifies once when at least one id succeeds, never when all fail', async () => {
  const { db, accountId } = setup(['t1', 't2'])
  let notified = 0
  await bulkModify(db, accountId, ['t1', 't2'], 'archive', recordingActor([]), () => notified++)
  expect(notified).toBe(1)

  const failing: ThreadActor = { modifyThread: async () => { throw new Error('x') }, trashThread: async () => {} }
  const { db: db2, accountId: acc2 } = setup(['t1'])
  let notified2 = 0
  const result = await bulkModify(db2, acc2, ['t1'], 'archive', failing, () => notified2++)
  expect(result.ok).toEqual([])
  expect(result.failed).toHaveLength(1)
  expect(notified2).toBe(0)
})
