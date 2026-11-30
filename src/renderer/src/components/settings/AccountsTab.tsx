/**
 * Accounts tab of Settings: lists connected accounts as rows with an avatar
 * color picker, a remove button, and drag-to-reorder (grip handle, mouse or
 * ArrowUp/ArrowDown) to change account order.
 */

import { useRef, useState, type ReactNode } from 'react'
import type { AccountRow } from '../../../../shared/types'
import { useT } from '../../i18n'
import { AccountAvatar, ACCOUNT_SWATCHES, nameFromEmail } from './primitives'

// Accounts tab: per-account rows (avatar color, remove) with
// drag-to-reorder. Reordering is initiated from the grip handle only, so it
// never conflicts with the row's other controls. Keyboard users can reorder
// with ArrowUp / ArrowDown while the handle is focused.

function arrayMove<T>(items: T[], from: number, to: number): T[] {
  const next = items.slice()
  const [moved] = next.splice(from, 1)
  next.splice(to, 0, moved)
  return next
}

function AccountSettingsRow({
  account,
  index,
  count,
  isDragging,
  dropEdge,
  onSetColor,
  onRemove,
  onDragStartRow,
  onDragEnterRow,
  onDragEndRow,
  onDropRow,
  onMove,
}: {
  account: AccountRow
  index: number
  count: number
  isDragging: boolean
  dropEdge: 'top' | 'bottom' | null
  onSetColor: (color: string | null) => void
  onRemove: () => void
  onDragStartRow: () => void
  onDragEnterRow: () => void
  onDragEndRow: () => void
  onDropRow: () => void
  onMove: (to: number) => void
}): ReactNode {
  const t = useT()
  const rowRef = useRef<HTMLDivElement>(null)

  return (
    <div
      ref={rowRef}
      onDragOver={(e) => {
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
      }}
      onDragEnter={onDragEnterRow}
      onDrop={(e) => {
        e.preventDefault()
        onDropRow()
      }}
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: 16,
        padding: '16px 0',
        borderTop: dropEdge === 'top' ? '2px solid var(--text-1)' : '1px solid var(--hairline-strong)',
        borderBottom: dropEdge === 'bottom' ? '2px solid var(--text-1)' : '2px solid transparent',
        opacity: isDragging ? 0.4 : 1,
      }}
    >
      <button
        type="button"
        draggable
        title={t('accounts.reorder')}
        aria-label={t('accounts.reorderFor', { email: account.email })}
        onDragStart={(e) => {
          e.dataTransfer.effectAllowed = 'move'
          if (rowRef.current) {
            e.dataTransfer.setDragImage(rowRef.current, 0, rowRef.current.offsetHeight / 2)
          }
          onDragStartRow()
        }}
        onDragEnd={onDragEndRow}
        onKeyDown={(e) => {
          if (e.key === 'ArrowUp' && index > 0) {
            e.preventDefault()
            onMove(index - 1)
          } else if (e.key === 'ArrowDown' && index < count - 1) {
            e.preventDefault()
            onMove(index + 1)
          }
        }}
        style={{
          flex: 'none',
          border: 'none',
          background: 'none',
          cursor: 'grab',
          color: 'var(--text-2)',
          padding: 6,
          borderRadius: '50%',
          touchAction: 'none',
        }}
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <circle cx="9" cy="6" r="1.6" />
          <circle cx="15" cy="6" r="1.6" />
          <circle cx="9" cy="12" r="1.6" />
          <circle cx="15" cy="12" r="1.6" />
          <circle cx="9" cy="18" r="1.6" />
          <circle cx="15" cy="18" r="1.6" />
        </svg>
      </button>
      <AccountAvatar email={account.email} color={account.color} size={32} />
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{nameFromEmail(account.email)}</div>
        <div
          style={{
            fontSize: 13,
            color: 'var(--text-2)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {account.email}
        </div>
      </div>
      <div style={{ display: 'flex', gap: 8, flex: 'none' }}>
        {ACCOUNT_SWATCHES.map((swatch) => {
          const selected = account.color === swatch
          return (
            <button
              key={swatch}
              type="button"
              title={swatch}
              aria-label={t('accounts.setColor', { color: swatch })}
              aria-pressed={selected}
              onClick={() => onSetColor(selected ? null : swatch)}
              style={{
                width: 22,
                height: 22,
                borderRadius: '50%',
                cursor: 'pointer',
                background: swatch,
                border: 'none',
                padding: 0,
                boxShadow: selected ? '0 0 0 2px var(--surface), 0 0 0 4px var(--text-1)' : 'none',
              }}
            />
          )
        })}
      </div>
      <button
        type="button"
        title={t('accounts.remove')}
        aria-label={t('accounts.removeFor', { email: account.email })}
        onClick={() => {
          if (confirm(t('accounts.removeConfirm', { email: account.email }))) {
            onRemove()
          }
        }}
        style={{
          flex: 'none',
          border: 'none',
          background: 'none',
          cursor: 'pointer',
          color: 'var(--text-2)',
          padding: 6,
          borderRadius: '50%',
        }}
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <polyline points="3 6 5 6 21 6" />
          <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
          <path d="M10 11v6" />
          <path d="M14 11v6" />
          <path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
        </svg>
      </button>
    </div>
  )
}

export function AccountsTab({
  accounts,
  onSetAccountColor,
  onRemoveAccount,
  onReorderAccounts,
}: {
  accounts: AccountRow[]
  onSetAccountColor: (accountId: number, color: string | null) => void
  onRemoveAccount: (account: AccountRow) => void
  onReorderAccounts: (orderedIds: number[]) => void
}) {
  const [dragIndex, setDragIndex] = useState<number | null>(null)
  const [overIndex, setOverIndex] = useState<number | null>(null)

  const commit = (from: number, to: number) => {
    if (from === to) return
    onReorderAccounts(arrayMove(accounts, from, to).map((a) => a.id))
  }

  return (
    <>
      {accounts.map((a, i) => {
        let dropEdge: 'top' | 'bottom' | null = null
        if (dragIndex !== null && overIndex === i && dragIndex !== i) {
          dropEdge = dragIndex < i ? 'bottom' : 'top'
        }
        return (
          <AccountSettingsRow
            key={a.id}
            account={a}
            index={i}
            count={accounts.length}
            isDragging={dragIndex === i}
            dropEdge={dropEdge}
            onSetColor={(color) => onSetAccountColor(a.id, color)}
            onRemove={() => onRemoveAccount(a)}
            onDragStartRow={() => {
              setDragIndex(i)
              setOverIndex(i)
            }}
            onDragEnterRow={() => setOverIndex(i)}
            onDragEndRow={() => {
              setDragIndex(null)
              setOverIndex(null)
            }}
            onDropRow={() => {
              if (dragIndex !== null) commit(dragIndex, i)
              setDragIndex(null)
              setOverIndex(null)
            }}
            onMove={(to) => commit(i, to)}
          />
        )
      })}
    </>
  )
}