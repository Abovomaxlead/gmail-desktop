// Tests: Shortcut policy — Outlook ctrl-chord approval and platform detection.

import { expect, test } from 'vitest'
import {
  detectPlatform,
  gmailBindings,
  outlookBindings,
  routeWithBindings,
  type KeyChord,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

// --- outlook ctrl-chord allowlist -------------------------------------------
// Deliberate overrides, straight from the spec (§chord policy + wave-2 table):
// compose, search, reply, reply all, forward, read/unread, delete, folder
// jump, undo, select conversation, select all, jump-to-inbox. Wave 3 adds
// move-to (Ctrl+Shift+V) and print (Ctrl+P). Any new ctrl-chord in
// outlookBindings must first be approved in the spec and then added here —
// this test is the tripwire.
const APPROVED_OUTLOOK_CTRL_KEYS = new Set(['n', 'e', 'r', 'R', 'f', 'q', 'u', 'd', 'y', 'z', ' ', 'a', 'I', 'V', 'p'])

test('every ctrl chord in outlookBindings is on the approved override list', () => {
  for (const b of outlookBindings) {
    for (const chord of Array.isArray(b.keys) ? b.keys : [b.keys]) {
      if (chord.ctrl) {
        expect(APPROVED_OUTLOOK_CTRL_KEYS.has(chord.key), `unapproved ctrl chord: Ctrl+${chord.key}`).toBe(true)
      }
    }
  }
})

test('gmailBindings never contain ctrl chords (the gmail scheme rejects them all)', () => {
  for (const b of gmailBindings) {
    for (const chord of Array.isArray(b.keys) ? b.keys : [b.keys]) {
      expect(chord.ctrl ?? false, `gmail table lists a ctrl chord: ${chord.key}`).toBe(false)
    }
  }
})

// --- detectPlatform windows default ------------------------------------------
// The reserved-chord guard skips Ctrl/Cmd+Q only OFF windows. Unknown
// navigator.platform strings therefore claim Ctrl+Q once Task 6 binds it to
// markRead — acceptable for genuinely unknown platforms, but linux and mac
// must keep matching exactly or the binding would shadow app quit.

test('detectPlatform defaults unknown platforms to windows, where Ctrl+Q is claimable', () => {
  expect(detectPlatform('FreeBSD amd64')).toBe('windows')
  expect(detectPlatform('')).toBe('windows')
  expect(detectPlatform('Linux armv8l')).toBe('linux')
  expect(detectPlatform('MacPPC')).toBe('mac')
})

// --- overlayOpen sweep --------------------------------------------------------
// Everything permissive EXCEPT the overlay: every `when` guard in either table
// (today's and wave 2's) is satisfiable, so a route can only be stopped by the
// overlayOpen gate itself. New bindings are covered automatically.
const overlayUi: ShortcutUiState = {
  hasOpenThread: true,
  canArchive: true,
  hasSearchQuery: true,
  composerOpen: false,
  overlayOpen: true,
  inSettings: false,
  hasSelection: true,
  canUndo: true,
}

function inputFor(chord: KeyChord, uiState: ShortcutUiState): ShortcutInput {
  return {
    key: chord.key,
    shiftKey: chord.shift ?? false,
    ctrlKey: chord.ctrl ?? false,
    metaKey: false,
    altKey: false,
    inInput: false,
    shortcutsEnabled: true,
    scheme: 'outlook',
    platform: 'windows',
    now: 1_000,
    uiState,
  }
}

test('overlayOpen suppresses every binding of both tables: singles, prefixes, completions', () => {
  for (const table of [gmailBindings, outlookBindings]) {
    for (const b of table) {
      const first = Array.isArray(b.keys) ? b.keys[0] : b.keys
      expect(routeWithBindings(table, inputFor(first, overlayUi), null), `claimed behind overlay: ${first.key}`).toEqual(
        { action: null, pending: null, preventDefault: false },
      )
      if (Array.isArray(b.keys)) {
        const pending = { prefix: b.keys[0], at: 900 }
        expect(routeWithBindings(table, inputFor(b.keys[1], overlayUi), pending)).toEqual({
          action: null,
          pending: null,
          preventDefault: false,
        })
      }
    }
  }
})
