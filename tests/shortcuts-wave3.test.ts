// Tests: Wave 3 shortcuts — Move-to and Print action bindings.

import { expect, test } from 'vitest'
import {
  routeShortcut,
  type ShortcutAction,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

// If Wave 2 added fields to ShortcutUiState, extend these fixtures with those
// fields' neutral values — typecheck points at exactly this spot.
const base: ShortcutUiState = {
  hasOpenThread: false,
  canArchive: false,
  hasSearchQuery: false,
  composerOpen: false,
  overlayOpen: false,
  inSettings: false,
  hasSelection: false,
  canUndo: false,
}
const open: ShortcutUiState = { ...base, hasOpenThread: true, canArchive: true }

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
    uiState: partial.uiState ?? base,
  }
}
function route(partial: Partial<ShortcutInput> & { key: string }): ShortcutAction | null {
  return routeShortcut(input(partial), null).action
}

// --- gmail scheme ---

test('! reports spam on the open thread (produced character, shift ignored)', () => {
  expect(route({ key: '!', shiftKey: true, uiState: open })).toBe('reportSpam')
  expect(route({ key: '!', shiftKey: true })).toBeNull()
  expect(route({ key: '1', shiftKey: true, uiState: open })).toBeNull() // '1' is not '!'
})

test('m mutes the open thread', () => {
  expect(route({ key: 'm', uiState: open })).toBe('mute')
  expect(route({ key: 'm' })).toBeNull()
})

test('+ and = mark important; - marks not important', () => {
  expect(route({ key: '+', shiftKey: true, uiState: open })).toBe('markImportant')
  expect(route({ key: '=', uiState: open })).toBe('markImportant')
  expect(route({ key: '-', uiState: open })).toBe('markNotImportant')
  for (const key of ['+', '=', '-']) expect(route({ key })).toBeNull()
})

test('v opens the move-to menu', () => {
  expect(route({ key: 'v', uiState: open })).toBe('moveTo')
  expect(route({ key: 'v' })).toBeNull()
})

test('gmail scheme has no delete-forever, print or sync-now keys', () => {
  expect(route({ key: 'Delete', shiftKey: true, uiState: open })).toBeNull()
  expect(route({ key: 'F9' })).toBeNull()
  // Ctrl+P is a chord — the gmail scheme rejects it without claiming it.
  expect(routeShortcut(input({ key: 'p', ctrlKey: true, uiState: open }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- outlook scheme ---

test('Shift+Delete asks to delete forever; plain Delete still trashes', () => {
  expect(route({ key: 'Delete', shiftKey: true, scheme: 'outlook', uiState: open })).toBe('deleteForever')
  expect(route({ key: 'Delete', shiftKey: false, scheme: 'outlook', uiState: open })).toBe('trash')
  expect(route({ key: 'Delete', shiftKey: true, scheme: 'outlook' })).toBeNull()
})

test('Ctrl+Shift+V opens move-to (Ctrl+Shift+letter produces the uppercase character)', () => {
  expect(route({ key: 'V', ctrlKey: true, shiftKey: true, scheme: 'outlook', uiState: open })).toBe('moveTo')
  expect(route({ key: 'V', metaKey: true, shiftKey: true, scheme: 'outlook', uiState: open })).toBe('moveTo')
  // Ctrl+V alone stays an unlisted chord: unclaimed fall-through (paste).
  expect(routeShortcut(input({ key: 'v', ctrlKey: true, scheme: 'outlook', uiState: open }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('Ctrl+P prints the open thread and claims the chord', () => {
  const r = routeShortcut(input({ key: 'p', ctrlKey: true, scheme: 'outlook', uiState: open }), null)
  expect(r.action).toBe('print')
  expect(r.preventDefault).toBe(true)
  expect(route({ key: 'p', ctrlKey: true, scheme: 'outlook' })).toBeNull()
})

test('F9 syncs now, with or without an open thread', () => {
  expect(route({ key: 'F9', scheme: 'outlook' })).toBe('syncNow')
  expect(route({ key: 'F9', scheme: 'outlook', uiState: open })).toBe('syncNow')
})

test('gmail single keys for spam/mute/important/move do nothing in the outlook scheme', () => {
  for (const key of ['!', 'm', '+', '=', '-', 'v']) {
    expect(route({ key, scheme: 'outlook', uiState: open })).toBeNull()
  }
})

test('wave-3 keys obey the suppression rules', () => {
  expect(route({ key: 'm', inInput: true, uiState: open })).toBeNull()
  expect(route({ key: '!', shiftKey: true, uiState: { ...open, composerOpen: true } })).toBeNull()
  expect(route({ key: 'v', uiState: { ...open, overlayOpen: true } })).toBeNull()
  expect(route({ key: 'F9', scheme: 'outlook', shortcutsEnabled: false })).toBeNull()
})
