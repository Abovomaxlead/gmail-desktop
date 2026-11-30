/**
 * Thread snooze feature: snoozing removes INBOX (server-first) and records a wake time
 * locally; unsnoozing restores INBOX and clears the record. `wakeDueSnoozes` is polled by
 * the sync loop to re-add INBOX+UNREAD and fire a wake callback for any snooze whose time
 * has passed, retrying on the next pass if the API call fails.
 */

import type { DB } from '../store/db'
import type { ThreadActor } from './actions'
import { setThreadLabelsAction } from './actions'
import { getThread } from '../store/threads'
import { addSnooze, dueSnoozes, removeSnooze } from '../store/snoozes'

export async function snoozeThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  wakeAt: number,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await setThreadLabelsAction(db, accountId, threadId, [], ['INBOX'], client, () => {})
  addSnooze(db, accountId, threadId, wakeAt)
  notify()
}

export async function unsnoozeThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await setThreadLabelsAction(db, accountId, threadId, ['INBOX'], [], client, () => {})
  removeSnooze(db, accountId, threadId)
  notify()
}

export async function wakeDueSnoozes(
  db: DB,
  clientForAccount: (accountId: number) => ThreadActor,
  notify: (accountId: number) => void,
  onWake: (accountId: number, threadId: string, subject: string) => void,
  now: number = Date.now(),
): Promise<void> {
  for (const due of dueSnoozes(db, now)) {
    try {
      await setThreadLabelsAction(
        db, due.accountId, due.threadId, ['INBOX', 'UNREAD'], [],
        clientForAccount(due.accountId), () => notify(due.accountId),
      )
      removeSnooze(db, due.accountId, due.threadId)
      onWake(due.accountId, due.threadId, getThread(db, due.accountId, due.threadId)?.subject ?? '')
    } catch (e) {
      console.warn(`[snooze] wake failed for thread ${due.threadId}; will retry:`, e)
    }
  }
}
