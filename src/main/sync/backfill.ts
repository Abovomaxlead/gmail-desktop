/**
 * Historical mail backfill for a newly connected account. Pages through the last 90
 * days of non-spam/trash threads (25 at a time), fetching and storing any thread not
 * already present locally, persisting a resumable page-token cursor between calls, and
 * marking the account's backfill done once the last page is consumed.
 */

import type { DB } from '../store/db'
import type { GmailApiThread, GmailThreadStub } from '../gmail/api-types'
import { mapThread } from '../gmail/mapping'
import { upsertMessages, upsertThread } from '../store/threads'
import { getSyncState, markBackfillDone, setBackfillCursor } from '../store/sync-state'

export const BACKFILL_QUERY = 'newer_than:90d -in:spam -in:trash'
export const BACKFILL_PAGE_SIZE = 25

export interface BackfillClient {
  listThreadStubs(opts: { q?: string; maxResults?: number; pageToken?: string }): Promise<{
    threads: GmailThreadStub[]
    nextPageToken?: string
  }>
  getThreadFull(id: string): Promise<GmailApiThread>
}

export async function backfillStep(
  db: DB,
  accountId: number,
  client: BackfillClient,
  notify: () => void,
): Promise<'done' | 'more'> {
  const state = getSyncState(db, accountId)
  if (state.backfillDone) return 'done'

  const page = await client.listThreadStubs({
    q: BACKFILL_QUERY,
    maxResults: BACKFILL_PAGE_SIZE,
    pageToken: state.backfillCursor ?? undefined,
  })

  const hasMessages = db.prepare(`SELECT COUNT(*) AS n FROM messages WHERE account_id = ? AND thread_id = ?`)
  for (const stub of page.threads) {
    if ((hasMessages.get(accountId, stub.id) as { n: number }).n > 0) continue
    const { thread, messages } = mapThread(await client.getThreadFull(stub.id))
    upsertThread(db, accountId, thread)
    upsertMessages(db, accountId, messages)
  }
  notify()

  if (page.nextPageToken) {
    setBackfillCursor(db, accountId, page.nextPageToken)
    return 'more'
  }
  markBackfillDone(db, accountId)
  return 'done'
}
