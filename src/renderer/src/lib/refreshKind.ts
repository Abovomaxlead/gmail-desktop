/**
 * Decides how refreshView (App.tsx) should refresh the current sidebar view
 * against Gmail: a real remote refresh for Inbox and fetchable label ids
 * (user labels, SPAM/TRASH), otherwise a local-only reload for views with no
 * matching remote endpoint (synthetic views, search, drafts, snoozed, settings).
 */

import type { LabelRow } from '../../../shared/types'
import type { View } from '../App'

export type RefreshKind = 'inbox' | 'label' | 'local'

/**
 * Decides how refreshView (App.tsx) should refresh a given view against
 * Gmail. Mirrors the gate selectView already applies (App.tsx ~452-454):
 * only INBOX and real Gmail label ids (user labels, plus the SPAM/TRASH
 * system labels) have a matching remote refresh endpoint. Every other view
 * — synthetic system views (ARCHIVE/ALL), other system labels not backed by
 * a fetchable label id (STARRED, SENT), search, drafts, snoozed, settings —
 * has no such endpoint and must fall back to a local-only reload, so
 * refreshView never sends a bogus labelId to the Gmail API.
 */
export function refreshKindFor(view: View, labels: LabelRow[]): RefreshKind {
  if (view.kind === 'inbox') return 'inbox'
  if (view.kind !== 'label') return 'local'
  const isUserLabel = labels.some((l) => l.id === view.labelId && l.type === 'user')
  return view.labelId === 'SPAM' || view.labelId === 'TRASH' || isUserLabel ? 'label' : 'local'
}
