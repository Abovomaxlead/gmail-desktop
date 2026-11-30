/**
 * Toolbar rendered above the thread list: select-all checkbox, refresh
 * button, bulk Archive/Trash/Mark-as-read actions (shown only while rows are
 * selected), and offset-pagination controls (page label + prev/next) on the
 * right for paginated views.
 */

import type { ReactNode } from 'react'
import { Archive, Check, Dash, MarkRead, Refresh, Trash } from './icons'
import { Spinner } from './Spinner'
import { useT } from '../i18n'

// Toolbar above the thread list: select-all control, refresh, and (when a
// selection exists) the bulk Archive / Trash / Mark-as-read actions. Exact
// metrics come from docs/design/Gmail.dc.html (toolbar ~lines 147-177). The
// right side holds the Task 3c pagination controls (page label + prev/next).

const ROUND_BTN =
  'flex h-10 w-10 items-center justify-center rounded-full border-none bg-transparent text-[var(--text-2)] hover:bg-[var(--hover)]'

// 40px round nav buttons, disabled at range bounds: no pointer, #dadce0 icon
// (docs/design/Gmail.dc.html toolbar ~lines 171-176).
function NavButton({ onClick, disabled, label, children }: { onClick: () => void; disabled: boolean; label: string; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={label}
      aria-label={label}
      className="flex h-10 w-10 items-center justify-center rounded-full border-none bg-transparent enabled:hover:bg-[var(--hover)]"
      style={{ color: disabled ? 'var(--hairline-strong)' : 'var(--text-2)', cursor: disabled ? 'default' : 'pointer' }}
    >
      {children}
    </button>
  )
}

export function ListToolbar({
  allSelected,
  someSelected,
  hasSelection,
  onSelectAll,
  onRefresh,
  onBulkArchive,
  onBulkTrash,
  onBulkMarkRead,
  pagination,
  refreshing,
}: {
  allSelected: boolean
  someSelected: boolean
  hasSelection: boolean
  onSelectAll: () => void
  onRefresh: () => void
  onBulkArchive: () => void
  onBulkTrash: () => void
  onBulkMarkRead: () => void
  // Task 3c: page label + prev/next, offset pagination over the store query.
  // Absent for unpaginated views (search, drafts, snoozed) — right side stays empty.
  pagination?: { label: string; hasPrev: boolean; hasNext: boolean; onPrev: () => void; onNext: () => void }
  // A Gmail fetch is running: the refresh icon becomes a spinner in place, so
  // pressing refresh visibly does something even when no new mail arrives. The
  // button stays clickable — a second press is harmless.
  refreshing?: boolean
}) {
  const t = useT()
  // The "–" partial mark needs a visible color on the white box; only the fully
  // selected state paints the accent background with a white check.
  const boxBorder = allSelected ? 'var(--accent)' : 'var(--text-2)'
  const boxBg = allSelected ? 'var(--accent)' : 'var(--surface)'
  const markColor = allSelected ? '#fff' : 'var(--accent)'
  const mark = allSelected ? <Check size={12} /> : someSelected ? <Dash size={12} /> : null

  return (
    <div
      className="flex flex-none items-center gap-0.5 border-b border-[var(--hairline)]"
      style={{ height: 48, padding: '0 12px' }}
    >
      <button type="button" onClick={onSelectAll} className={ROUND_BTN} title={t('toolbar.select')} aria-label={t('toolbar.selectAll')}>
        <span
          className="flex items-center justify-center"
          style={{
            width: 18,
            height: 18,
            border: `2px solid ${boxBorder}`,
            borderRadius: 3,
            background: boxBg,
            color: markColor,
            fontSize: 12,
            lineHeight: 1,
          }}
        >
          {mark}
        </span>
      </button>
      <button
        type="button"
        onClick={onRefresh}
        className={ROUND_BTN}
        title={refreshing ? t('loading.refreshing') : t('toolbar.refresh')}
        aria-label={refreshing ? t('loading.refreshing') : t('toolbar.refresh')}
        aria-busy={refreshing || undefined}
      >
        {refreshing ? <Spinner size={20} /> : <Refresh />}
      </button>
      {hasSelection && (
        <div className="flex items-center gap-0.5" style={{ paddingLeft: 6 }}>
          <button type="button" onClick={onBulkArchive} className={ROUND_BTN} title={t('toolbar.archive')} aria-label={t('toolbar.archiveSelected')}>
            <Archive />
          </button>
          <button type="button" onClick={onBulkTrash} className={ROUND_BTN} title={t('toolbar.delete')} aria-label={t('toolbar.deleteSelected')}>
            <Trash />
          </button>
          <button type="button" onClick={onBulkMarkRead} className={ROUND_BTN} title={t('toolbar.markRead')} aria-label={t('toolbar.markSelectedRead')}>
            <MarkRead />
          </button>
        </div>
      )}
      {pagination ? (
        <>
          <span className="ml-auto" style={{ fontSize: 13, color: 'var(--text-2)' }}>
            {pagination.label}
          </span>
          <NavButton onClick={pagination.onPrev} disabled={!pagination.hasPrev} label={t('toolbar.newer')}>
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="15 18 9 12 15 6" />
            </svg>
          </NavButton>
          <NavButton onClick={pagination.onNext} disabled={!pagination.hasNext} label={t('toolbar.older')}>
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <polyline points="9 18 15 12 9 6" />
            </svg>
          </NavButton>
        </>
      ) : (
        <span className="ml-auto" />
      )}
    </div>
  )
}
