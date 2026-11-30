/**
 * Generic, framework-agnostic context-menu data model and helpers.
 * Defines the MenuItem/MenuEntry shapes (action, checkbox, submenu, separator,
 * header) shared by every context-menu builder (labels, threads), plus pure
 * helpers for viewport-clamped positioning and keyboard navigation between
 * selectable rows. Rendering itself lives in the consuming React components.
 */

import type { ReactNode } from 'react'

export type MenuItem =
  | { kind: 'action'; id: string; label: string; icon?: ReactNode; disabled?: boolean; danger?: boolean; onSelect: () => void }
  | { kind: 'check'; id: string; label: string; checked: boolean; swatch?: string; disabled?: boolean; onSelect: () => void }
  | { kind: 'submenu'; id: string; label: string; icon?: ReactNode; disabled?: boolean; items: MenuItem[] }
  | { kind: 'separator' }

// A section header row that is rendered but never focusable/selectable.
// Modeled as a distinct helper so builders can group radio-style items
// ("In label list", "In message list") without a real menu action.
export type MenuEntry = MenuItem | { kind: 'header'; id: string; label: string }

/** Clamp a menu to the viewport: open at the cursor, flip when it would overflow. */
export function flipMenuPosition(
  cursorX: number,
  cursorY: number,
  menuW: number,
  menuH: number,
  viewW: number,
  viewH: number,
): { left: number; top: number } {
  let left = cursorX
  let top = cursorY
  if (left + menuW > viewW) left = cursorX - menuW
  if (top + menuH > viewH) top = cursorY - menuH
  if (left < 0) left = 0
  if (top < 0) top = 0
  return { left, top }
}

function isSelectable(item: MenuEntry): boolean {
  return item.kind === 'action' || item.kind === 'check' || item.kind === 'submenu'
}

export function selectableIndices(items: MenuEntry[]): number[] {
  const out: number[] = []
  items.forEach((it, i) => {
    if (isSelectable(it) && !('disabled' in it && it.disabled)) out.push(i)
  })
  return out
}

/** Move the active index across selectable rows, wrapping at both ends. */
export function menuNav(
  items: MenuEntry[],
  active: number,
  key: 'ArrowDown' | 'ArrowUp' | 'Home' | 'End',
): number {
  const sel = selectableIndices(items)
  if (sel.length === 0) return -1
  if (key === 'Home') return sel[0]
  if (key === 'End') return sel[sel.length - 1]
  const pos = sel.indexOf(active)
  if (key === 'ArrowDown') return pos === -1 || pos === sel.length - 1 ? sel[0] : sel[pos + 1]
  // ArrowUp
  return pos === -1 || pos === 0 ? sel[sel.length - 1] : sel[pos - 1]
}
