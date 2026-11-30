// Tests: Shortcut rebinding — applying overrides to base binding tables.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import {
  applyOverrides,
  bindingsForScheme,
  routeShortcut,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'
import type { SchemeOverrides } from '../src/shared/shortcuts'

const ui: ShortcutUiState = {
  hasOpenThread: true,
  canArchive: true,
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
    now: partial.now ?? 1000,
    uiState: partial.uiState ?? ui,
    overrides: partial.overrides,
  }
}

test('empty overrides leave the table byte-for-byte identical', () => {
  const base = bindingsForScheme('gmail')
  expect(applyOverrides(base, {})).toEqual(base)
})

test('a rebind replaces an action’s keys at its first default position', () => {
  const base = bindingsForScheme('gmail')
  const out = applyOverrides(base, { archive: { keys: { key: 'y' } } })
  // same length (archive had exactly one default binding), same order
  expect(out.length).toBe(base.length)
  const archiveRows = out.filter((b) => b.action === 'archive')
  expect(archiveRows).toHaveLength(1)
  expect(archiveRows[0].keys).toEqual({ key: 'y' })
  // descKey/group/when carried from the original binding
  expect(archiveRows[0].descKey).toBe('shortcuts.action.archive')
  expect(archiveRows[0].group).toBe('actions')
})

test('a null override disables the action — all its bindings vanish', () => {
  const base = bindingsForScheme('gmail')
  const out = applyOverrides(base, { openCheatSheet: { keys: null } })
  expect(out.some((b) => b.action === 'openCheatSheet')).toBe(false)
  // openCheatSheet had TWO default bindings (? and F1); both are gone.
  expect(base.filter((b) => b.action === 'openCheatSheet').length).toBeGreaterThan(1)
})

test('rebinding a multi-binding action collapses it to one row', () => {
  const base = bindingsForScheme('gmail')
  const out = applyOverrides(base, { openCheatSheet: { keys: { key: 'h' } } })
  const rows = out.filter((b) => b.action === 'openCheatSheet')
  expect(rows).toHaveLength(1)
  expect(rows[0].keys).toEqual({ key: 'h' })
})

test('an override for an action absent from the scheme is ignored', () => {
  const base = bindingsForScheme('outlook') // outlook has no 'mute' binding
  const out = applyOverrides(base, { mute: { keys: { key: 'x' } } })
  expect(out).toEqual(base)
})

test('routeShortcut routes a rebound key and no longer routes the old one', () => {
  const overrides: SchemeOverrides = { archive: { keys: { key: 'y' } } }
  expect(routeShortcut(input({ key: 'y', overrides }), null).action).toBe('archive')
  // 'e' (the default archive key) no longer routes to archive
  expect(routeShortcut(input({ key: 'e', overrides }), null).action).toBeNull()
})

test('routeShortcut does not route a disabled action', () => {
  const overrides: SchemeOverrides = { archive: { keys: null } }
  expect(routeShortcut(input({ key: 'e', overrides }), null).action).toBeNull()
})

test('a stolen key routes to the new owner only', () => {
  // give 'reply' the archive key 'e', and disable archive (the steal)
  const overrides: SchemeOverrides = { reply: { keys: { key: 'e' } }, archive: { keys: null } }
  expect(routeShortcut(input({ key: 'e', overrides }), null).action).toBe('reply')
})

void t // (imported for parity with sibling test files; unused here)
