/**
 * Left-hand mail navigation sidebar: the Compose button, Gmail's system
 * folders (Inbox, Starred, Snoozed, Sent, Drafts, Archive, All Mail, Spam,
 * Trash, category tabs) with unread/item counts, and the user-label tree.
 * Supports drag-and-drop of threads onto folders/labels, dragging labels
 * out for cross-account copy, and a right-click label context menu.
 */

import type { DragEvent } from 'react'
import type { AccountRow, LabelRow, ViewCounts } from '../../../shared/types'
import { type Density, visibleSystemViews } from '../../../shared/settings'
import { GMAIL_LABEL_COLORS } from './LabelManager'
import { Plus } from './icons'
import type { View } from '../App'
import { useT } from '../i18n'
import { LABEL_TRANSFER_TYPE, labelDragData } from '../lib/labelDrag'
import { useContextMenu } from './ContextMenu'
import { buildLabelMenu, type LabelMenuActions } from '../lib/labelMenu'

// Verbatim from docs/design/Gmail.dc.html (the ICONS map, lines ~399-408).
const FOLDER_ICONS: Record<string, string> = {
  inbox:
    '<polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/><path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>',
  starred:
    '<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>',
  snoozed: '<circle cx="12" cy="12" r="9"/><polyline points="12 8 12 12 15 14"/>',
  sent: '<line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/>',
  drafts:
    '<path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.5 2.5a2.12 2.12 0 0 1 3 3L12 15l-4 1 1-4z"/>',
  archive: '<polyline points="21 8 21 21 3 21 3 8"/><rect x="1" y="3" width="22" height="5"/><line x1="10" y1="12" x2="14" y2="12"/>',
  spam:
    '<polygon points="7.86 2 16.14 2 22 7.86 22 16.14 16.14 22 7.86 22 2 16.14 2 7.86 7.86 2"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/>',
  trash:
    '<polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  allmail:
    '<rect width="16" height="13" x="6" y="4" rx="2"/><path d="m22 7-7.1 3.78c-.57.3-1.23.3-1.8 0L6 7"/><path d="M2 8v11c0 1.1.9 2 2 2h14"/>',
  social:
    '<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
  updates:
    '<circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/>',
  forums:
    '<path d="M14 9a2 2 0 0 1-2 2H6l-4 4V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2z"/><path d="M18 9h2a2 2 0 0 1 2 2v11l-4-4h-6a2 2 0 0 1-2-2v-1"/>',
  promotions:
    '<path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z"/><line x1="7" y1="7" x2="7.01" y2="7"/>',
}

function FolderIcon({ id }: { id: string }) {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      dangerouslySetInnerHTML={{ __html: FOLDER_ICONS[id] }}
    />
  )
}

// Order is significant, following Gmail's own sidebar: the primary folders
// first (Inbox … Archive, then All Mail before Spam/Trash), and Gmail's
// inbox categories (Social, Updates, Forums, Promotions) grouped at the end.
// `ALL` and the `CATEGORY_*` ids resolve through the plain label predicate in
// the store; `viewFor`'s default already turns them into `{ kind: 'label' }`.
export const SYSTEM_VIEWS: { key: string; labelId: string; titleKey: string }[] = [
  { key: 'inbox', labelId: 'INBOX', titleKey: 'folder.inbox' },
  { key: 'starred', labelId: 'STARRED', titleKey: 'folder.starred' },
  { key: 'important', labelId: 'IMPORTANT', titleKey: 'folder.important' },
  { key: 'snoozed', labelId: '', titleKey: 'folder.snoozed' },
  { key: 'sent', labelId: 'SENT', titleKey: 'folder.sent' },
  { key: 'drafts', labelId: '', titleKey: 'folder.drafts' },
  { key: 'archive', labelId: 'ARCHIVE', titleKey: 'folder.archive' },
  { key: 'allmail', labelId: 'ALL', titleKey: 'folder.allmail' },
  { key: 'spam', labelId: 'SPAM', titleKey: 'folder.spam' },
  { key: 'trash', labelId: 'TRASH', titleKey: 'folder.trash' },
  { key: 'social', labelId: 'CATEGORY_SOCIAL', titleKey: 'folder.social' },
  { key: 'updates', labelId: 'CATEGORY_UPDATES', titleKey: 'folder.updates' },
  { key: 'forums', labelId: 'CATEGORY_FORUMS', titleKey: 'folder.forums' },
  { key: 'promotions', labelId: 'CATEGORY_PROMOTIONS', titleKey: 'folder.promotions' },
]

function viewFor(key: string, labelId: string, title: string): View {
  if (key === 'inbox') return { kind: 'inbox' }
  if (key === 'drafts') return { kind: 'drafts' }
  if (key === 'snoozed') return { kind: 'snoozed' }
  return { kind: 'label', labelId, labelName: title }
}

function isActive(view: View, v: View): boolean {
  if (view.kind !== v.kind) return false
  return view.kind !== 'label' || (v.kind === 'label' && view.labelId === v.labelId)
}

const ROW_BASE =
  'flex h-8 w-full cursor-pointer items-center gap-[18px] rounded-2xl border-none bg-none py-2 pr-3 text-sm my-px'

export function Sidebar({
  labels,
  view,
  counts,
  onSelect,
  onCompose,
  onManageLabels,
  onDropThread,
  accountId,
  onLabelDragChange,
  labelMenu,
  hiddenSystemViews = [],
  sidebarDensity = 'comfortable',
}: {
  labels: LabelRow[]
  view: View
  counts: ViewCounts
  onSelect: (v: View) => void
  onCompose: () => void
  onManageLabels: () => void
  onDropThread?: (labelId: string, threadId: string) => void
  accountId?: number | null
  onLabelDragChange?: (dragging: boolean) => void
  labelMenu?: {
    accounts: AccountRow[]
    currentAccountId: number
    actionsFor: (l: LabelRow) => LabelMenuActions
  }
  hiddenSystemViews?: string[]
  sidebarDensity?: Density
}) {
  const t = useT()
  const ctx = useContextMenu()
  // Sidebar row density is independent of the thread-list density.
  const rowBase =
    sidebarDensity === 'compact'
      ? 'flex h-7 w-full cursor-pointer items-center gap-[12px] rounded-xl border-none bg-none py-1 pr-3 text-sm my-px'
      : ROW_BASE
  const labelStrings = {
    color: t('ctx.label.color'),
    clearColor: t('labels.none'),
    inLabelList: t('ctx.label.inLabelList'),
    show: t('ctx.label.show'),
    showIfUnread: t('ctx.label.showIfUnread'),
    hide: t('ctx.label.hide'),
    inMessageList: t('ctx.label.inMessageList'),
    edit: t('ctx.label.edit'),
    remove: t('ctx.label.delete'),
    addSublabel: t('ctx.label.addSublabel'),
    share: t('ctx.label.share'),
  }
  const users = labels
    .filter((l) => l.type === 'user')
    .filter((l) => l.labelListVisibility !== 'labelHide')
    .filter((l) => l.labelListVisibility !== 'labelShowIfUnread' || l.unreadCount > 0)
    .sort((a, b) => a.name.localeCompare(b.name))

  const dropProps = (key: string, labelId: string) =>
    onDropThread && labelId && (key === 'label' || key === 'inbox' || key === 'trash')
      ? {
          onDragOver: (e: DragEvent) => e.preventDefault(),
          onDrop: (e: DragEvent) => {
            const data = e.dataTransfer.getData('application/x-gmail-thread')
            if (data) onDropThread(labelId, (JSON.parse(data) as { threadId: string }).threadId)
          },
        }
      : {}

  const folderCount = (key: string): number => {
    switch (key) {
      case 'inbox':
        return counts.inbox
      case 'starred':
        return counts.starred
      case 'snoozed':
        return counts.snoozed
      case 'sent':
        return counts.sent
      case 'drafts':
        return counts.drafts
      case 'archive':
        return counts.archive
      case 'spam':
        return counts.spam
      case 'trash':
        return counts.trash
      case 'allmail':
        return counts.allmail
      case 'social':
        return counts.social
      case 'updates':
        return counts.updates
      case 'forums':
        return counts.forums
      case 'promotions':
        return counts.promotions
      default:
        return 0
    }
  }

  const folderRow = (key: string, labelId: string, title: string) => {
    const v = viewFor(key, labelId, title)
    const active = isActive(view, v)
    const count = folderCount(key)
    return (
      <div
        key={key}
        onClick={() => onSelect(v)}
        {...dropProps(key, labelId)}
        style={{ paddingLeft: 24 }}
        className={`${rowBase} ${
          active
            ? 'bg-[color-mix(in_srgb,var(--accent)_13%,transparent)] font-bold text-[var(--accent)] hover:bg-[var(--row-selected)]'
            : 'font-normal text-[var(--text-1)] hover:bg-[var(--hover)]'
        }`}
      >
        <span className={`flex h-5 w-5 shrink-0 items-center justify-center ${active ? 'text-[var(--accent)]' : 'text-[var(--text-2)]'}`}>
          <FolderIcon id={key} />
        </span>
        <span className="flex-1 overflow-hidden text-ellipsis whitespace-nowrap text-left">{title}</span>
        <span className={`text-xs ${active ? 'text-[var(--accent)]' : 'text-[var(--text-2)]'}`}>{count > 0 ? count : ''}</span>
      </div>
    )
  }

  const labelRow = (l: LabelRow, depth: number, title: string) => {
    const v = viewFor('label', l.id, title)
    const active = isActive(view, v)
    const palette = l.color ? GMAIL_LABEL_COLORS.find((c) => c.bg === l.color) : undefined
    const chipBg = active ? (l.color ?? undefined) : undefined
    const chipFg = active ? (palette?.text ?? undefined) : undefined
    return (
      <div
        key={l.id}
        onClick={() => onSelect(v)}
        onContextMenu={(e) => {
          if (labelMenu)
            ctx.open(e, buildLabelMenu(l, labelMenu.accounts, labelMenu.currentAccountId, labelMenu.actionsFor(l), labelStrings, t))
        }}
        {...dropProps('label', l.id)}
        draggable={accountId != null}
        onDragStart={(e) => {
          if (accountId == null) return
          e.dataTransfer.setData(LABEL_TRANSFER_TYPE, labelDragData(accountId, l.id, l.name))
          e.dataTransfer.effectAllowed = 'copy'
          onLabelDragChange?.(true)
        }}
        onDragEnd={() => onLabelDragChange?.(false)}
        style={{
          paddingLeft: 24 + depth * 14,
          ...(chipBg ? { backgroundColor: chipBg } : {}),
          ...(chipFg ? { color: chipFg } : {}),
        }}
        className={`${rowBase} ${
          active ? 'font-semibold hover:bg-[var(--row-selected)]!' : 'font-normal text-[var(--text-1)] hover:bg-[var(--hover)]'
        }`}
      >
        <span className="h-4 w-4 shrink-0 rounded" style={{ background: l.color ?? 'var(--hairline-strong)' }} />
        <span className="flex-1 overflow-hidden text-ellipsis whitespace-nowrap text-left">{title}</span>
        <span className="text-xs text-[var(--text-2)]">{l.count > 0 ? l.count : ''}</span>
      </div>
    )
  }

  return (
    <div className="flex h-full min-h-0 w-full shrink-0 flex-col overflow-y-auto p-2">
      <div className="px-2 pb-2">
        <button
          onClick={onCompose}
          className="flex items-center gap-[14px] rounded-2xl bg-[#c2e7ff] py-4 pl-4 pr-6 text-sm font-medium text-[#001d35] shadow-[0_1px_3px_rgba(60,64,67,.15)] hover:bg-[#dbeafe] hover:shadow-[0_1px_3px_1px_rgba(66,133,244,.3)]"
        >
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="#001d35" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M12 20h9" />
            <path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" />
          </svg>
          {t('sidebar.compose')}
        </button>
      </div>
      <nav className="flex flex-col">
        {(() => {
          const visible = new Set(visibleSystemViews(SYSTEM_VIEWS.map((s) => s.key), hiddenSystemViews))
          return SYSTEM_VIEWS.filter((s) => visible.has(s.key)).map((s) => folderRow(s.key, s.labelId, t(s.titleKey)))
        })()}
        <div className="flex items-center justify-between pt-4 pb-1.5 pl-6 pr-3 text-sm text-[var(--text-1)]">
          {t('sidebar.labels')}
          <button onClick={onManageLabels} title={t('sidebar.manageLabels')} aria-label={t('sidebar.manageLabels')} className="flex items-center rounded-full p-1 text-[var(--text-2)] hover:bg-[var(--hover)]">
            <Plus size={16} />
          </button>
        </div>
        {users.map((l) => {
          const depth = l.name.split('/').length - 1
          const short = l.name.split('/').pop() || l.name
          return labelRow(l, depth, short)
        })}
      </nav>
      {ctx.menu}
    </div>
  )
}
