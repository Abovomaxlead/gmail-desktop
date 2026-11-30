// Tests: Outlook shortcuts — scheme selection and action routing.

import { expect, test } from 'vitest'
import {
  bindingsForScheme,
  gmailBindings,
  outlookBindings,
  routeShortcut,
  routeWithBindings,
  type Binding,
  type ShortcutAction,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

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
    scheme: partial.scheme ?? 'outlook',
    platform: partial.platform ?? 'linux',
    now: partial.now ?? 1_000,
    uiState: partial.uiState ?? base,
  }
}

function route(partial: Partial<ShortcutInput> & { key: string }): ShortcutAction | null {
  return routeShortcut(input(partial), null).action
}

test('bindingsForScheme selects the right table', () => {
  expect(bindingsForScheme('gmail')).toBe(gmailBindings)
  expect(bindingsForScheme('outlook')).toBe(outlookBindings)
})

// --- the ten actions, outlook vocabulary ---

test('Ctrl+N composes', () => {
  expect(route({ key: 'n', ctrlKey: true })).toBe('compose')
})

test('Meta acts as CmdOrCtrl: Meta+N composes too', () => {
  expect(route({ key: 'n', metaKey: true })).toBe('compose')
})

test('Ctrl+E focuses search', () => {
  expect(route({ key: 'e', ctrlKey: true })).toBe('focusSearch')
})

test('ArrowDown is next thread; ArrowUp is prev only with a thread open', () => {
  expect(route({ key: 'ArrowDown' })).toBe('nextThread')
  expect(route({ key: 'ArrowUp' })).toBeNull()
  expect(route({ key: 'ArrowUp', uiState: open })).toBe('prevThread')
})

test('Backspace archives only when open and archivable', () => {
  expect(route({ key: 'Backspace', uiState: open })).toBe('archive')
  expect(route({ key: 'Backspace', uiState: { ...base, hasOpenThread: true } })).toBeNull()
  expect(route({ key: 'Backspace' })).toBeNull()
})

test('Delete and Ctrl+D trash the open thread', () => {
  expect(route({ key: 'Delete', uiState: open })).toBe('trash')
  expect(route({ key: 'd', ctrlKey: true, uiState: open })).toBe('trash')
  expect(route({ key: 'Delete' })).toBeNull()
  expect(route({ key: 'd', ctrlKey: true })).toBeNull()
})

test('Ctrl+R replies to the open thread', () => {
  expect(route({ key: 'r', ctrlKey: true, uiState: open })).toBe('reply')
  expect(route({ key: 'r', ctrlKey: true })).toBeNull()
})

test('Insert toggles star on the open thread', () => {
  expect(route({ key: 'Insert', uiState: open })).toBe('toggleStar')
  expect(route({ key: 'Insert' })).toBeNull()
})

test('Escape priority matches gmail: close thread first, then clear search', () => {
  expect(route({ key: 'Escape', uiState: { ...base, hasOpenThread: true, hasSearchQuery: true } })).toBe('closeThread')
  expect(route({ key: 'Escape', uiState: { ...base, hasSearchQuery: true } })).toBe('clearSearch')
  expect(route({ key: 'Escape' })).toBeNull()
})

test('gmail single keys do nothing in the outlook scheme', () => {
  for (const key of ['c', '/', 'j', 'k', '#', 's']) {
    expect(route({ key, uiState: open })).toBeNull()
  }
  expect(route({ key: 'r', uiState: open })).toBeNull()
  expect(route({ key: 'e', uiState: open })).toBeNull()
})

// --- per-scheme chord policy ---

test('gmail scheme still rejects every chord without claiming it', () => {
  expect(routeShortcut(input({ key: 'n', ctrlKey: true, scheme: 'gmail' }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('outlook scheme lets unlisted chords fall through unclaimed', () => {
  // f/a/z were claimed by wave 2 (forward, select all, undo); these four stay
  // unlisted until wave 3 revisits p (print).
  for (const key of ['p', 'g', 'b', 'k']) {
    expect(routeShortcut(input({ key, ctrlKey: true }), null)).toEqual({
      action: null,
      pending: null,
      preventDefault: false,
    })
  }
})

test('claimed outlook chords set preventDefault', () => {
  expect(routeShortcut(input({ key: 'n', ctrlKey: true }), null).preventDefault).toBe(true)
})

test('alt chords fall through in both schemes', () => {
  expect(routeShortcut(input({ key: 'n', ctrlKey: true, altKey: true }), null).action).toBeNull()
  expect(routeShortcut(input({ key: 'j', altKey: true, scheme: 'gmail' }), null).action).toBeNull()
})

test('suppression rules hold for outlook chords', () => {
  expect(routeShortcut(input({ key: 'n', ctrlKey: true, inInput: true }), null).action).toBeNull()
  expect(routeShortcut(input({ key: 'n', ctrlKey: true, uiState: { ...base, composerOpen: true } }), null).action).toBeNull()
  expect(routeShortcut(input({ key: 'n', ctrlKey: true, shortcutsEnabled: false }), null).action).toBeNull()
})

test('overlayOpen suppresses an outlook chord too (a modal overlay owns its own keys)', () => {
  expect(
    routeShortcut(input({ key: 'n', ctrlKey: true, uiState: { ...base, overlayOpen: true } }), null),
  ).toEqual({ action: null, pending: null, preventDefault: false })
})

// --- inSettings: Settings has no thread list, so the arrow bindings must
// fall through unclaimed there so native arrow/scroll behavior works ---

test('ArrowDown/ArrowUp are no-ops in Settings (fall through unclaimed, browser scrolling works)', () => {
  expect(routeShortcut(input({ key: 'ArrowDown', uiState: { ...base, inSettings: true } }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
  expect(routeShortcut(input({ key: 'ArrowUp', uiState: { ...open, inSettings: true } }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- reserved chords (synthetic table: no Wave-1 binding uses them; the guard
// --- is engine policy so Wave 2's Ctrl+Q read/unread binding is born safe) ---

const reserved: Binding[] = [
  { keys: { key: 'q', ctrl: true }, action: 'compose', descKey: 'test.reserved.q', group: 'compose' },
  { keys: { key: 'w', ctrl: true }, action: 'trash', descKey: 'test.reserved.w', group: 'actions' },
]

test('Ctrl+Q is never claimed on linux/mac (it shadows app quit), claimable on windows', () => {
  expect(routeWithBindings(reserved, input({ key: 'q', ctrlKey: true, platform: 'linux' }), null).action).toBeNull()
  expect(routeWithBindings(reserved, input({ key: 'q', ctrlKey: true, platform: 'mac' }), null).action).toBeNull()
  expect(routeWithBindings(reserved, input({ key: 'q', ctrlKey: true, platform: 'windows' }), null).action).toBe(
    'compose',
  )
})

test('Ctrl+W is never claimed on any platform', () => {
  for (const platform of ['linux', 'mac', 'windows'] as const) {
    expect(routeWithBindings(reserved, input({ key: 'w', ctrlKey: true, platform }), null)).toEqual({
      action: null,
      pending: null,
      preventDefault: false,
    })
  }
})

// --- chord sequence prefixes (Outlook's Wave-2 Ctrl+Y folder-jump shape) ---

test('a ctrl-chord works as a sequence prefix in the outlook scheme', () => {
  const seq: Binding[] = [
    { keys: [{ key: 'y', ctrl: true }, { key: 'i' }], action: 'focusSearch', descKey: 'test.seq.y', group: 'navigation' },
  ]
  const start = routeWithBindings(seq, input({ key: 'y', ctrlKey: true, now: 1_000 }), null)
  expect(start).toEqual({
    action: null,
    pending: { prefix: { key: 'y', ctrl: true }, at: 1_000 },
    preventDefault: true,
  })
  const done = routeWithBindings(seq, input({ key: 'i', now: 1_400 }), start.pending)
  expect(done).toEqual({ action: 'focusSearch', pending: null, preventDefault: true })
})

// --- reserved chord guard across all three routing loops ---

test('prefix-start loop: reserved chord as PREFIX never starts a sequence', () => {
  const seqWithReservedPrefix: Binding[] = [
    { keys: [{ key: 'w', ctrl: true }, { key: 'i' }], action: 'focusSearch', descKey: 'test.reserved.prefix', group: 'navigation' },
  ]
  // Ctrl+W is reserved on all platforms; route it in prefix position
  const result = routeWithBindings(seqWithReservedPrefix, input({ key: 'w', ctrlKey: true, platform: 'linux', now: 1_000 }), null)
  expect(result).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('sequence-completion loop: reserved chord as SECOND key never completes sequence', () => {
  const seqWithReservedCompletion: Binding[] = [
    { keys: [{ key: 'g' }, { key: 'q', ctrl: true }], action: 'focusSearch', descKey: 'test.reserved.completion', group: 'navigation' },
  ]
  // Start the sequence with 'g'
  const start = routeWithBindings(seqWithReservedCompletion, input({ key: 'g', now: 1_000 }), null)
  expect(start.pending).toEqual({ prefix: { key: 'g' }, at: 1_000 })
  // Try to complete with Ctrl+Q (reserved on linux) within timeout
  const completion = routeWithBindings(seqWithReservedCompletion, input({ key: 'q', ctrlKey: true, platform: 'linux', now: 1_200 }), start.pending)
  expect(completion).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('? and F1 open the cheat sheet in the outlook scheme too', () => {
  expect(route({ key: '?', shiftKey: true })).toBe('openCheatSheet')
  expect(route({ key: 'F1' })).toBe('openCheatSheet')
})

// --- wave 2: reply all + forward ---

test('Ctrl+Shift+R replies to all on the open thread', () => {
  expect(route({ key: 'R', ctrlKey: true, shiftKey: true, uiState: open })).toBe('replyAll')
  expect(route({ key: 'R', ctrlKey: true, shiftKey: true })).toBeNull()
})

test('Ctrl+F forwards the open thread (classic Outlook: forward, not find)', () => {
  expect(route({ key: 'f', ctrlKey: true, uiState: open })).toBe('forward')
})

test('a listed chord whose guard fails falls through unclaimed (Ctrl+F, nothing open)', () => {
  expect(routeShortcut(input({ key: 'f', ctrlKey: true }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- wave 2: folder jump (Ctrl+Y then letter; Ctrl+Shift+I; F3) ---

test('Ctrl+Y starts the folder-jump prefix', () => {
  expect(routeShortcut(input({ key: 'y', ctrlKey: true, now: 2_000 }), null)).toEqual({
    action: null,
    pending: { prefix: { key: 'y', ctrl: true }, at: 2_000 },
    preventDefault: true,
  })
})

test('Ctrl+Y then a letter jumps to its folder', () => {
  const pending = { prefix: { key: 'y', ctrl: true }, at: 2_000 }
  const cases: [string, ShortcutAction][] = [
    ['i', 'gotoInbox'],
    ['s', 'gotoStarred'],
    ['b', 'gotoSnoozed'],
    ['t', 'gotoSent'],
    ['d', 'gotoDrafts'],
    ['a', 'gotoAll'],
  ]
  for (const [key, action] of cases) {
    expect(routeShortcut(input({ key, now: 2_400 }), pending).action).toBe(action)
  }
})

test('Ctrl+Shift+I jumps straight to the inbox', () => {
  expect(route({ key: 'I', ctrlKey: true, shiftKey: true })).toBe('gotoInbox')
})

test('F3 focuses search like Ctrl+E', () => {
  expect(route({ key: 'F3' })).toBe('focusSearch')
})

test('the gmail goto prefix g means nothing in the outlook scheme', () => {
  expect(routeShortcut(input({ key: 'g' }), null)).toEqual({ action: null, pending: null, preventDefault: false })
})

// --- wave 2: selection ---

test('Ctrl+Space toggles selection of the open conversation', () => {
  expect(route({ key: ' ', ctrlKey: true, uiState: open })).toBe('selectThread')
  expect(routeShortcut(input({ key: ' ', ctrlKey: true }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('Ctrl+A selects the whole page outside settings, falls through inside settings', () => {
  expect(route({ key: 'a', ctrlKey: true })).toBe('selectAll')
  expect(routeShortcut(input({ key: 'a', ctrlKey: true, uiState: { ...base, inSettings: true } }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- wave 2: mark read / unread ---

test('Ctrl+Q marks read on windows only — linux/mac reserve it for app quit', () => {
  expect(route({ key: 'q', ctrlKey: true, platform: 'windows', uiState: open })).toBe('markRead')
  for (const platform of ['linux', 'mac'] as const) {
    expect(routeShortcut(input({ key: 'q', ctrlKey: true, platform, uiState: open }), null)).toEqual({
      action: null,
      pending: null,
      preventDefault: false,
    })
  }
})

test('Ctrl+Q also fires over a selection on windows', () => {
  expect(route({ key: 'q', ctrlKey: true, platform: 'windows', uiState: { ...base, hasSelection: true } })).toBe(
    'markRead',
  )
})

test('Ctrl+U marks the open thread unread; guarded-out it falls through unclaimed', () => {
  expect(route({ key: 'u', ctrlKey: true, uiState: open })).toBe('markUnread')
  expect(routeShortcut(input({ key: 'u', ctrlKey: true }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- wave 2: undo send ---

test('Ctrl+Z undoes a send; with no undo window it falls through unclaimed', () => {
  expect(route({ key: 'z', ctrlKey: true, uiState: { ...base, canUndo: true } })).toBe('undo')
  expect(routeShortcut(input({ key: 'z', ctrlKey: true }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})
