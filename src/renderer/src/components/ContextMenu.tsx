/**
 * Generic reusable right-click context menu. `useContextMenu()` gives callers
 * an `open(event, items)` opener and the menu's rendered node; the menu itself
 * supports actions, checkable items, separators, headers, and one level of
 * submenu, with viewport-aware flip positioning and arrow-key navigation.
 */

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Check, ChevronDown } from './icons'
import { flipMenuPosition, menuNav, type MenuEntry } from '../lib/contextMenu'

interface OpenState {
  x: number
  y: number
  items: MenuEntry[]
}

export function useContextMenu(): {
  open: (e: { clientX: number; clientY: number; preventDefault: () => void }, items: MenuEntry[]) => void
  menu: ReactNode
} {
  const [state, setState] = useState<OpenState | null>(null)
  const open = useCallback(
    (e: { clientX: number; clientY: number; preventDefault: () => void }, items: MenuEntry[]) => {
      e.preventDefault()
      setState({ x: e.clientX, y: e.clientY, items })
    },
    [],
  )
  const menu = state ? <ContextMenu {...state} onClose={() => setState(null)} /> : null
  return { open, menu }
}

function ContextMenu({ x, y, items, onClose }: OpenState & { onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: x, top: y })
  const [active, setActive] = useState(-1)
  const [openSub, setOpenSub] = useState<number | null>(null)

  // Measure after mount, then clamp/flip into the viewport.
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const r = el.getBoundingClientRect()
    setPos(flipMenuPosition(x, y, r.width, r.height, window.innerWidth, window.innerHeight))
  }, [x, y])

  useEffect(() => {
    const onOutside = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose()
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        // Capture phase + stopPropagation: while open, the menu owns Escape so
        // App's bubble-phase shortcut router never also closes an open thread.
        e.stopPropagation()
        onClose()
        return
      }
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End') {
        e.preventDefault()
        setActive((a) => menuNav(items, a, e.key as 'ArrowDown'))
      }
    }
    // Defer attaching the pointer-dismissal listeners until after the current
    // event finishes. React attaches onContextMenu on the root container (below
    // `document`); the opening right-click keeps bubbling up to `document`, so a
    // `contextmenu`/`mousedown` listener added synchronously here would catch the
    // very event that opened the menu and close it instantly. A rAF defers the
    // attach past that event. Escape (keydown) has no such race and attaches now.
    let attached = false
    const attach = () => {
      attached = true
      document.addEventListener('mousedown', onOutside)
      document.addEventListener('contextmenu', onOutside)
    }
    const raf = requestAnimationFrame(attach)
    document.addEventListener('keydown', onKey, { capture: true })
    return () => {
      cancelAnimationFrame(raf)
      if (attached) {
        document.removeEventListener('mousedown', onOutside)
        document.removeEventListener('contextmenu', onOutside)
      }
      document.removeEventListener('keydown', onKey, { capture: true })
    }
  }, [items, onClose])

  const runAndClose = (fn: () => void) => {
    fn()
    onClose()
  }

  return (
    <div className="fixed inset-0 z-50" onContextMenu={(e) => e.preventDefault()}>
      <div
        ref={ref}
        className="menu-in absolute min-w-[220px] overflow-visible rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-1.5 text-[13px] shadow-lg"
        style={{ left: pos.left, top: pos.top }}
        role="menu"
      >
        {items.map((it, i) => {
          if (it.kind === 'separator') return <div key={`sep-${i}`} className="my-1 h-px bg-[var(--hairline)]" />
          if (it.kind === 'header')
            return (
              <div
                key={it.id}
                className="px-4 pt-2 pb-0.5 text-[11px] font-medium tracking-wide text-[var(--text-2)] uppercase"
              >
                {it.label}
              </div>
            )
          const disabled = 'disabled' in it && it.disabled
          const rowClass = `flex w-full items-center gap-3 px-4 py-1.5 text-left ${
            disabled ? 'opacity-40' : 'hover:bg-[var(--surface-raised)]'
          } ${active === i ? 'bg-[var(--surface-raised)]' : ''} ${
            it.kind === 'action' && it.danger ? 'text-[#d93025]' : 'text-[var(--text-1)]'
          }`

          if (it.kind === 'submenu')
            return (
              <div
                key={it.id}
                className="relative"
                onMouseEnter={() => setOpenSub(i)}
                onMouseLeave={() => setOpenSub(null)}
              >
                <button type="button" disabled={disabled} className={rowClass}>
                  <span className="flex w-4 shrink-0 justify-center">{it.icon}</span>
                  <span className="flex-1">{it.label}</span>
                  <ChevronDown size={14} className="-rotate-90 text-[var(--text-2)]" />
                </button>
                {openSub === i && !disabled && (
                  <div className="menu-in absolute top-0 left-full min-w-[200px] overflow-hidden rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-1.5 shadow-lg">
                    {it.items.map((sub, si) => {
                      if (sub.kind === 'separator') return <div key={`ssep-${si}`} className="my-1 h-px bg-[var(--hairline)]" />
                      if (sub.kind === 'submenu') return null
                      const sd = 'disabled' in sub && sub.disabled
                      return (
                        <button
                          key={sub.id}
                          type="button"
                          disabled={sd}
                          onClick={() => runAndClose(sub.onSelect)}
                          className={`flex w-full items-center gap-2 px-4 py-1.5 text-left ${
                            sd ? 'opacity-40' : 'hover:bg-[var(--surface-raised)]'
                          } text-[var(--text-1)]`}
                        >
                          <span className="flex w-4 shrink-0 justify-center">
                            {sub.kind === 'check' && sub.swatch ? (
                              <span
                                className="h-3.5 w-3.5 rounded-sm border border-[var(--hairline-strong)]"
                                style={{ background: sub.swatch }}
                              />
                            ) : sub.kind === 'check' && sub.checked ? (
                              <Check size={14} />
                            ) : sub.kind === 'action' ? (
                              sub.icon
                            ) : null}
                          </span>
                          <span className="flex-1">{sub.label}</span>
                          {sub.kind === 'check' && sub.swatch && sub.checked ? (
                            <Check size={14} className="text-[var(--text-2)]" />
                          ) : null}
                        </button>
                      )
                    })}
                  </div>
                )}
              </div>
            )

          return (
            <button
              key={it.id}
              type="button"
              disabled={disabled}
              onMouseEnter={() => setActive(i)}
              onClick={() => !disabled && runAndClose(it.onSelect)}
              className={rowClass}
            >
              <span className="flex w-4 shrink-0 justify-center">
                {it.kind === 'check' && it.checked ? <Check size={14} /> : it.kind === 'action' ? it.icon : null}
              </span>
              <span className="flex-1">{it.label}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}
