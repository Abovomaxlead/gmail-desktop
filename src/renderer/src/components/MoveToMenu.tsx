/**
 * Modal "Move to" quick-filter picker for relocating a thread to a folder or
 * label (Gmail/Outlook-style shortcut target). Filters the candidate target
 * list as the user types and supports arrow-key navigation plus Enter to pick.
 */

import { useEffect, useMemo, useRef, useState } from 'react'
import type { LabelRow, ThreadRow } from '../../../shared/types'
import { useT } from '../i18n'
import { filterTargets, moveToTargets, stepActiveIndex, type MoveTarget } from '../lib/moveTo'

// Modal "Move to" menu (wave 3: `v` / Ctrl+Shift+V). Same overlay pattern as
// ShortcutCheatSheet (fixed backdrop, click-outside closes) with LabelsMenu's
// capture-phase Escape + stopPropagation so App's bubble-phase router never
// sees the keystroke. The filter input holds focus, so the router is doubly
// inert while the menu is open (inInput + uiState.overlayOpen); ArrowUp/Down
// and Enter are handled right on the input.
export function MoveToMenu({
  thread,
  labels,
  onMove,
  onClose,
}: {
  thread: ThreadRow
  labels: LabelRow[]
  onMove: (target: MoveTarget) => void
  onClose: () => void
}) {
  const t = useT()
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)
  const all = useMemo(() => moveToTargets(thread, labels, t), [thread, labels, t])
  const shown = filterTargets(all, query)
  // Re-clamp after the filter shrinks under the cursor.
  const activeIndex = Math.min(active, Math.max(0, shown.length - 1))

  useEffect(() => {
    inputRef.current?.focus()
  }, [])

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  const pick = (target: MoveTarget) => {
    onMove(target)
    onClose()
  }

  return (
    <div className="fixed inset-0 z-30 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('moveTo.title')}
        onClick={(e) => e.stopPropagation()}
        className="w-[360px] rounded-2xl p-4"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <h2 style={{ fontSize: 14, fontWeight: 600, marginBottom: 8 }}>{t('moveTo.title')}</h2>
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value)
            setActive(0)
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') {
              e.preventDefault()
              setActive(stepActiveIndex(shown.length, activeIndex, 1))
            } else if (e.key === 'ArrowUp') {
              e.preventDefault()
              setActive(stepActiveIndex(shown.length, activeIndex, -1))
            } else if (e.key === 'Enter' && shown[activeIndex]) {
              e.preventDefault()
              pick(shown[activeIndex])
            }
          }}
          placeholder={t('moveTo.filterPlaceholder')}
          aria-label={t('moveTo.filterPlaceholder')}
          className="mb-2 w-full rounded-md border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1.5 text-[13px] text-[var(--text-1)]"
        />
        <div className="max-h-[320px] overflow-y-auto">
          {shown.length === 0 && (
            <div className="px-2 py-1.5 text-[13px] text-[var(--text-2)]">{t('moveTo.empty')}</div>
          )}
          {shown.map((target, i) => (
            <button
              key={target.id}
              type="button"
              onClick={() => pick(target)}
              className={`flex w-full items-center rounded-md px-2 py-1.5 text-left text-[13px] text-[var(--text-1)] hover:bg-[var(--hover)]${
                i === activeIndex ? ' bg-[var(--hover)]' : ''
              }`}
            >
              {target.name}
            </button>
          ))}
        </div>
      </div>
    </div>
  )
}
