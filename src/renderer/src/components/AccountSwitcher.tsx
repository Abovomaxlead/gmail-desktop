/**
 * Top header bar: Gmail wordmark, the search bar slot (via `children`), a
 * settings gear button, and the account-avatar switcher menu. The menu lists
 * every account with unread count/connection state, lets the user switch,
 * add, mute, or reconnect an account, and doubles as a drop target for
 * cross-account thread/label transfer drags.
 */

import { useEffect, useRef, useState, type ReactNode } from 'react'
import type { AccountRow } from '../../../shared/types'
// import { aggregateConnectionPill } from '../lib/connectionPill'
import { aggregateUnreadBadge, badgeText } from '../lib/unreadBadge'
import { useT } from '../i18n'
import { Bell, BellOff, Plus } from './icons'
import { Spinner } from './Spinner'
import { LABEL_TRANSFER_TYPE, parseLabelDrag, type LabelDragPayload } from '../lib/labelDrag'

function initialOf(email: string): string {
  return email.charAt(0).toUpperCase()
}

export const THREAD_TRANSFER_TYPE = 'application/x-gmail-thread'

/**
 * True when a drag's dataTransfer carries the thread-transfer payload type.
 * Used to reopen the account menu mid-drag (dragenter/dragover on the avatar
 * button) so the user can drop a dragged thread onto an account row without
 * ending the drag gesture first.
 */
export function shouldOpenMenuForDragTypes(types: ArrayLike<string>): boolean {
  const list = Array.from(types)
  return list.includes(THREAD_TRANSFER_TYPE) || list.includes(LABEL_TRANSFER_TYPE)
}

export function AccountSwitcher({
  accounts,
  selectedId,
  unreadCounts,
  busy,
  onSelect,
  onAdd,
  onReconnect,
  onToggleMute,
  onDropThread,
  onDropLabel,
  onOpenSettings,
  children,
}: {
  accounts: AccountRow[]
  selectedId: number | null
  unreadCounts: Record<number, number>
  busy: boolean
  onSelect: (id: number) => void
  onAdd: () => void
  // Targeted reconnect for one disconnected account (login_hint + verified),
  // as opposed to onAdd, which is the generic add-an-account flow.
  onReconnect: (accountId: number) => void
  onToggleMute: (a: AccountRow) => void
  onDropThread?: (targetAccountId: number, payload: { accountId: number; threadId: string }) => void
  onDropLabel?: (targetAccountId: number, payload: LabelDragPayload) => void
  onOpenSettings: () => void
  children?: ReactNode
}) {
  const [menuOpen, setMenuOpen] = useState(false)
  // True when the menu was opened by a thread drag (dragenter on the avatar)
  // rather than a click. Such a menu must close itself on document dragend if
  // the drop never landed on a row inside it.
  const [openedForDrag, setOpenedForDrag] = useState(false)
  const menuRef = useRef<HTMLDivElement>(null)
  const t = useT()
  const selectedAccount = accounts.find((a) => a.id === selectedId) ?? null
  // const pill = aggregateConnectionPill(accounts, t)
  const badgeTotal = aggregateUnreadBadge(accounts, unreadCounts)

  useEffect(() => {
    if (!menuOpen) return
    const onOutsideClick = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) setMenuOpen(false)
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      // Capture phase + stopPropagation: while this menu is open, it owns
      // Escape exclusively so App's bubble-phase shortcut router never sees
      // the keystroke and can't also close an open thread on the same press.
      e.stopPropagation()
      setMenuOpen(false)
    }
    // A native HTML5 drag starts with a mousedown on the dragged element but
    // never fires a click there, so listening on 'click' (not 'mousedown')
    // lets the menu survive an entire drag-and-drop gesture while still
    // closing on ordinary outside clicks.
    document.addEventListener('click', onOutsideClick)
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => {
      document.removeEventListener('click', onOutsideClick)
      document.removeEventListener('keydown', onKeyDown, { capture: true })
    }
  }, [menuOpen])

  // While the menu was opened by a drag, close it once the drag ends anywhere
  // (drop or cancel) unless a row inside already handled the drop and closed
  // it. Listener is scoped to the opened-for-drag window and torn down in
  // cleanup, so it can't leak.
  useEffect(() => {
    if (!menuOpen || !openedForDrag) return
    const onDragEnd = () => {
      setMenuOpen(false)
      setOpenedForDrag(false)
    }
    document.addEventListener('dragend', onDragEnd)
    return () => document.removeEventListener('dragend', onDragEnd)
  }, [menuOpen, openedForDrag])

  const openMenuForThreadDrag = (e: React.DragEvent) => {
    if (shouldOpenMenuForDragTypes(e.dataTransfer.types)) {
      setMenuOpen(true)
      setOpenedForDrag(true)
    }
  }

  const toggleMenu = () => {
    setMenuOpen((o) => !o)
    setOpenedForDrag(false)
  }

  const dropHandlers = (accountId: number) => ({
    onDragOver: (e: React.DragEvent) => e.preventDefault(),
    onDrop: (e: React.DragEvent) => {
      const labelData = e.dataTransfer.getData(LABEL_TRANSFER_TYPE)
      if (labelData) {
        const p = parseLabelDrag(labelData)
        if (p && p.accountId !== accountId && onDropLabel) onDropLabel(accountId, p)
        setMenuOpen(false)
        setOpenedForDrag(false)
        return
      }
      const data = e.dataTransfer.getData(THREAD_TRANSFER_TYPE)
      if (!data || !onDropThread) return
      const p = JSON.parse(data) as { accountId: number; threadId: string }
      if (p.accountId !== accountId) onDropThread(accountId, p)
      // Close after a drop on a menu row (successful or same-account no-op) so
      // the menu doesn't linger open over the list.
      setMenuOpen(false)
      setOpenedForDrag(false)
    },
  })

  return (
    <header className="flex h-16 shrink-0 items-center gap-4 bg-[var(--surface)] px-4 rounded-2xl">
      <div className="flex w-[216px] shrink-0 items-center gap-1.5">
        <span className="flex select-none items-center gap-2">
          <svg width="30" height="24" viewBox="0 0 24 20" fill="none">
            <rect x="1" y="2" width="22" height="16" rx="3" fill="#fff" stroke="#c5221f" strokeWidth="1.5" />
            <path d="M2 4l10 7 10-7" stroke="#ea4335" strokeWidth="1.8" fill="none" strokeLinecap="round" />
          </svg>
          <span className="text-[21px] text-[var(--text-2)] tracking-[-.5px]">Gmail</span>
        </span>
      </div>
      <div className="flex flex-1 justify-center">{children}</div>
      <div className="ml-auto flex shrink-0 items-center gap-1">
        {/* <button
          type="button"
          onClick={toggleMenu}
          className="mr-1.5 flex items-center gap-[7px] rounded-2xl border border-[var(--hairline-strong)] px-3 py-1.5 text-[13px]"
          style={{ color: pill.color }}
        >
          <span className="size-2 rounded-full" style={{ background: pill.color }} />
          {pill.label}
        </button> */}
        <button
          type="button"
          onClick={onOpenSettings}
          title={t('account.settings')}
          className="flex size-11 shrink-0 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]"
        >
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
          </svg>
        </button>
        <div className="relative ml-1.5" ref={menuRef}>
          <button
            type="button"
            onClick={toggleMenu}
            onDragEnter={openMenuForThreadDrag}
            onDragOver={openMenuForThreadDrag}
            className="flex size-8 cursor-pointer items-center justify-center rounded-full text-[15px] font-medium text-white"
            style={{ background: selectedAccount?.color ?? 'var(--accent)' }}
          >
            {selectedAccount ? initialOf(selectedAccount.email) : ''}
          </button>
          {badgeTotal > 0 && (
            <span
              aria-label={t('account.unread', { count: badgeTotal })}
              className="pointer-events-none absolute -top-1 -right-1 flex h-4 min-w-4 items-center justify-center rounded-full bg-[#d93025] px-1 text-[10px] font-medium text-white"
            >
              {badgeText(badgeTotal)}
            </span>
          )}
          {menuOpen && (
            <div className="menu-in absolute top-full right-0 z-20 mt-2 w-80 overflow-hidden rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] shadow-lg">
              {accounts.map((a) => (
                <div
                  key={a.id}
                  onClick={() => {
                    onSelect(a.id)
                    setMenuOpen(false)
                  }}
                  {...dropHandlers(a.id)}
                  className={`flex cursor-pointer items-center gap-3 border-b border-[var(--hairline)] px-4 py-2.5 hover:bg-[var(--surface-raised)] ${
                    a.id === selectedId ? 'bg-[var(--row-selected)]' : ''
                  }`}
                >
                  <span
                    className="flex size-7 shrink-0 items-center justify-center rounded-full text-xs font-medium text-white"
                    style={{ background: a.color ?? 'var(--accent)' }}
                  >
                    {initialOf(a.email)}
                  </span>
                  <span
                    className="size-1.5 shrink-0 rounded-full"
                    style={{ background: a.connectionState === 'reconnect_needed' ? '#b06000' : '#1e8e3e' }}
                    title={a.connectionState === 'reconnect_needed' ? t('account.needsReconnect') : t('account.connected')}
                  />
                  <span className="min-w-0 flex-1 truncate text-sm">{a.email}</span>
                  {(unreadCounts[a.id] ?? 0) > 0 && (
                    <span className="shrink-0 text-xs text-[var(--text-2)]">{unreadCounts[a.id]}</span>
                  )}
                  {a.connectionState === 'reconnect_needed' && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation()
                        onReconnect(a.id)
                      }}
                      className="shrink-0 rounded-full px-2 py-1 text-xs font-medium text-[#b06000] hover:bg-[var(--hover)]"
                    >
                      {t('common.reconnect')}
                    </button>
                  )}
                  {a.id === selectedId && (
                    <button
                      type="button"
                      title={t('account.notifications')}
                      onClick={(e) => {
                        e.stopPropagation()
                        onToggleMute(a)
                      }}
                      className="flex shrink-0 items-center rounded-full p-1.5 text-[var(--text-2)] hover:bg-[var(--hover)]"
                    >
                      {a.notificationsMuted ? <BellOff size={16} /> : <Bell size={16} />}
                    </button>
                  )}
                </div>
              ))}
              <button
                type="button"
                onClick={() => {
                  onAdd()
                  setMenuOpen(false)
                }}
                disabled={busy}
                className="flex w-full items-center gap-2 px-4 py-2.5 text-left text-sm hover:bg-[var(--surface-raised)] disabled:opacity-60"
              >
                {busy ? (
                  <>
                    <Spinner size={16} className="flex-none" /> {t('account.waitingConsent')}
                  </>
                ) : (
                  <>
                    <Plus size={16} className="flex-none text-[var(--text-2)]" /> {t('account.add')}
                  </>
                )}
              </button>
            </div>
          )}
        </div>
      </div>
    </header>
  )
}
