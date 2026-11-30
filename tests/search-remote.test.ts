// Tests: Remote search — Gmail API query passthrough and hydration.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread } from '../src/main/store/threads'
import { remoteSearch, remoteSearchPaged, type RemoteSearchClient } from '../src/main/sync/search-remote'
import { threadMetadata } from './fixtures/thread-metadata'

test('remoteSearch passes the raw query through, hydrates, and returns rows', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  let seenQ = ''
  const client: RemoteSearchClient = {
    listThreadStubs: async (opts) => {
      seenQ = opts.q ?? ''
      return { threads: [{ id: threadMetadata.id }] }
    },
    getThreadMetadata: async () => threadMetadata,
  }
  let notified = 0
  const rows = await remoteSearch(db, accountId, 'from:bob older_than:1y', client, () => notified++)
  expect(seenQ).toBe('from:bob older_than:1y')
  expect(rows.map((r) => r.id)).toEqual([threadMetadata.id])
  expect(getThread(db, accountId, threadMetadata.id)).not.toBeNull()
  expect(notified).toBe(1)
})

// A client serving `total` synthetic threads in pages of `pageSize`.
function pagingClient(total: number, pageSize: number): { client: RemoteSearchClient; pages: number } {
  const state = { pages: 0 }
  const client: RemoteSearchClient = {
    listThreadStubs: async (opts) => {
      state.pages++
      const start = opts.pageToken ? Number(opts.pageToken) : 0
      const end = Math.min(start + Math.min(pageSize, opts.maxResults ?? pageSize), total)
      const threads = Array.from({ length: Math.max(0, end - start) }, (_, i) => ({ id: `t${start + i}` }))
      return end < total ? { threads, nextPageToken: String(end) } : { threads }
    },
    getThreadMetadata: async (id) => ({ ...threadMetadata, id }),
  }
  return { client, pages: state.pages }
}

test('remoteSearchPaged follows nextPageToken past the first page', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const { client } = pagingClient(120, 50)
  const { threads, capped } = await remoteSearchPaged(db, accountId, 'q', client, () => {})
  expect(threads).toHaveLength(120)
  expect(capped).toBe(false)
})

test('remoteSearchPaged stops at the cap and says it was capped', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const { client } = pagingClient(500, 50)
  const { threads, capped } = await remoteSearchPaged(db, accountId, 'q', client, () => {}, 60)
  expect(threads).toHaveLength(60)
  expect(capped).toBe(true)
})

test('remoteSearchPaged never returns the same thread twice', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  // A client that repeats its page, as Gmail can when threads shift between pages.
  let calls = 0
  const client: RemoteSearchClient = {
    listThreadStubs: async () => {
      calls++
      return calls === 1 ? { threads: [{ id: 'a' }, { id: 'b' }], nextPageToken: 'p2' } : { threads: [{ id: 'b' }] }
    },
    getThreadMetadata: async (id) => ({ ...threadMetadata, id }),
  }
  const { threads } = await remoteSearchPaged(db, accountId, 'q', client, () => {})
  expect(threads.map((t) => t.id)).toEqual(['a', 'b'])
})

test('remoteSearchPaged returns nothing for a query with no hits', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const client: RemoteSearchClient = {
    listThreadStubs: async () => ({ threads: [] }),
    getThreadMetadata: async () => threadMetadata,
  }
  const { threads, capped } = await remoteSearchPaged(db, accountId, 'nope', client, () => {})
  expect(threads).toEqual([])
  expect(capped).toBe(false)
})
