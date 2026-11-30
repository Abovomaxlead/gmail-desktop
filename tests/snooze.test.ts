// Tests: Snooze/unsnooze — archiving and waking snoozed threads.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, upsertThread } from '../src/main/store/threads'
import { dueSnoozes, listSnoozedThreads } from '../src/main/store/snoozes'
import { snoozeThreadAction, unsnoozeThreadAction, wakeDueSnoozes } from '../src/main/sync/snooze'
import type { DB } from '../src/main/store/db'

function seed(db: DB) {
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, {
    id: 't1', snippet: '', subject: 'Wake me', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'],
  })
  return accountId
}
const okActor = () => ({ modifyThread: async () => {}, trashThread: async () => {} })

test('snooze archives server-first and lists under snoozed until due', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('INBOX')
  expect(listSnoozedThreads(db, accountId).map((t) => t.id)).toEqual(['t1'])
  expect(dueSnoozes(db, 1000)).toEqual([])
  expect(dueSnoozes(db, 6000)).toEqual([{ accountId, threadId: 't1' }])
})

test('wakeDueSnoozes restores INBOX+UNREAD, clears the row, and reports the wake', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  const woke: string[] = []
  await wakeDueSnoozes(db, () => okActor(), () => {}, (_a, threadId, subject) => woke.push(`${threadId}:${subject}`), 6000)
  const t = getThread(db, accountId, 't1')!
  expect(t.labelIds).toContain('INBOX')
  expect(t.unread).toBe(true)
  expect(listSnoozedThreads(db, accountId)).toEqual([])
  expect(woke).toEqual(['t1:Wake me'])
})

test('a failing wake keeps the snooze row for the next tick', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  const failing = { modifyThread: async () => { throw new Error('offline') }, trashThread: async () => {} }
  await wakeDueSnoozes(db, () => failing, () => {}, () => {}, 6000)
  expect(listSnoozedThreads(db, accountId)).toHaveLength(1)
})

test('unsnooze restores INBOX immediately', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  await unsnoozeThreadAction(db, accountId, 't1', okActor(), () => {})
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('INBOX')
  expect(listSnoozedThreads(db, accountId)).toEqual([])
})
