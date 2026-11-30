// Tests: Keyboard chords — validation and event conversion.

import { expect, test } from 'vitest'
import { bindingsForScheme, chordFromEvent, findConflicts, validateChord } from '../src/renderer/src/lib/shortcuts'

function ev(
  partial: Partial<{ key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }> & {
    key: string
  },
) {
  return {
    key: partial.key,
    shiftKey: partial.shiftKey ?? false,
    ctrlKey: partial.ctrlKey ?? false,
    metaKey: partial.metaKey ?? false,
    altKey: partial.altKey ?? false,
  }
}

test('chordFromEvent maps ctrl OR meta to ctrl and keeps shift only when set', () => {
  expect(chordFromEvent({ key: 'a', shiftKey: false, ctrlKey: true, metaKey: false, altKey: false })).toEqual({
    key: 'a',
    ctrl: true,
  })
  expect(chordFromEvent({ key: 'a', shiftKey: false, ctrlKey: false, metaKey: true, altKey: false })).toEqual({
    key: 'a',
    ctrl: true,
  })
  expect(chordFromEvent({ key: 'V', shiftKey: true, ctrlKey: true, metaKey: false, altKey: false })).toEqual({
    key: 'V',
    ctrl: true,
    shift: true,
  })
  expect(chordFromEvent({ key: 'e', shiftKey: false, ctrlKey: false, metaKey: false, altKey: false })).toEqual({
    key: 'e',
  })
})

test('validateChord rejects a modifier-only keypress', () => {
  const r = validateChord(ev({ key: 'Control', ctrlKey: true }), 'outlook', 'linux')
  expect(r).toEqual({ ok: false, reasonKey: 'shortcutEditor.invalid.modifierOnly' })
})

test('validateChord rejects alt chords in either scheme', () => {
  expect(validateChord(ev({ key: 'j', altKey: true }), 'gmail', 'linux').ok).toBe(false)
  expect(validateChord(ev({ key: 'j', altKey: true }), 'outlook', 'linux')).toEqual({
    ok: false,
    reasonKey: 'shortcutEditor.invalid.alt',
  })
})

test('validateChord rejects reserved chords per platform', () => {
  expect(validateChord(ev({ key: 'w', ctrlKey: true }), 'outlook', 'linux')).toEqual({
    ok: false,
    reasonKey: 'shortcutEditor.invalid.reserved',
  })
  // Ctrl+Q shadows quit off Windows, allowed on Windows
  expect(validateChord(ev({ key: 'q', ctrlKey: true }), 'outlook', 'linux').ok).toBe(false)
  expect(validateChord(ev({ key: 'q', ctrlKey: true }), 'outlook', 'mac').ok).toBe(false)
  expect(validateChord(ev({ key: 'q', ctrlKey: true }), 'outlook', 'windows').ok).toBe(true)
})

test('validateChord rejects ctrl/meta chords in the gmail scheme only', () => {
  expect(validateChord(ev({ key: 'r', ctrlKey: true }), 'gmail', 'linux')).toEqual({
    ok: false,
    reasonKey: 'shortcutEditor.invalid.gmailChord',
  })
  expect(validateChord(ev({ key: 'r', ctrlKey: true }), 'outlook', 'linux').ok).toBe(true)
})

test('validateChord accepts a plain key and a shift-pair', () => {
  expect(validateChord(ev({ key: 'y' }), 'gmail', 'linux').ok).toBe(true)
  expect(validateChord(ev({ key: 'I', shiftKey: true }), 'gmail', 'linux').ok).toBe(true)
})

test('findConflicts reports other actions on the same key, ignoring self and disabled', () => {
  const effective = bindingsForScheme('gmail')
  // 'e' is archive's key by default
  expect(findConflicts(effective, { key: 'e' }, 'reply')).toContain('archive')
  // querying as archive itself → no self-conflict
  expect(findConflicts(effective, { key: 'e' }, 'archive')).not.toContain('archive')
  // a free key conflicts with nothing
  expect(findConflicts(effective, { key: 'y' }, 'reply')).toEqual([])
})

test('findConflicts matches two-key sequences whole', () => {
  const effective = bindingsForScheme('gmail')
  // 'g' then 'i' is gotoInbox
  expect(findConflicts(effective, [{ key: 'g' }, { key: 'i' }], 'reply')).toContain('gotoInbox')
  // a single 'g' is not the same as the sequence
  expect(findConflicts(effective, { key: 'g' }, 'reply')).not.toContain('gotoInbox')
})
