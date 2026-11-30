/**
 * Pure data layer for the "Move to" picker (wave 3: `v` / Ctrl+Shift+V).
 * Computes the list of valid move targets for a thread (Inbox, applicable
 * user labels, Spam, Trash), supports filtering by typed query, and provides
 * clamped arrow-key navigation over the filtered list. Mirrors Gmail's
 * Move-to; the component just renders these, and App maps a picked target
 * onto api.moveThread / api.reportSpam.
 */

// Pure data layer for the "Move to" menu (wave 3: `v` / Ctrl+Shift+V).
// Mirrors Gmail's Move-to: Inbox (only when the thread left it), user labels
// the thread doesn't already carry, then Spam and Trash. The component just
// renders these; App maps a picked target onto api.moveThread / api.reportSpam.

import type { LabelRow, ThreadRow } from '../../../shared/types'
import type { TFunction } from '../i18n'

export type MoveTargetKind = 'inbox' | 'label' | 'spam' | 'trash'

export interface MoveTarget {
  /** Gmail label id: 'INBOX', 'SPAM', 'TRASH', or a user label id. */
  id: string
  /** Localized display name; user-label names pass through untranslated. */
  name: string
  kind: MoveTargetKind
}

export function moveToTargets(thread: ThreadRow, labels: LabelRow[], t: TFunction): MoveTarget[] {
  const targets: MoveTarget[] = []
  if (!thread.labelIds.includes('INBOX')) targets.push({ id: 'INBOX', name: t('folder.inbox'), kind: 'inbox' })
  for (const l of labels) {
    if (l.type !== 'user') continue
    if (thread.labelIds.includes(l.id)) continue
    targets.push({ id: l.id, name: l.name, kind: 'label' })
  }
  if (!thread.labelIds.includes('SPAM')) targets.push({ id: 'SPAM', name: t('folder.spam'), kind: 'spam' })
  if (!thread.labelIds.includes('TRASH')) targets.push({ id: 'TRASH', name: t('folder.trash'), kind: 'trash' })
  return targets
}

export function filterTargets(targets: MoveTarget[], query: string): MoveTarget[] {
  const q = query.trim().toLowerCase()
  if (!q) return targets
  return targets.filter((tg) => tg.name.toLowerCase().includes(q))
}

/** Clamped (non-wrapping) arrow-key navigation over the filtered list. */
export function stepActiveIndex(count: number, current: number, delta: 1 | -1): number {
  if (count === 0) return 0
  return Math.min(count - 1, Math.max(0, current + delta))
}
