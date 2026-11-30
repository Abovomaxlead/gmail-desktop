// Tests: Keyboard sequences — multi-key chords and timeout handling.

import { expect, test } from 'vitest'
import {
  routeWithBindings,
  SEQUENCE_TIMEOUT_MS,
  type Binding,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

const ui: ShortcutUiState = {
  hasOpenThread: false,
  canArchive: false,
  hasSearchQuery: false,
  composerOpen: false,
  overlayOpen: false,
  inSettings: false,
  hasSelection: false,
  canUndo: false,
}

function input(partial: Partial<ShortcutInput> & { key: string }): ShortcutInput {
  return {
    key: partial.key,
    shiftKey: partial.shiftKey ?? false,
    ctrlKey: partial.ctrlKey ?? false,
    metaKey: partial.metaKey ?? false,
    altKey: partial.altKey ?? false,
    inInput: partial.inInput ?? false,
    shortcutsEnabled: partial.shortcutsEnabled ?? true,
    scheme: partial.scheme ?? 'gmail',
    platform: partial.platform ?? 'linux',
    now: partial.now ?? 1_000,
    uiState: partial.uiState ?? ui,
  }
}

// Synthetic table: Wave 1 ships no real sequences, but the engine must handle
// them (spec: sequences section). 'g then i' → compose; lone 'x' → focusSearch.
const table: Binding[] = [
  { keys: [{ key: 'g' }, { key: 'i' }], action: 'compose', descKey: 'test.seq.gi', group: 'navigation' },
  { keys: { key: 'x' }, action: 'focusSearch', descKey: 'test.single.x', group: 'actions' },
]

test('a tuple prefix starts a pending sequence and claims the key', () => {
  const r = routeWithBindings(table, input({ key: 'g', now: 1_000 }), null)
  expect(r).toEqual({ action: null, pending: { prefix: { key: 'g' }, at: 1_000 }, preventDefault: true })
})

test('the second key completes the sequence within the timeout', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  const r = routeWithBindings(table, input({ key: 'i', now: 1_800 }), pending)
  expect(r).toEqual({ action: 'compose', pending: null, preventDefault: true })
})

test('completion still works exactly at the timeout boundary (<= 1500 ms)', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  const r = routeWithBindings(table, input({ key: 'i', now: 1_000 + SEQUENCE_TIMEOUT_MS }), pending)
  expect(r.action).toBe('compose')
})

test('an expired prefix is ignored — the key routes fresh and pending clears', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  const r = routeWithBindings(table, input({ key: 'i', now: 1_000 + SEQUENCE_TIMEOUT_MS + 1 }), pending)
  expect(r).toEqual({ action: null, pending: null, preventDefault: false })
})

test('a non-matching second key cancels the prefix and re-routes as a fresh keystroke', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  const r = routeWithBindings(table, input({ key: 'x', now: 1_200 }), pending)
  expect(r).toEqual({ action: 'focusSearch', pending: null, preventDefault: true })
})

test('the prefix key itself never fires an action on its own', () => {
  const r = routeWithBindings(table, input({ key: 'g', now: 1_000 }), null)
  expect(r.action).toBeNull()
})

test('a lone modifier keydown neither routes nor cancels a live prefix', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  const r = routeWithBindings(table, input({ key: 'Shift', shiftKey: true, now: 1_100 }), pending)
  expect(r).toEqual({ action: null, pending, preventDefault: false })
})

test('suppressed contexts drop the pending prefix', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  expect(routeWithBindings(table, input({ key: 'i', now: 1_100, inInput: true }), pending)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
  expect(
    routeWithBindings(table, input({ key: 'i', now: 1_100, uiState: { ...ui, composerOpen: true } }), pending),
  ).toEqual({ action: null, pending: null, preventDefault: false })
  expect(routeWithBindings(table, input({ key: 'i', now: 1_100, shortcutsEnabled: false }), pending)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('overlayOpen suppresses a sequence-completing key and drops the pending prefix', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  expect(
    routeWithBindings(table, input({ key: 'i', now: 1_100, uiState: { ...ui, overlayOpen: true } }), pending),
  ).toEqual({ action: null, pending: null, preventDefault: false })
})

test('a chord while a prefix is pending cancels it (gmail chord policy)', () => {
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  const r = routeWithBindings(table, input({ key: 'i', ctrlKey: true, now: 1_100 }), pending)
  expect(r).toEqual({ action: null, pending: null, preventDefault: false })
})

test('when guards apply to sequence completions', () => {
  const guarded: Binding[] = [
    {
      keys: [{ key: 'g' }, { key: 'i' }],
      action: 'archive',
      when: (u) => u.hasOpenThread,
      descKey: 'test.seq.guard',
      group: 'actions',
    },
  ]
  const pending = { prefix: { key: 'g' }, at: 1_000 }
  expect(routeWithBindings(guarded, input({ key: 'i', now: 1_100 }), pending).action).toBeNull()
  expect(
    routeWithBindings(guarded, input({ key: 'i', now: 1_100, uiState: { ...ui, hasOpenThread: true } }), pending)
      .action,
  ).toBe('archive')
})

test('a non-matching second key starts a new sequence if that key itself is a prefix', () => {
  // Extended table: g→i sequence, v→w sequence, lone x binding
  const extended: Binding[] = [
    { keys: [{ key: 'g' }, { key: 'i' }], action: 'compose', descKey: 'test.seq.gi', group: 'navigation' },
    { keys: [{ key: 'v' }, { key: 'w' }], action: 'archive', descKey: 'test.seq.vw', group: 'actions' },
    { keys: { key: 'x' }, action: 'focusSearch', descKey: 'test.single.x', group: 'actions' },
  ]
  // Step 1: Press 'g' → starts g sequence
  const step1 = routeWithBindings(extended, input({ key: 'g', now: 1_000 }), null)
  expect(step1).toEqual({ action: null, pending: { prefix: { key: 'g' }, at: 1_000 }, preventDefault: true })
  // Step 2: Press 'v' while g is pending → cancels g, starts v sequence
  const step2 = routeWithBindings(extended, input({ key: 'v', now: 1_200 }), step1.pending)
  expect(step2).toEqual({ action: null, pending: { prefix: { key: 'v' }, at: 1_200 }, preventDefault: true })
  // Step 3: Press 'w' while v is pending → completes v-w sequence, fires action
  const step3 = routeWithBindings(extended, input({ key: 'w', now: 1_400 }), step2.pending)
  expect(step3).toEqual({ action: 'archive', pending: null, preventDefault: true })
})
