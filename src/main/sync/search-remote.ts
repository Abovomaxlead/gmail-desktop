/**
 * Server-side search: runs a raw Gmail search query against the API (rather than the
 * local store), upserts each matching thread's metadata into SQLite as it's fetched, and
 * returns the resulting local thread rows to the caller. Pages through Gmail's
 * results so a search is not silently capped at the first page.
 */

import type { DB } from '../store/db'
import type { GmailApiThread, GmailThreadStub } from '../gmail/api-types'
import type { ThreadRow } from '../../shared/types'
import { mapThread } from '../gmail/mapping'
import { getThread, upsertThread } from '../store/threads'

// Gmail's own page size for thread lists, and how many threads we are willing to
// pull for one search. The cap exists because every stub costs an extra
// getThreadMetadata call; it is high enough that a search reads as complete and
// low enough to stay responsive. When it is hit, `capped` says so.
const PAGE_SIZE = 50
const DEFAULT_MAX = 200

export interface RemoteSearchClient {
  listThreadStubs(opts: { q?: string; maxResults?: number; pageToken?: string }): Promise<{
    threads: GmailThreadStub[]
    nextPageToken?: string
  }>
  getThreadMetadata(id: string): Promise<GmailApiThread>
}

export interface RemoteSearchResult {
  threads: ThreadRow[]
  /** True when Gmail had more results than the cap allowed us to fetch. */
  capped: boolean
}

/**
 * Search Gmail and mirror the hits locally. Pages until Gmail runs out of
 * results or `max` threads have been fetched, whichever comes first.
 */
export async function remoteSearchPaged(
  db: DB,
  accountId: number,
  rawQuery: string,
  client: RemoteSearchClient,
  notify: () => void,
  max: number = DEFAULT_MAX,
): Promise<RemoteSearchResult> {
  const out: ThreadRow[] = []
  const seen = new Set<string>()
  let pageToken: string | undefined
  let capped = false

  while (out.length < max) {
    const page = await client.listThreadStubs({
      q: rawQuery,
      maxResults: Math.min(PAGE_SIZE, max - out.length),
      ...(pageToken ? { pageToken } : {}),
    })
    for (const stub of page.threads) {
      if (seen.has(stub.id)) continue
      seen.add(stub.id)
      const { thread } = mapThread(await client.getThreadMetadata(stub.id))
      upsertThread(db, accountId, thread)
      const row = getThread(db, accountId, thread.id)
      if (row) out.push(row)
    }
    if (page.threads.length > 0) notify()
    if (!page.nextPageToken) break
    pageToken = page.nextPageToken
    if (out.length >= max) {
      capped = true
      break
    }
  }
  return { threads: out, capped }
}

/** Back-compatible shape for callers that only want the rows. */
export async function remoteSearch(
  db: DB,
  accountId: number,
  rawQuery: string,
  client: RemoteSearchClient,
  notify: () => void,
): Promise<ThreadRow[]> {
  return (await remoteSearchPaged(db, accountId, rawQuery, client, notify)).threads
}
