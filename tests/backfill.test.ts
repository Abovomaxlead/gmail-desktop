// Tests: Thread backfill sync — fetches and stores full thread history with cursor pagination.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getMessages, getThread } from '../src/main/store/threads'
import { getSyncState, setBackfillCursor } from '../src/main/store/sync-state'
import { backfillStep, type BackfillClient } from '../src/main/sync/backfill'
import { threadFull } from './fixtures/thread-full'

function twoPageClient(log: string[]): BackfillClient {
  return {
    listThreadStubs: async (opts) => {
      log.push(`list:${opts.pageToken ?? 'first'}`)
      return opts.pageToken
        ? { threads: [{ id: threadFull.id }] } // page 2: no nextPageToken → done
        : { threads: [{ id: 'seen-before' }], nextPageToken: 'P2' }
    },
    getThreadFull: async (id) => {
      log.push(`get:${id}`)
      return threadFull
    },
  }
}

test('backfillStep processes one page, saves cursor, resumes, then finishes', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const log: string[] = []
  const client = twoPageClient(log)

  expect(await backfillStep(db, accountId, client, () => {})).toBe('more')
  expect(getSyncState(db, accountId).backfillCursor).toBe('P2')

  expect(await backfillStep(db, accountId, client, () => {})).toBe('done')
  expect(getSyncState(db, accountId).backfillDone).toBe(true)
  expect(getThread(db, accountId, threadFull.id)).not.toBeNull()
  expect(getMessages(db, accountId, threadFull.id).length).toBeGreaterThan(0)
  expect(log).toContain('list:P2')

  // done state short-circuits — no further API calls
  const before = log.length
  expect(await backfillStep(db, accountId, client, () => {})).toBe('done')
  expect(log.length).toBe(before)
})

test('backfillStep skips threads whose messages are already stored', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const log: string[] = []
  const client = twoPageClient(log)
  setBackfillCursor(db, accountId, 'P2')
  await backfillStep(db, accountId, client, () => {}) // stores threadFull
  db.prepare(`UPDATE sync_state SET backfill_done = 0, backfill_cursor = 'P2' WHERE account_id = ?`).run(accountId)
  const before = log.filter((l) => l.startsWith('get:')).length
  await backfillStep(db, accountId, client, () => {})
  expect(log.filter((l) => l.startsWith('get:')).length).toBe(before) // no refetch
})
