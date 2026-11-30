/**
 * Cross-account label copy planning: enumerates every message id under a source-account
 * label (paged), previews how many are new vs. already copied to a target account (via
 * the transfers table), and resolves/creates the matching label by name on the target
 * account. The actual per-message copy is executed by transfer.ts.
 */

import type { DB } from '../store/db'
import type { GmailMessageStub } from '../gmail/api-types'
import { planLabelTargets, type LabelDragTargets } from '../store/transfers'
import { listLabelRows } from '../store/labels'

export interface LabelCopyClient {
  listMessageStubs(opts: {
    labelIds?: string[]
    maxResults?: number
    pageToken?: string
  }): Promise<{ messages: GmailMessageStub[]; nextPageToken?: string }>
  createLabel(body: {
    name: string
    color?: { backgroundColor: string; textColor: string }
  }): Promise<{ id: string }>
}

export async function enumerateLabelMessageIds(client: LabelCopyClient, labelId: string): Promise<string[]> {
  const ids: string[] = []
  let pageToken: string | undefined
  do {
    const { messages, nextPageToken } = await client.listMessageStubs({
      labelIds: [labelId],
      maxResults: 500,
      pageToken,
    })
    for (const m of messages) ids.push(m.id)
    pageToken = nextPageToken
  } while (pageToken)
  return ids
}

export interface LabelCopyPlan extends LabelDragTargets {
  total: number
  /** Messages already sitting under the dragged label in the target — nothing to do. */
  alreadyPresent: number
  /** The existing target-account label matching the dragged label's name, or null if it must be created. */
  targetLabelId: string | null
}

/**
 * Enumerate the source label and split its messages three ways against the
 * target account: import (not there yet), apply-label (already copied under a
 * different label — just add this one), and skip (already under this label).
 * Read-only: never creates the target label (that only happens on start).
 */
export async function planLabelCopy(
  db: DB,
  client: LabelCopyClient,
  sourceAccountId: number,
  targetAccountId: number,
  labelId: string,
): Promise<LabelCopyPlan> {
  const all = await enumerateLabelMessageIds(client, labelId)
  const labelName = listLabelRows(db, sourceAccountId).find((l) => l.id === labelId)?.name ?? ''
  const targetLabel = listLabelRows(db, targetAccountId).find((l) => l.type === 'user' && l.name === labelName)
  // '' matches no label id, so when the target label does not exist yet nothing
  // counts as "already under it" — everything is import or apply.
  const { toImport, toApply } = planLabelTargets(db, sourceAccountId, targetAccountId, all, targetLabel?.id ?? '')
  return {
    total: all.length,
    toImport,
    toApply,
    alreadyPresent: all.length - toImport.length - toApply.length,
    targetLabelId: targetLabel?.id ?? null,
  }
}

export async function previewLabelCopy(
  db: DB,
  client: LabelCopyClient,
  sourceAccountId: number,
  targetAccountId: number,
  labelId: string,
): Promise<{ total: number; toImport: number; toApply: number; skipped: number }> {
  const { total, toImport, toApply, alreadyPresent } = await planLabelCopy(db, client, sourceAccountId, targetAccountId, labelId)
  return { total, toImport: toImport.length, toApply: toApply.length, skipped: alreadyPresent }
}

/** Just the label-creating slice of a client — all `resolveTargetLabelId` needs. */
export type LabelCreator = Pick<LabelCopyClient, 'createLabel'>

export async function resolveTargetLabelId(
  db: DB,
  client: LabelCreator,
  targetAccountId: number,
  labelName: string,
  color?: { backgroundColor: string; textColor: string } | null,
): Promise<string> {
  const existing = listLabelRows(db, targetAccountId).find((l) => l.type === 'user' && l.name === labelName)
  if (existing) return existing.id
  const created = await client.createLabel(color ? { name: labelName, color } : { name: labelName })
  return created.id
}
