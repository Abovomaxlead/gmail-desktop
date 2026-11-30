/**
 * Thread list fetch/refresh helpers: pull the inbox (metadata-only, reconciling local
 * INBOX membership against threads no longer present in the fetched window), refresh an
 * arbitrary label's thread view, and fetch a single thread's full content (with message
 * bodies) when opened.
 */

import type { DB } from '../store/db'
import type { GmailApiThread, GmailThreadStub } from '../gmail/api-types'
import { mapThread } from '../gmail/mapping'
import { listThreads, setThreadLabels, upsertMessages, upsertThread } from '../store/threads'

export interface ThreadFetcher {
  listInboxThreads(maxResults?: number): Promise<GmailThreadStub[]>
  getThreadMetadata(id: string): Promise<GmailApiThread>
  getThreadFull(id: string): Promise<GmailApiThread>
}

export interface LabelFetcher extends ThreadFetcher {
  listThreadStubs(opts: { labelIds?: string[]; maxResults?: number }): Promise<{ threads: GmailThreadStub[] }>
}

const INBOX_PAGE_SIZE = 50

// Metadata-format responses carry no bodies, so refreshInbox only writes
// thread rows — message rows (with bodies) are only written by openThread.
export async function refreshInbox(db: DB, accountId: number, client: ThreadFetcher, notify: () => void): Promise<void> {
  const stubs = await client.listInboxThreads(INBOX_PAGE_SIZE)
  for (const stub of stubs) {
    const { thread } = mapThread(await client.getThreadMetadata(stub.id))
    upsertThread(db, accountId, thread)
  }
  // Reconcile: drop the local INBOX label for threads archived/trashed on another
  // device that no longer show up in the fetch. listThreads' default limit (50)
  // matches INBOX_PAGE_SIZE, so this covers the same window the fetch does — v2's
  // history sync will replace this with a proper diff.
  const fetchedIds = new Set(stubs.map((s) => s.id))
  for (const t of listThreads(db, accountId)) {
    if (!fetchedIds.has(t.id)) setThreadLabels(db, accountId, t.id, [], ['INBOX'])
  }
  db.prepare(
    `INSERT INTO sync_state (account_id, inbox_fetched_at) VALUES (?, unixepoch())
     ON CONFLICT(account_id) DO UPDATE SET inbox_fetched_at = unixepoch()`,
  ).run(accountId)
  notify()
}

export async function refreshLabelView(
  db: DB,
  accountId: number,
  labelId: string,
  client: LabelFetcher,
  notify: () => void,
): Promise<void> {
  const { threads } = await client.listThreadStubs({ labelIds: [labelId], maxResults: 50 })
  for (const stub of threads) {
    const { thread } = mapThread(await client.getThreadMetadata(stub.id))
    upsertThread(db, accountId, thread)
  }
  notify()
}

export async function openThread(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadFetcher,
  notify: () => void,
): Promise<void> {
  const { thread, messages } = mapThread(await client.getThreadFull(threadId))
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  notify()
}
