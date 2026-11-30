/**
 * Resolves the reader's "folder chip" (the small label shown above an open
 * conversation, e.g. Inbox/Sent/a user label) from the current sidebar view,
 * falling back to the thread's own label membership for views without a
 * single current folder (search). Also decides whether the chip's remove (X)
 * affordance is meaningful for the resolved folder.
 */

import type { LabelRow, ThreadRow } from '../../../shared/types'
import type { View } from '../App'
import type { TFunction } from '../i18n'

// System (non-user) label ids the reader can encounter, mapped to their
// translation keys — and, for the search fallback below, the order in which we
// prefer to report them when a thread carries several.
const SYSTEM_LABEL_KEYS: Record<string, string> = {
  SENT: 'folder.sent',
  DRAFT: 'folder.drafts',
  SPAM: 'folder.spam',
  TRASH: 'folder.trash',
  STARRED: 'folder.starred',
}
const SYSTEM_LABEL_FALLBACK_ORDER = ['SENT', 'DRAFT', 'SPAM', 'TRASH', 'STARRED'] as const

export type FolderChip =
  | { label: string; kind: 'inbox' }
  | { label: string; kind: 'label'; labelId: string }
  | { label: string; kind: 'none' }

/**
 * Resolves the reader's folder chip (label text + whether its ✕ is meaningful)
 * from the current sidebar view. INBOX is removable (archives the thread);
 * a user label view is removable (removes just that label); every other
 * system view (Sent, Spam, Trash, Drafts, Starred, Archive/All Mail,
 * Snoozed) is shown without a ✕.
 *
 * Search has no single "current view" folder, so it falls back to the
 * thread's own label membership: Inbox first, then any user label present,
 * then a known system label, else "Archive".
 *
 * `t` localizes app-owned system names; user-label names (view.labelName for a
 * user label view, or a matched user LabelRow) are passed through untranslated.
 */
export function folderChipFor(view: View, thread: ThreadRow, labels: LabelRow[], t: TFunction): FolderChip {
  if (view.kind === 'inbox') return { label: t('folder.inbox'), kind: 'inbox' }
  if (view.kind === 'drafts') return { label: t('folder.drafts'), kind: 'none' }
  if (view.kind === 'snoozed') return { label: t('folder.snoozed'), kind: 'none' }
  if (view.kind === 'label') {
    const isUser = labels.some((l) => l.id === view.labelId && l.type === 'user')
    return isUser ? { label: view.labelName, kind: 'label', labelId: view.labelId } : { label: view.labelName, kind: 'none' }
  }

  // search (or any future view kind): derive from the thread's own labels.
  if (thread.labelIds.includes('INBOX')) return { label: t('folder.inbox'), kind: 'inbox' }
  const userLabel = labels.find((l) => l.type === 'user' && thread.labelIds.includes(l.id))
  if (userLabel) return { label: userLabel.name, kind: 'label', labelId: userLabel.id }
  for (const id of SYSTEM_LABEL_FALLBACK_ORDER) {
    if (thread.labelIds.includes(id)) return { label: t(SYSTEM_LABEL_KEYS[id]), kind: 'none' }
  }
  return { label: t('folder.archive'), kind: 'none' }
}
