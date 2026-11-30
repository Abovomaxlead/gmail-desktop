/**
 * Draft lifecycle sync: create/update a Gmail draft from a compose payload (MIME-encoded
 * and sent to the API before the local drafts table is updated), refresh the full local
 * draft list from Gmail, and discard drafts both remotely and locally (tolerating a
 * remote delete failure if the draft is already gone).
 */

import type { DB } from '../store/db'
import type { GmailApiDraft, GmailDraftStub } from '../gmail/api-types'
import type { ComposePayload } from '../../shared/types'
import { buildMime, toRawBase64Url } from '../gmail/mime'
import { mapMessage } from '../gmail/mapping'
import { splitAddresses } from '../../shared/address'
import { deleteDraftRow, listDraftRows, replaceDraftRows, upsertDraftRow } from '../store/drafts'

export async function saveDraft(
  db: DB,
  accountId: number,
  draftId: string | null,
  payload: ComposePayload,
  client: {
    createDraft(raw: string, threadId?: string): Promise<{ id: string }>
    updateDraft(id: string, raw: string, threadId?: string): Promise<{ id: string }>
  },
  notify: () => void,
): Promise<string> {
  const raw = toRawBase64Url(buildMime(payload))
  const res = draftId
    ? await client.updateDraft(draftId, raw, payload.threadId)
    : await client.createDraft(raw, payload.threadId)
  upsertDraftRow(db, accountId, { draftId: res.id, payload: { ...payload, draftId: res.id }, updatedAt: Date.now() })
  notify()
  return res.id
}

export async function refreshDrafts(
  db: DB,
  accountId: number,
  client: { listDrafts(): Promise<GmailDraftStub[]>; getDraft(id: string): Promise<GmailApiDraft> },
  notify: () => void,
): Promise<void> {
  const snapshotAt = Date.now()
  const stubs = await client.listDrafts()
  // Labels picked in the composer live only in the local row: they are applied
  // via messages.modify after the send, so there is no header for them and
  // Gmail's stored draft MIME cannot round-trip them. Rebuilding the payload
  // from that MIME would therefore silently drop the user's choice, so carry
  // it forward from whatever we already have locally.
  const localLabelIds = new Map<string, string[]>()
  for (const row of listDraftRows(db, accountId)) {
    const ids = row.payload.labelIds
    if (ids && ids.length > 0) localLabelIds.set(row.draftId, ids)
  }
  const rows = []
  for (const stub of stubs) {
    const d = await client.getDraft(stub.id)
    const m = mapMessage(d.message)
    const carriedLabelIds = localLabelIds.get(d.id)
    const payload: ComposePayload = {
      from: '', // filled by the composer's account context on resume
      to: splitAddresses(m.to),
      cc: splitAddresses(m.cc),
      // Gmail strips the Bcc header from stored drafts, so a resumed draft
      // has no recoverable Bcc recipients.
      bcc: [],
      subject: m.subject,
      text: m.bodyText ?? '',
      html: m.bodyHtml ?? (m.bodyText ? `<p>${m.bodyText}</p>` : ''),
      attachments: [],
      threadId: d.message.threadId,
      draftId: d.id,
      ...(carriedLabelIds ? { labelIds: carriedLabelIds } : {}),
    }
    rows.push({ draftId: d.id, payload, updatedAt: m.date })
  }
  replaceDraftRows(db, accountId, rows, snapshotAt)
  notify()
}

export async function discardDraft(
  db: DB,
  accountId: number,
  draftId: string,
  client: { deleteDraft(id: string): Promise<unknown> },
  notify: () => void,
): Promise<void> {
  try {
    await client.deleteDraft(draftId)
  } catch (e) {
    console.warn('[drafts] remote delete failed (already gone?):', e)
  }
  deleteDraftRow(db, accountId, draftId)
  notify()
}
