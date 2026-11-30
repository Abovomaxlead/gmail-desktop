/**
 * Makes thread mutations survive being offline. Every action stays server-first;
 * when the call fails for a reason that is plainly transport (no network, a 5xx,
 * a rate limit) the change is applied locally anyway and queued for replay, so
 * archiving on a train behaves like archiving at a desk. A real rejection (404,
 * 403, a bad label id) still throws, because pretending it worked would leave the
 * local store permanently ahead of Gmail.
 */

import type { DB } from '../store/db'
import { deleteThreadRows, setThreadLabels } from '../store/threads'
import {
  claimDueActions,
  deleteAction,
  enqueueAction,
  failAction,
  type PendingKind,
} from '../store/action-queue'

export interface QueueableActor {
  modifyThread(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown>
  trashThread(id: string): Promise<unknown>
}

/**
 * Is this failure a transport problem rather than Gmail refusing the request?
 * Node's fetch throws a TypeError with a cause for DNS/connection errors; the
 * Gmail client surfaces HTTP failures with a status. 429 and 5xx are Google
 * being busy, which is as replayable as being offline.
 */
export function isTransientFailure(err: unknown): boolean {
  if (typeof err !== 'object' || err === null) return false
  const e = err as { status?: unknown; message?: unknown; code?: unknown; cause?: { code?: unknown } }
  if (typeof e.status === 'number') return e.status === 429 || e.status >= 500
  const code = String(e.code ?? e.cause?.code ?? '')
  if (/ENOTFOUND|ECONNREFUSED|ECONNRESET|ETIMEDOUT|EAI_AGAIN|ENETUNREACH|EHOSTUNREACH/.test(code)) return true
  const message = typeof e.message === 'string' ? e.message : ''
  if (/fetch failed|network|offline|socket hang up|getaddrinfo/i.test(message)) return true
  // A status embedded in the message (the Gmail client's error text).
  const m = /\b(429|5\d\d)\b/.exec(message)
  return m !== null
}

// Apply a queued action to the local store. Trash deletes the rows, exactly as
// the online path does, so the two cannot drift.
function applyLocal(db: DB, accountId: number, threadId: string, kind: PendingKind, add: string[], remove: string[]): void {
  if (kind === 'trash') deleteThreadRows(db, accountId, threadId)
  else setThreadLabels(db, accountId, threadId, add, remove)
}

function callServer(client: QueueableActor, threadId: string, kind: PendingKind, add: string[], remove: string[]): Promise<unknown> {
  return kind === 'trash' ? client.trashThread(threadId) : client.modifyThread(threadId, add, remove)
}

/**
 * Run a thread mutation, queueing it instead of failing when the machine cannot
 * reach Gmail. Returns whether the change was queued, so the caller can tell the
 * user their action is pending rather than done.
 */
export async function runOrQueue(
  db: DB,
  accountId: number,
  threadId: string,
  kind: PendingKind,
  add: string[],
  remove: string[],
  client: QueueableActor,
  notify: () => void,
): Promise<{ queued: boolean }> {
  try {
    await callServer(client, threadId, kind, add, remove)
    applyLocal(db, accountId, threadId, kind, add, remove)
    notify()
    return { queued: false }
  } catch (e) {
    if (!isTransientFailure(e)) throw e
    // Keep the user's change visible and replay it later.
    applyLocal(db, accountId, threadId, kind, add, remove)
    enqueueAction(db, accountId, threadId, kind, add, remove)
    notify()
    return { queued: true }
  }
}

/**
 * Replay everything queued for an account, oldest first. Stops at the first
 * transient failure: the network is evidently still down, and continuing would
 * burn every row's retry budget in one pass. A permanent failure drops the row —
 * the next delta sync reconciles whatever the local store got wrong.
 */
export async function processActionQueue(
  db: DB,
  accountId: number,
  client: QueueableActor,
  notify: () => void,
  now: number = Date.now(),
): Promise<{ sent: number; dropped: number }> {
  let sent = 0
  let dropped = 0
  for (const action of claimDueActions(db, accountId, now)) {
    try {
      await callServer(client, action.threadId, action.kind, action.add, action.remove)
      deleteAction(db, action.id)
      sent++
    } catch (e) {
      if (isTransientFailure(e)) {
        failAction(db, action.id, String(e), now)
        break
      }
      console.warn('[action-queue] dropping unreplayable action', action.id, e)
      deleteAction(db, action.id)
      dropped++
    }
  }
  if (sent > 0 || dropped > 0) notify()
  return { sent, dropped }
}
