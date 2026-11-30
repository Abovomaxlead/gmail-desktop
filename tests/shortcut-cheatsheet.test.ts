// Tests: Shortcut display — key formatting and cheatsheet grouping.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { en } from '../src/renderer/src/i18n/en'
import {
  cheatSheetGroups,
  formatKeys,
  gmailBindings,
  GROUP_LABEL_KEYS,
  outlookBindings,
  type Binding,
} from '../src/renderer/src/lib/shortcuts'

// --- key formatting ---

test('formatKeys renders single letters uppercased and symbols verbatim', () => {
  expect(formatKeys({ key: 'c' }, 'windows', t)).toBe('C')
  expect(formatKeys({ key: '/' }, 'windows', t)).toBe('/')
  expect(formatKeys({ key: '#' }, 'windows', t)).toBe('#')
  expect(formatKeys({ key: '?' }, 'windows', t)).toBe('?')
})

test('formatKeys maps special key names to display labels', () => {
  expect(formatKeys({ key: 'Escape' }, 'linux', t)).toBe('Esc')
  expect(formatKeys({ key: 'ArrowUp' }, 'linux', t)).toBe('↑')
  expect(formatKeys({ key: 'ArrowDown' }, 'linux', t)).toBe('↓')
  expect(formatKeys({ key: 'Backspace' }, 'linux', t)).toBe('Backspace')
  expect(formatKeys({ key: 'F1' }, 'linux', t)).toBe('F1')
})

test('formatKeys renders CmdOrCtrl per platform', () => {
  expect(formatKeys({ key: 'n', ctrl: true }, 'windows', t)).toBe('Ctrl+N')
  expect(formatKeys({ key: 'n', ctrl: true }, 'linux', t)).toBe('Ctrl+N')
  expect(formatKeys({ key: 'n', ctrl: true }, 'mac', t)).toBe('⌘N')
})

test('formatKeys puts Shift before the command glyph on mac, after Ctrl elsewhere', () => {
  expect(formatKeys({ key: 'R', ctrl: true, shift: true }, 'mac', t)).toBe('Shift+⌘R')
  expect(formatKeys({ key: 'R', ctrl: true, shift: true }, 'windows', t)).toBe('Ctrl+Shift+R')
  expect(formatKeys({ key: 'R', ctrl: true, shift: true }, 'linux', t)).toBe('Ctrl+Shift+R')
  // Shift-only chords are unaffected on every platform.
  expect(formatKeys({ key: 'I', shift: true }, 'mac', t)).toBe('Shift+I')
})

test('formatKeys renders sequences with the localized connector', () => {
  expect(formatKeys([{ key: 'g' }, { key: 'i' }], 'linux', t)).toBe('G then I')
  expect(formatKeys([{ key: 'y', ctrl: true }, { key: 'i' }], 'windows', t)).toBe('Ctrl+Y then I')
})

// --- grouping ---

test('cheatSheetGroups groups in fixed order, skips empty groups, merges rows by descKey', () => {
  const table: Binding[] = [
    { keys: { key: 'Delete' }, action: 'trash', descKey: 'shortcuts.action.trash', group: 'actions' },
    { keys: { key: 'd', ctrl: true }, action: 'trash', descKey: 'shortcuts.action.trash', group: 'actions' },
    { keys: { key: 'c' }, action: 'compose', descKey: 'shortcuts.action.compose', group: 'compose' },
  ]
  const groups = cheatSheetGroups(table, 'windows', t)
  expect(groups.map((g) => g.group)).toEqual(['compose', 'actions'])
  expect(groups[0].labelKey).toBe('shortcuts.group.compose')
  expect(groups[1].rows).toEqual([{ descKey: 'shortcuts.action.trash', keys: 'Delete / Ctrl+D' }])
})

test('reserved chords are hidden from the cheat sheet on platforms that reserve them', () => {
  const linuxKeys = cheatSheetGroups(outlookBindings, 'linux', t).flatMap((g) => g.rows.map((r) => r.keys))
  expect(linuxKeys.some((k) => k.includes('Ctrl+Q'))).toBe(false)
  const windowsKeys = cheatSheetGroups(outlookBindings, 'windows', t).flatMap((g) => g.rows.map((r) => r.keys))
  expect(windowsKeys.some((k) => k.includes('Ctrl+Q'))).toBe(true)
})

test('cheatSheetGroups covers every binding of both real tables', () => {
  for (const table of [gmailBindings, outlookBindings]) {
    // 'windows' reserves no chord, so every distinct descKey must surface.
    const rowCount = cheatSheetGroups(table, 'windows', t)
      .flatMap((g) => g.rows)
      .length
    const distinctDescKeys = new Set(table.map((b) => b.descKey)).size
    expect(rowCount).toBe(distinctDescKeys)
  }
})

// --- i18n coverage: every descKey and group label exists in en
// --- (nl parity is type-enforced by nl: Record<keyof typeof en, string>) ---

test('every binding descKey of both schemes exists in en', () => {
  for (const b of [...gmailBindings, ...outlookBindings]) {
    expect(b.descKey in en, `missing en key: ${b.descKey}`).toBe(true)
  }
})

test('every group label key and the sheet chrome keys exist in en', () => {
  for (const key of Object.values(GROUP_LABEL_KEYS)) {
    expect(key in en, `missing en key: ${key}`).toBe(true)
  }
  expect('shortcuts.sheet.title' in en).toBe(true)
  expect('shortcuts.then' in en).toBe(true)
})
