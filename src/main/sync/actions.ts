/**
 * Server-first single-thread mutation actions (archive, trash, label add/remove, star,
 * spam, mute, important, move, read/unread). Each action calls the Gmail API first and
 * only mirrors the change into the local SQLite store after Google accepts it, so a
 * failed API call never leaves local state ahead of the server.
 */

import type { DB } from '../store/db'
import { deleteThreadRows, setThreadLabels, upsertMessages, upsertThread } from '../store/threads'
import { mapThread } from '../gmail/mapping'
import type { GmailApiThread } from '../gmail/api-types'

export interface ThreadActor {
  modifyThread(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown>
  trashThread(id: string): Promise<unknown>
}

// Undoing a trash needs more than a ThreadActor: trashThreadAction deleted the
// local rows, so the thread has to be read back from Gmail after untrashing.
export interface ThreadUntrasher extends ThreadActor {
  untrashThread(id: string): Promise<unknown>
  getThreadFull(id: string): Promise<unknown>
}

// Server-first: the store only changes after Google accepted the action, so
// a failure never leaves the local state ahead of reality.
export async function archiveThread(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await client.modifyThread(threadId, [], ['INBOX'])
  setThreadLabels(db, accountId, threadId, [], ['INBOX'])
  notify()
}

export async function trashThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await client.trashThread(threadId)
  deleteThreadRows(db, accountId, threadId)
  notify()
}

/**
 * Undo of trashThreadAction. Untrash server-first, then re-insert the thread from
 * Gmail: the local rows were deleted on trash, so there is nothing to patch and a
 * label write would silently do nothing.
 */
export async function untrashThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadUntrasher,
  notify: () => void,
): Promise<void> {
  await client.untrashThread(threadId)
  const { thread, messages } = mapThread((await client.getThreadFull(threadId)) as GmailApiThread)
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  notify()
}

export async function setThreadLabelsAction(
  db: DB,
  accountId: number,
  threadId: string,
  add: string[],
  remove: string[],
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await client.modifyThread(threadId, add, remove)
  setThreadLabels(db, accountId, threadId, add, remove)
  notify()
}

export function setThreadStarred(
  db: DB,
  accountId: number,
  threadId: string,
  starred: boolean,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(db, accountId, threadId, starred ? ['STARRED'] : [], starred ? [] : ['STARRED'], client, notify)
}

// --- wave-3 shortcut actions (spec: shortcut-schemes Wave 3) ---------------
// All three are sugar over setThreadLabelsAction, mirroring setThreadStarred:
// server-first modify, then the same local label update. Spam and mute also
// remove INBOX — that is Gmail's own semantic (reporting spam and muting both
// archive the conversation), not app policy.

export function reportSpamThread(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(db, accountId, threadId, ['SPAM'], ['INBOX'], client, notify)
}

// MUTE is a real but hidden Gmail label id: it never appears in labels.list,
// yet threads.modify accepts it, and Gmail then keeps future replies of the
// muted thread out of the inbox server-side. The id lingering in our local
// labelIds is harmless — no view filters on it.
export function muteThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(db, accountId, threadId, ['MUTE'], ['INBOX'], client, notify)
}

export function setThreadImportant(
  db: DB,
  accountId: number,
  threadId: string,
  important: boolean,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(
    db,
    accountId,
    threadId,
    important ? ['IMPORTANT'] : [],
    important ? [] : ['IMPORTANT'],
    client,
    notify,
  )
}

export async function moveThread(
  db: DB,
  accountId: number,
  threadId: string,
  targetLabelId: string,
  removeLabelId: string | null,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  if (targetLabelId === 'TRASH') {
    await trashThreadAction(db, accountId, threadId, client, notify)
    return
  }
  const remove = removeLabelId && removeLabelId !== targetLabelId ? [removeLabelId] : []
  await setThreadLabelsAction(db, accountId, threadId, [targetLabelId], remove, client, notify)
}

export async function setThreadReadAction(
  db: DB,
  accountId: number,
  threadId: string,
  read: boolean,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  const add = read ? [] : ['UNREAD']
  const remove = read ? ['UNREAD'] : []
  await client.modifyThread(threadId, add, remove)
  setThreadLabels(db, accountId, threadId, add, remove)
  notify()
}
