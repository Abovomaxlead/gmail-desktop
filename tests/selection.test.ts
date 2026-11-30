// Tests: Selection logic — toggle, range, and shift-click behavior.

import { expect, test } from 'vitest'
import { nextSelection, selectWhere } from '../src/renderer/src/lib/selection'

const ORDER = ['a', 'b', 'c', 'd', 'e']

function sel(...ids: string[]): Set<string> {
  return new Set(ids)
}

// --- toggle mode ---

test('toggle on: adds the target and moves the anchor to it', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: null, targetId: 'c', mode: 'toggle' })
  expect([...r.selected].sort()).toEqual(['c'])
  expect(r.anchorId).toBe('c')
})

test('toggle off: removes the target but still moves the anchor to it', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel('c'), anchorId: 'a', targetId: 'c', mode: 'toggle' })
  expect([...r.selected]).toEqual([])
  expect(r.anchorId).toBe('c')
})

test('toggle keeps other selections untouched', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel('a', 'e'), anchorId: 'a', targetId: 'c', mode: 'toggle' })
  expect([...r.selected].sort()).toEqual(['a', 'c', 'e'])
  expect(r.anchorId).toBe('c')
})

// --- range mode ---

test('range with anchor before target selects the inclusive forward range', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: 'b', targetId: 'd', mode: 'range' })
  expect([...r.selected].sort()).toEqual(['b', 'c', 'd'])
  expect(r.anchorId).toBe('b')
})

test('range with anchor after target selects the inclusive backward range', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: 'd', targetId: 'b', mode: 'range' })
  expect([...r.selected].sort()).toEqual(['b', 'c', 'd'])
  expect(r.anchorId).toBe('d')
})

test('range preserves out-of-range prior selections (additive)', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel('a'), anchorId: 'b', targetId: 'd', mode: 'range' })
  expect([...r.selected].sort()).toEqual(['a', 'b', 'c', 'd'])
  expect(r.anchorId).toBe('b')
})

test('range does not move the anchor (successive shift-clicks re-range from it)', () => {
  const first = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: 'b', targetId: 'd', mode: 'range' })
  expect(first.anchorId).toBe('b')
  const second = nextSelection({ orderedIds: ORDER, selected: first.selected, anchorId: first.anchorId, targetId: 'e', mode: 'range' })
  expect([...second.selected].sort()).toEqual(['b', 'c', 'd', 'e'])
  expect(second.anchorId).toBe('b')
})

test('range with no anchor behaves as toggle and sets the anchor to target', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: null, targetId: 'c', mode: 'range' })
  expect([...r.selected]).toEqual(['c'])
  expect(r.anchorId).toBe('c')
})

test('range whose anchor fell off the page falls back to toggle', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel('a'), anchorId: 'zzz', targetId: 'c', mode: 'range' })
  expect([...r.selected].sort()).toEqual(['a', 'c'])
  expect(r.anchorId).toBe('c')
})

test('applying the same range twice is idempotent', () => {
  const once = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: 'b', targetId: 'd', mode: 'range' })
  const twice = nextSelection({ orderedIds: ORDER, selected: once.selected, anchorId: once.anchorId, targetId: 'd', mode: 'range' })
  expect([...twice.selected].sort()).toEqual(['b', 'c', 'd'])
  expect(twice.anchorId).toBe('b')
})

test('range from an anchor to itself selects just that one', () => {
  const r = nextSelection({ orderedIds: ORDER, selected: sel(), anchorId: 'c', targetId: 'c', mode: 'range' })
  expect([...r.selected]).toEqual(['c'])
  expect(r.anchorId).toBe('c')
})

test('does not mutate the input selection set', () => {
  const input = sel('a')
  nextSelection({ orderedIds: ORDER, selected: input, anchorId: 'b', targetId: 'd', mode: 'range' })
  expect([...input]).toEqual(['a'])
})

// --- selectWhere: the star-select shortcuts (* then a/n/r/u; Ctrl+A) ---

const THREADS = [
  { id: 'a', unread: true },
  { id: 'b', unread: false },
  { id: 'c', unread: true },
]

test('selectWhere all selects the whole page; none clears it', () => {
  expect([...selectWhere(THREADS, 'all')].sort()).toEqual(['a', 'b', 'c'])
  expect(selectWhere(THREADS, 'none').size).toBe(0)
})

test('selectWhere read/unread split on the unread flag', () => {
  expect([...selectWhere(THREADS, 'read')]).toEqual(['b'])
  expect([...selectWhere(THREADS, 'unread')].sort()).toEqual(['a', 'c'])
})

test('selectWhere over an empty list is empty for every filter', () => {
  for (const f of ['all', 'none', 'read', 'unread'] as const) {
    expect(selectWhere([], f).size).toBe(0)
  }
})
