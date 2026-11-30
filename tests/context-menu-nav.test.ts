// Tests: Context menu keyboard navigation — arrow keys, wrapping, home/end selection.

import { describe, it, expect } from 'vitest'
import { menuNav, selectableIndices, type MenuItem } from '../src/renderer/src/lib/contextMenu'

const items: MenuItem[] = [
  { kind: 'action', id: 'a', label: 'A', onSelect: () => {} },
  { kind: 'separator' },
  { kind: 'action', id: 'b', label: 'B', onSelect: () => {} },
  { kind: 'submenu', id: 'c', label: 'C', items: [] },
]

describe('menu keyboard navigation', () => {
  it('lists only selectable indices (skips separators)', () => {
    expect(selectableIndices(items)).toEqual([0, 2, 3])
  })
  it('ArrowDown moves to the next selectable item, skipping separators', () => {
    expect(menuNav(items, 0, 'ArrowDown')).toBe(2)
  })
  it('ArrowDown wraps from the last selectable to the first', () => {
    expect(menuNav(items, 3, 'ArrowDown')).toBe(0)
  })
  it('ArrowUp wraps from the first selectable to the last', () => {
    expect(menuNav(items, 0, 'ArrowUp')).toBe(3)
  })
  it('Home/End jump to first/last selectable', () => {
    expect(menuNav(items, 2, 'Home')).toBe(0)
    expect(menuNav(items, 0, 'End')).toBe(3)
  })
  it('from no active selection (-1) ArrowDown selects the first', () => {
    expect(menuNav(items, -1, 'ArrowDown')).toBe(0)
  })
})
