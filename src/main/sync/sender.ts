/**
 * Outbox sender: on a periodic timer, drains each connected account's queued outgoing
 * messages one at a time (claimNext), MIME-encodes and sends each via the Gmail API,
 * marks it sent or failed, and cleans up the originating draft (remotely and locally)
 * once a queued reply-to-draft is confirmed sent.
 */

import type { DB } from '../store/db'
import type { AppContext } from '../context'
import { claimNext, markFailed, markSent } from '../store/outbox'
import { buildMime, toRawBase64Url } from '../gmail/mime'
import { listAccounts } from '../store/accounts'
import { deleteDraftRow } from '../store/drafts'

export interface MessageSender {
  sendMessage(raw: string, threadId?: string): Promise<{ id: string }>
  deleteDraft(id: string): Promise<unknown>
  modifyMessage(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown>
}

export async function processOutbox(
  db: DB,
  accountId: number,
  client: MessageSender,
  notify: () => void,
  now: number = Date.now(),
): Promise<void> {
  for (;;) {
    const item = claimNext(db, accountId, now)
    if (!item) return
    notify()
    let sent = false
    let sentId: string | null = null
    try {
      const res = await client.sendMessage(toRawBase64Url(buildMime(item.payload)), item.payload.threadId)
      sent = true
      sentId = res.id
    } catch (e) {
      markFailed(db, item.id, String(e), now)
    }
    // A markSent failure must not re-queue: the message is already accepted by
    // Gmail, and a retry would send a duplicate.
    if (sent) markSent(db, item.id)
    // Same reasoning for labelling: the message is out. A failed modify costs
    // the label, not the mail, so it must never bubble out of the loop.
    const labelIds = item.payload.labelIds
    if (sent && sentId && labelIds && labelIds.length > 0) {
      await client.modifyMessage(sentId, labelIds, []).catch(() => {})
    }
    if (sent && item.payload.draftId) {
      void client.deleteDraft(item.payload.draftId).catch(() => {})
      deleteDraftRow(db, item.accountId, item.payload.draftId)
    }
    notify()
  }
}

export function startSenderLoop(
  ctx: AppContext,
  clientForAccount: (accountId: number) => MessageSender,
  intervalMs = 15_000,
): NodeJS.Timeout {
  const tick = (): void => {
    for (const a of listAccounts(ctx.db).filter((a) => a.connectionState === 'connected')) {
      processOutbox(ctx.db, a.id, clientForAccount(a.id), () =>
        ctx.broadcast({ scope: 'outbox', accountId: a.id }),
      ).catch((e) => console.warn(`[sender] account ${a.email}:`, e))
    }
  }
  return setInterval(tick, intervalMs)
}
