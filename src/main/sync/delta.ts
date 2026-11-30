/**
 * Incremental sync via Gmail's history API. On first run (no stored historyId) falls
 * back to a full inbox baseline; otherwise pages through history records since the last
 * seen historyId, applying label add/remove deltas directly and refetching threads that
 * gained/lost messages or aren't yet known locally. Also detects newly-arrived inbox
 * messages (for notifications) and recovers by re-baselining if the history cursor has
 * expired (404 from Gmail).
 */

import type { DB } from '../store/db'
import type { GmailHistoryRecord, GmailHistoryResponse } from '../gmail/api-types'
import { GmailApiError } from '../gmail/client'
import { mapThread } from '../gmail/mapping'
import { deleteThreadRows, getThread, setThreadLabels, upsertMessages, upsertThread } from '../store/threads'
import { getSyncState, setHistoryId } from '../store/sync-state'
import { refreshInbox, type ThreadFetcher } from './inbox'

export interface NewInboxMessage {
  threadId: string
  messageId: string
  from: string
  subject: string
  snippet: string
  // Epoch ms the message arrived (Gmail internalDate). Used to suppress the
  // startup "backlog flood" — stale mail never notifies.
  date: number
  // Gmail label ids on the message, so the notifier can skip marketing/social
  // categories (CATEGORY_PROMOTIONS / CATEGORY_SOCIAL).
  labelIds: string[]
}

export interface DeltaClient extends ThreadFetcher {
  getProfile(): Promise<{ emailAddress: string; historyId?: string }>
  listHistory(startHistoryId: string, pageToken?: string): Promise<GmailHistoryResponse>
}

async function baseline(db: DB, accountId: number, client: DeltaClient, notify: () => void): Promise<void> {
  const profile = await client.getProfile()
  if (profile.historyId) setHistoryId(db, accountId, profile.historyId)
  await refreshInbox(db, accountId, client, notify)
}

export async function runDelta(
  db: DB,
  accountId: number,
  client: DeltaClient,
  notify: () => void,
  onNewMail?: (n: NewInboxMessage) => void,
): Promise<NewInboxMessage[]> {
  const state = getSyncState(db, accountId)
  if (!state.historyId) {
    await baseline(db, accountId, client, notify)
    return []
  }

  const records: GmailHistoryRecord[] = []
  let latestHistoryId = state.historyId
  let pageToken: string | undefined
  try {
    do {
      const page = await client.listHistory(state.historyId, pageToken)
      records.push(...(page.history ?? []))
      latestHistoryId = page.historyId
      pageToken = page.nextPageToken
    } while (pageToken)
  } catch (e) {
    if (e instanceof GmailApiError && e.status === 404) {
      await baseline(db, accountId, client, notify)
      return []
    }
    throw e
  }

  const toRefetch = new Set<string>()
  const addedInbox: { threadId: string; messageId: string }[] = []
  for (const rec of records) {
    for (const { message, labelIds } of rec.labelsAdded ?? []) {
      if (getThread(db, accountId, message.threadId)) {
        setThreadLabels(db, accountId, message.threadId, labelIds, [])
      } else {
        toRefetch.add(message.threadId)
      }
    }
    for (const { message, labelIds } of rec.labelsRemoved ?? []) {
      if (getThread(db, accountId, message.threadId)) {
        setThreadLabels(db, accountId, message.threadId, [], labelIds)
      } else {
        toRefetch.add(message.threadId)
      }
    }
    for (const { message } of rec.messagesAdded ?? []) {
      toRefetch.add(message.threadId)
      const labels = message.labelIds ?? []
      if (labels.includes('INBOX') && !labels.includes('DRAFT')) {
        addedInbox.push({ threadId: message.threadId, messageId: message.id })
      }
    }
    for (const { message } of rec.messagesDeleted ?? []) {
      toRefetch.add(message.threadId)
    }
  }

  const news: NewInboxMessage[] = []
  const inboxThreadIds = new Set(addedInbox.map((x) => x.threadId))
  const ordered = [...toRefetch].sort(
    (a, b) => Number(inboxThreadIds.has(b)) - Number(inboxThreadIds.has(a)),
  )
  for (const threadId of ordered) {
    try {
      const { thread, messages } = mapThread(await client.getThreadFull(threadId))
      upsertThread(db, accountId, thread)
      upsertMessages(db, accountId, messages)
      for (const a of addedInbox.filter((x) => x.threadId === threadId)) {
        const m = messages.find((msg) => msg.id === a.messageId)
        const item: NewInboxMessage = {
          threadId,
          messageId: a.messageId,
          from: m?.from ?? thread.participants,
          subject: m?.subject ?? thread.subject,
          snippet: thread.snippet,
          date: m?.date ?? thread.lastMessageAt,
          labelIds: m?.labelIds ?? thread.labelIds,
        }
        news.push(item)
        onNewMail?.(item)
      }
    } catch (e) {
      if (e instanceof GmailApiError && e.status === 404) {
        deleteThreadRows(db, accountId, threadId)
      } else {
        throw e
      }
    }
  }

  setHistoryId(db, accountId, latestHistoryId)
  if (records.length > 0) notify()
  return news
}
