/**
 * 68px full-height leftmost app rail: hamburger button that collapses/expands
 * the mail sidebar, plus the Mail/Calendar/Chat/Meet pane switcher icons.
 * Purely presentational — active pane and sidebar-collapsed state are owned
 * by App and passed in as props.
 */

import type { ReactNode } from 'react'
import type { Pane } from '../../../shared/types'
import { RAIL_WIDTH } from '../../../shared/types'
import { useT } from '../i18n'

const RAIL_BG = 'var(--bg)'
const TEXT_2 = 'var(--text-2)'
const TEXT_1 = 'var(--text-1)'

function MailIcon(): ReactNode {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <rect x="2" y="4" width="20" height="16" rx="2" />
      <path d="M3 6l9 7 9-7" />
    </svg>
  )
}

function ChatIcon(): ReactNode {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9l-4 4v-4H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z" />
    </svg>
  )
}

function MeetIcon(): ReactNode {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <rect x="2" y="6" width="14" height="12" rx="2" />
      <path d="M16 10l6-3v10l-6-3z" />
    </svg>
  )
}

function CalendarIcon(): ReactNode {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <rect x="3" y="5" width="18" height="16" rx="2" />
      <path d="M3 9h18M8 3v4M16 3v4" />
    </svg>
  )
}

const PANES: { id: Pane; labelKey: string; icon: () => ReactNode }[] = [
  { id: 'mail', labelKey: 'rail.mail', icon: MailIcon },
  { id: 'calendar', labelKey: 'rail.calendar', icon: CalendarIcon },
  { id: 'chat', labelKey: 'rail.chat', icon: ChatIcon },
  { id: 'meet', labelKey: 'rail.meet', icon: MeetIcon },
]

/**
 * 68px full-height app rail: hamburger (collapses/expands the existing
 * label sidebar, only while the mail pane is active) + Mail/Chat/Meet pane
 * switcher. Dumb component — all state (pane, sidebarCollapsed) lives in App.
 */
export function Rail({
  pane,
  sidebarCollapsed,
  onSelectPane,
  onToggleSidebar,
}: {
  pane: Pane
  sidebarCollapsed: boolean
  onSelectPane: (pane: Pane) => void
  onToggleSidebar: () => void
}) {
  const t = useT()
  const hamburgerDisabled = pane !== 'mail'

  return (
    <div
      className="flex shrink-0 flex-col items-center pt-2"
      style={{ width: RAIL_WIDTH, background: RAIL_BG }}
    >
      <button
        type="button"
        title={hamburgerDisabled ? undefined : sidebarCollapsed ? t('rail.expandSidebar') : t('rail.collapseSidebar')}
        aria-disabled={hamburgerDisabled}
        onClick={() => {
          if (!hamburgerDisabled) onToggleSidebar()
        }}
        className={`mb-2 flex size-12 shrink-0 items-center justify-center rounded-full ${
          hamburgerDisabled ? 'pointer-events-none opacity-50' : 'hover:bg-[var(--hover)]'
        }`}
        style={{ color: TEXT_2 }}
      >
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
          <line x1="3" y1="6" x2="21" y2="6" />
          <line x1="3" y1="12" x2="21" y2="12" />
          <line x1="3" y1="18" x2="21" y2="18" />
        </svg>
      </button>

      {PANES.map(({ id, labelKey, icon: Icon }) => {
        const active = id === pane
        const label = t(labelKey)
        return (
          <button
            key={id}
            type="button"
            onClick={() => onSelectPane(id)}
            className="mt-1 flex w-14 shrink-0 flex-col items-center gap-0.5 py-1"
          >
            <span
              className="rail-pill flex h-8 w-14 items-center justify-center rounded-full"
              style={{ background: active ? 'var(--accent-soft)' : 'transparent', color: TEXT_2 }}
            >
              <Icon />
            </span>
            <span className="text-[11px]" style={{ color: active ? TEXT_1 : TEXT_2, fontWeight: active ? 500 : 400 }}>
              {label}
            </span>
          </button>
        )
      })}
    </div>
  )
}
