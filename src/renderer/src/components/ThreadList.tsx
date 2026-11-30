/**
 * Middle-column thread list: renders threads grouped by date with unread/
 * star/label-chip styling, per-row hover actions (archive, trash, mark read,
 * snooze), file-manager-style multi-select (click/ctrl-click/shift-click),
 * drag-to-copy-across-accounts, a right-click context menu, and the
 * `ListToolbar` header with bulk actions and pagination. While a list is still
 * loading it shows a spinner placeholder instead of its empty state.
 */

import { useMemo, useState } from 'react'
import type { LabelRow, ThreadRow } from '../../../shared/types'
import { type Density, type InboxType, densityPadding } from '../../../shared/settings'
import { groupThreads, type DateGroupLabel, type InboxSectionLabel } from '../lib/dateGroups'
import { mapLabelColorToDesignPair } from '../lib/labelColor'
import { loadPlaceholder } from '../lib/loadingState'
import { snoozePresets } from '../lib/snoozePresets'
import { useDelayedFlag } from '../lib/usePending'
import { useT } from '../i18n'
import { Archive, Check, Important, MarkRead, MarkUnread, Snooze, Star, StarFilled, Trash } from './icons'
import { LoadingBlock, Spinner } from './Spinner'
import { ListToolbar } from './ListToolbar'
import { useContextMenu } from './ContextMenu'
import { buildThreadMenu } from '../lib/threadMenu'
import type { MoveTarget } from '../lib/moveTo'

// Maps the (English, stable) date-group tokens returned by groupByDate to their
// translation keys — the tokens double as lookup ids so dateGroups stays pure.
const GROUP_KEYS: Record<DateGroupLabel | InboxSectionLabel, string> = {
  Today: 'threadList.dateToday',
  Yesterday: 'threadList.dateYesterday',
  'This week': 'threadList.dateThisWeek',
  Earlier: 'threadList.dateEarlier',
  Unread: 'threadList.sectionUnread',
  Starred: 'threadList.sectionStarred',
  Important: 'threadList.sectionImportant',
  'Everything else': 'threadList.sectionOther',
}

/** First user label attached to the thread, in the thread's own labelIds order. */
function firstUserLabel(t: ThreadRow, labels: LabelRow[]): LabelRow | undefined {
  for (const labelId of t.labelIds) {
    const label = labels.find((l) => l.id === labelId && l.type === 'user')
    if (label) return label
  }
  return undefined
}

export function ThreadList({
  threads,
  selectedId,
  accountId,
  labels,
  selectedIds,
  onSelect,
  onRefresh,
  onArchive,
  onTrash,
  onToggleRead,
  onToggleStar,
  onToggleSelect,
  onSelectAll,
  onBulkArchive,
  onBulkTrash,
  onBulkMarkRead,
  onSnooze,
  onThreadDragChange,
  syncing,
  loading,
  refreshing,
  headerNote,
  density = 'comfortable',
  pagination,
  paneRight = true,
  inboxType = 'default',
  removingIds,
  contextActions,
}: {
  threads: ThreadRow[]
  selectedId: string | null
  accountId: number
  labels: LabelRow[]
  // Real Set<threadId> selection model (owned by App).
  selectedIds: Set<string>
  onSelect: (id: string) => void
  onRefresh: () => void
  onArchive?: (id: string) => void
  onTrash?: (id: string) => void
  onToggleRead?: (t: ThreadRow) => void
  onToggleStar?: (t: ThreadRow) => void
  // 'toggle' flips one row (plain checkbox / ctrl-click); 'range' selects the
  // anchor..target span (shift-click / shift-checkbox). Neither opens the thread.
  onToggleSelect: (threadId: string, mode: 'toggle' | 'range') => void
  onSelectAll: () => void
  onBulkArchive: () => void
  onBulkTrash: () => void
  onBulkMarkRead: () => void
  onSnooze?: (t: ThreadRow, at: number) => void
  // Lifted drag state so App can show a cross-account copy drop bar while a
  // thread row is being dragged. Called true on dragstart, false on dragend
  // (dragend always fires — on drop or cancel).
  onThreadDragChange?: (dragging: boolean) => void
  syncing?: boolean
  // A store read for this list is in flight. Only visible while the list has no
  // rows yet (it replaces the "no conversations" text with a spinner) — a
  // background reload of a list already on screen must not blank it out.
  loading?: boolean
  // A Gmail fetch (refresh button, view switch, remote search) is running:
  // spins the toolbar's refresh icon and the header-note spinner.
  refreshing?: boolean
  headerNote?: string
  density?: Density
  // Task 3c: page label + prev/next, offset pagination over the store query.
  // Absent for unpaginated views (search, drafts, snoozed).
  pagination?: { label: string; hasPrev: boolean; hasNext: boolean; onPrev: () => void; onNext: () => void }
  // The design's list right border only exists when the reading pane sits
  // beside the list (design `listBorder` is 'none' when pane off, ~line 608).
  paneRight?: boolean
  // Inbox ordering/sectioning (default date buckets, or unread/starred/important
  // first). Only the inbox passes a non-default value; label/search stay 'default'.
  inboxType?: InboxType
  // Ids of rows being optimistically removed: they animate out (fade+collapse)
  // via `.thread-removing` before App commits their removal from `threads`.
  removingIds?: Set<string>
  contextActions?: {
    reply: (threadId: string) => void
    replyAll: (threadId: string) => void
    forward: (threadId: string) => void
    move: (thread: ThreadRow, target: MoveTarget) => void
    setLabels: (threadId: string, add: string[], remove: string[]) => void
    setImportant: (threadId: string, important: boolean) => void
    mute: (threadId: string) => void
    searchFromSender: (email: string) => void
  }
}) {
  // Named `tr` because the thread-row map callback below already binds `t`.
  const tr = useT()
  const ctx = useContextMenu()
  const menuStrings = {
    reply: tr('reader.reply'),
    replyAll: tr('reader.replyAll'),
    forward: tr('reader.forward'),
    archive: tr('toolbar.archive'),
    trash: tr('toolbar.delete'),
    markRead: tr('ctx.mail.markRead'),
    markUnread: tr('ctx.mail.markUnread'),
    markImportant: tr('ctx.mail.markImportant'),
    markNotImportant: tr('ctx.mail.markNotImportant'),
    snooze: tr('threadList.snooze'),
    moveTo: tr('moveTo.title'),
    labelAs: tr('ctx.mail.labelAs'),
    mute: tr('ctx.mail.mute'),
    searchFrom: tr('ctx.mail.searchFrom'),
    noLabels: tr('reader.noLabels'),
  }
  const [snoozeMenuFor, setSnoozeMenuFor] = useState<string | null>(null)
  const groups = useMemo(() => groupThreads(threads, inboxType), [threads, inboxType])
  const rowPadding = densityPadding(density)

  // Spinner-vs-empty for the row area: a load that resolves inside the delay
  // shows neither, so a fast local read never flashes "no conversations".
  const spinnerReady = useDelayedFlag(Boolean(loading))
  const placeholder = loadPlaceholder({
    hasContent: threads.length > 0,
    loading: Boolean(loading),
    spinnerReady,
  })

  const visibleSelectedCount = threads.reduce((n, t) => (selectedIds.has(t.id) ? n + 1 : n), 0)
  const allSelected = threads.length > 0 && visibleSelectedCount === threads.length
  const someSelected = visibleSelectedCount > 0 && !allSelected

  return (
    <div className={`fade-in flex h-full w-full min-w-0 flex-col ${paneRight ? 'border-r border-[var(--hairline)]' : ''}`}>
      <ListToolbar
        allSelected={allSelected}
        someSelected={someSelected}
        hasSelection={visibleSelectedCount > 0}
        onSelectAll={onSelectAll}
        onRefresh={onRefresh}
        onBulkArchive={onBulkArchive}
        onBulkTrash={onBulkTrash}
        onBulkMarkRead={onBulkMarkRead}
        pagination={pagination}
        refreshing={refreshing}
      />
      {(headerNote !== undefined || syncing) && (
        <div className="flex items-center gap-2 px-3 py-2 text-[var(--text-2)]">
          {/* The note itself says what is happening; the spinner just proves it
              is still happening. */}
          {(refreshing || syncing) && <Spinner size={12} className="flex-none" />}
          {headerNote !== undefined && <span className="text-xs">{headerNote}</span>}
          {syncing && <span className="text-xs">{tr('threadList.syncing')}</span>}
        </div>
      )}
      <div className="flex flex-1 flex-col overflow-x-hidden overflow-y-auto">
      {placeholder === 'spinner' && <LoadingBlock label={tr('loading.threads')} />}
      {placeholder === 'empty' && (
        <div className="text-center text-sm text-[var(--text-2)]" style={{ padding: '80px 20px' }}>
          {tr('threadList.empty')}
        </div>
      )}
      {groups.map((group) => (
        <div key={group.label}>
          <div
            className="text-xs font-semibold text-[var(--text-2)]"
            style={{ padding: '14px 16px 6px', letterSpacing: '.3px' }}
          >
            {tr(GROUP_KEYS[group.label])}
          </div>
          {group.items.map((t) => {
            const open = t.id === selectedId
            const starred = t.labelIds.includes('STARRED')
            // Gmail's importance marker: the chevron next to the subject.
            const important = t.labelIds.includes('IMPORTANT')
            const checked = selectedIds.has(t.id)
            const label = firstUserLabel(t, labels)
            const chip = label ? { ...mapLabelColorToDesignPair(label.color), name: label.name.split('/').pop() || label.name } : null
            // Selected bg overrides read/unread/open (design row rowBg ~641,652).
            const rowBg = checked
              ? 'var(--row-selected)'
              : open
                ? 'var(--row-open)'
                : t.unread
                  ? 'var(--surface)'
                  : 'var(--surface-raised)'
            const dateColor = t.unread ? 'var(--text-1)' : 'var(--text-2)'
            const dateWeight = t.unread ? 700 : 400

            return (
              <div
                key={t.id}
                draggable
                title={tr('threadList.dragToCopy')}
                onDragStart={(e) => {
                  e.dataTransfer.setData('application/x-gmail-thread', JSON.stringify({ accountId, threadId: t.id }))
                  onThreadDragChange?.(true)
                }}
                // dragend always fires (drop or cancel), so it's the reliable
                // place to tear the drop bar down.
                onDragEnd={() => onThreadDragChange?.(false)}
                // Suppress the browser's text selection when shift-clicking a
                // range (mousedown is where the selection would start).
                onMouseDown={(e) => {
                  if (e.shiftKey) e.preventDefault()
                }}
                // Modifier clicks multi-select instead of opening: ctrl/cmd
                // toggles the row, shift ranges from the anchor. A plain click
                // opens the thread as before.
                onClick={(e) => {
                  if (e.shiftKey) onToggleSelect(t.id, 'range')
                  else if (e.ctrlKey || e.metaKey) onToggleSelect(t.id, 'toggle')
                  else onSelect(t.id)
                }}
                onContextMenu={(e) => {
                  if (!onArchive || !onTrash || !onToggleRead || !onSnooze || !contextActions) return
                  ctx.open(
                    e,
                    buildThreadMenu(
                      t,
                      labels,
                      Date.now(),
                      tr,
                      {
                        reply: () => contextActions.reply(t.id),
                        replyAll: () => contextActions.replyAll(t.id),
                        forward: () => contextActions.forward(t.id),
                        archive: () => onArchive(t.id),
                        trash: () => onTrash(t.id),
                        toggleRead: () => onToggleRead(t),
                        snooze: (at) => onSnooze(t, at),
                        move: (target) => contextActions.move(t, target),
                        setLabels: (add, remove) => contextActions.setLabels(t.id, add, remove),
                        setImportant: (important) => contextActions.setImportant(t.id, important),
                        mute: () => contextActions.mute(t.id),
                        searchFromSender: (email) => contextActions.searchFromSender(email),
                      },
                      menuStrings,
                    ),
                  )
                }}
                className={`group relative flex cursor-pointer items-start gap-2 border-b border-[var(--hairline)] transition-[box-shadow,background] duration-100 hover:z-[1] hover:shadow-[inset_0_0_0_100vw_var(--hover),0_1px_2px_rgba(60,64,67,.15)]${removingIds?.has(t.id) ? ' thread-removing' : ''}`}
                style={{ padding: rowPadding, background: rowBg }}
              >
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation()
                    onToggleSelect(t.id, e.shiftKey ? 'range' : 'toggle')
                  }}
                  aria-label={checked ? tr('threadList.deselect') : tr('threadList.select')}
                  className="mt-0.5 flex h-[18px] w-[18px] flex-none items-center justify-center rounded-[3px] border-2 text-[12px] leading-none text-white"
                  style={{ borderColor: checked ? 'var(--accent)' : 'var(--text-2)', background: checked ? 'var(--accent)' : 'var(--surface)' }}
                >
                  {checked && <Check size={12} />}
                </button>
                <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                  <div className="relative flex min-w-0 items-center gap-2">
                    <span
                      className="min-w-0 flex-initial overflow-hidden text-ellipsis whitespace-nowrap text-sm text-[var(--text-1)]"
                      style={{ fontWeight: t.unread ? 700 : 400 }}
                    >
                      {t.participants}
                    </span>
                    {chip && (
                      <span
                        className="flex-none rounded text-[11px] font-medium"
                        style={{ padding: '1px 8px', color: chip.fg, background: chip.bg }}
                      >
                        {chip.name}
                      </span>
                    )}
                    <span
                      className="ml-auto flex-none text-xs group-hover:opacity-0"
                      style={{ color: dateColor, fontWeight: dateWeight }}
                    >
                      {new Date(t.lastMessageAt).toLocaleDateString()}
                    </span>
                    {(onArchive || onTrash || onToggleRead || onSnooze) && (
                      // Overlay, not in-flow: absolutely positioned against the
                      // header line (made `relative` above) so the icon
                      // buttons — taller than the date text they cover — never
                      // grow this line's (and therefore the row's) height.
                      // Solid row bg behind it keeps the date from shimmering
                      // through underneath the icons.
                      <span
                        className="absolute top-1/2 right-2 hidden -translate-y-1/2 items-center gap-1 rounded-full text-xs group-hover:flex"
                        style={{ background: rowBg }}
                        onClick={(e) => e.stopPropagation()}
                      >
                        {onArchive && (
                          <button
                            title={tr('toolbar.archive')}
                            onClick={() => onArchive(t.id)}
                            className="rounded-full p-1 hover:bg-[var(--hover)]"
                          >
                            <Archive size={18} />
                          </button>
                        )}
                        {onTrash && (
                          <button
                            title={tr('toolbar.delete')}
                            onClick={() => onTrash(t.id)}
                            className="rounded-full p-1 hover:bg-[var(--hover)]"
                          >
                            <Trash size={18} />
                          </button>
                        )}
                        {onToggleRead && (
                          <button
                            title={t.unread ? tr('threadList.markRead') : tr('threadList.markUnread')}
                            onClick={() => onToggleRead(t)}
                            className="rounded-full p-1 hover:bg-[var(--hover)]"
                          >
                            {t.unread ? <MarkRead size={18} /> : <MarkUnread size={18} />}
                          </button>
                        )}
                        {onSnooze && (
                          <span className="relative">
                            <button
                              title={tr('threadList.snooze')}
                              onClick={() => setSnoozeMenuFor((cur) => (cur === t.id ? null : t.id))}
                              className="rounded-full p-1 hover:bg-[var(--hover)]"
                            >
                              <Snooze size={18} />
                            </button>
                            {snoozeMenuFor === t.id && (
                              <div className="menu-in absolute top-full left-0 z-10 min-w-[170px] rounded-md border border-[var(--hairline-strong)] bg-[var(--surface)] shadow-lg">
                                {snoozePresets(Date.now(), tr).map((p) => (
                                  <div
                                    key={p.id}
                                    onClick={() => {
                                      onSnooze(t, p.at)
                                      setSnoozeMenuFor(null)
                                    }}
                                    className="cursor-pointer px-2.5 py-1.5 whitespace-nowrap font-normal text-[var(--text-1)] hover:bg-[var(--hover)]"
                                  >
                                    {p.label}
                                  </div>
                                ))}
                              </div>
                            )}
                          </span>
                        )}
                      </span>
                    )}
                  </div>
                  <div
                    className="flex min-w-0 items-center gap-1.5 overflow-hidden text-ellipsis whitespace-nowrap text-[13px]"
                    style={{ color: t.unread ? 'var(--text-1)' : 'var(--text-2)', fontWeight: t.unread ? 600 : 400 }}
                  >
                    {important && (
                      <span
                        title={tr('threadList.important')}
                        aria-label={tr('threadList.important')}
                        className="flex-none leading-none"
                        style={{ color: '#f2b30a' }}
                      >
                        <Important size={14} />
                      </span>
                    )}
                    <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">{t.subject}</span>
                  </div>
                  <div className="flex min-w-0 items-center gap-2">
                    <span className="min-w-0 flex-1 overflow-hidden text-ellipsis whitespace-nowrap text-[13px] text-[var(--text-3)]">
                      {t.snippet}
                    </span>
                    {onToggleStar && (
                      <button
                        onClick={(e) => {
                          e.stopPropagation()
                          onToggleStar(t)
                        }}
                        className="flex-none border-none bg-transparent p-0 leading-none"
                        style={{ color: starred ? '#f9ab00' : '#c5c9ce' }}
                      >
                        {starred ? <StarFilled size={18} /> : <Star size={18} />}
                      </button>
                    )}
                  </div>
                </div>
              </div>
            )
          })}
        </div>
      ))}
      </div>
      {ctx.menu}
    </div>
  )
}
