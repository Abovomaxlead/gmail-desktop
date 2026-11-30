// Tests: Gmail shortcuts — action routing by key and UI state.

import { expect, test } from 'vitest'
import {
  detectPlatform,
  routeShortcut,
  type ShortcutAction,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

const baseUiState: ShortcutUiState = {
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
    uiState: partial.uiState ?? baseUiState,
  }
}

// Parity helper: the old router returned the action directly; the new one
// returns a RouteResult. Every legacy assertion goes through this.
function route(partial: Partial<ShortcutInput> & { key: string }): ShortcutAction | null {
  return routeShortcut(input(partial), null).action
}

// --- Basic routing table: every documented key maps to its action with sane uiState ---

test('c routes to compose', () => {
  expect(route({ key: 'c' })).toBe('compose')
})

test('/ routes to focusSearch', () => {
  expect(route({ key: '/' })).toBe('focusSearch')
})

test('j routes to nextThread even with nothing open', () => {
  expect(route({ key: 'j', uiState: { ...baseUiState, hasOpenThread: false } })).toBe('nextThread')
})

test('j routes to nextThread with a thread open', () => {
  expect(route({ key: 'j', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('nextThread')
})

test('k with nothing open is a no-op (null)', () => {
  expect(route({ key: 'k', uiState: { ...baseUiState, hasOpenThread: false } })).toBeNull()
})

test('k routes to prevThread when a thread is open', () => {
  expect(route({ key: 'k', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('prevThread')
})

test('e archives when a thread is open and archive is meaningful', () => {
  expect(route({ key: 'e', uiState: { ...baseUiState, hasOpenThread: true, canArchive: true } })).toBe('archive')
})

test('e is a no-op when a thread is open but archive is not meaningful (e.g. Sent view)', () => {
  expect(route({ key: 'e', uiState: { ...baseUiState, hasOpenThread: true, canArchive: false } })).toBeNull()
})

test('e is a no-op with nothing open', () => {
  expect(route({ key: 'e', uiState: { ...baseUiState, hasOpenThread: false, canArchive: true } })).toBeNull()
})

test('# trashes the open thread', () => {
  expect(route({ key: '#', shiftKey: true, uiState: { ...baseUiState, hasOpenThread: true } })).toBe('trash')
})

test('# with nothing open is a no-op', () => {
  expect(route({ key: '#', shiftKey: true, uiState: { ...baseUiState, hasOpenThread: false } })).toBeNull()
})

test('r replies to the open thread', () => {
  expect(route({ key: 'r', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('reply')
})

test('r with nothing open is a no-op', () => {
  expect(route({ key: 'r', uiState: { ...baseUiState, hasOpenThread: false } })).toBeNull()
})

test('s toggles star on the open thread', () => {
  expect(route({ key: 's', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('toggleStar')
})

test('s with nothing open is a no-op', () => {
  expect(route({ key: 's', uiState: { ...baseUiState, hasOpenThread: false } })).toBeNull()
})

test('Escape closes the open thread first, ahead of clearing a search', () => {
  expect(route({ key: 'Escape', uiState: { ...baseUiState, hasOpenThread: true, hasSearchQuery: true } })).toBe(
    'closeThread',
  )
})

test('Escape clears the search when nothing is open', () => {
  expect(route({ key: 'Escape', uiState: { ...baseUiState, hasOpenThread: false, hasSearchQuery: true } })).toBe(
    'clearSearch',
  )
})

test('Escape is a no-op with nothing open and no search', () => {
  expect(route({ key: 'Escape', uiState: { ...baseUiState, hasOpenThread: false, hasSearchQuery: false } })).toBeNull()
})

test('unknown keys route to null', () => {
  expect(route({ key: 'z' })).toBeNull()
  expect(route({ key: 'F5' })).toBeNull()
  expect(route({ key: '1' })).toBeNull()
})

test('"3" (no shift) does not trash — only the literal "#" key does', () => {
  expect(route({ key: '3', uiState: { ...baseUiState, hasOpenThread: true } })).toBeNull()
})

test('uppercase produced characters do not match lowercase chords (Shift+C is not compose)', () => {
  expect(route({ key: 'C', shiftKey: true })).toBeNull()
})

// --- inInput suppression: every key is suppressed, including Escape ---

test('inInput suppresses c, /, j, k, e, #, r, s', () => {
  for (const key of ['c', '/', 'j', 'k', 'e', '#', 'r', 's']) {
    expect(route({ key, inInput: true, uiState: { ...baseUiState, hasOpenThread: true, canArchive: true } })).toBeNull()
  }
})

test('inInput suppresses Escape too (SearchBar/composer own their Esc semantics entirely)', () => {
  expect(route({ key: 'Escape', inInput: true, uiState: { ...baseUiState, hasSearchQuery: true } })).toBeNull()
})

test('inInput suppresses Escape even with a thread open', () => {
  expect(route({ key: 'Escape', inInput: true, uiState: { ...baseUiState, hasOpenThread: true } })).toBeNull()
})

// --- composer open: the composer is its own input context; router stays fully inert ---

test('composerOpen suppresses everything, including Escape', () => {
  const uiState: ShortcutUiState = { ...baseUiState, hasOpenThread: true, hasSearchQuery: true, composerOpen: true }
  for (const key of ['c', '/', 'j', 'k', 'e', '#', 'r', 's', 'Escape']) {
    expect(route({ key, uiState })).toBeNull()
  }
})

// --- overlay open (cheat sheet, attachment preview, …): the overlay owns its
// own keys — the router stays fully inert, same as composerOpen ---

test('overlayOpen suppresses everything, including Escape', () => {
  const uiState: ShortcutUiState = { ...baseUiState, hasOpenThread: true, hasSearchQuery: true, overlayOpen: true }
  for (const key of ['c', '/', 'j', 'k', 'e', '#', 'r', 's', 'Escape']) {
    expect(route({ key, uiState })).toBeNull()
  }
})

test('overlayOpen suppression claims nothing (no preventDefault) and carries no pending', () => {
  const uiState: ShortcutUiState = { ...baseUiState, overlayOpen: true }
  expect(routeShortcut(input({ key: 'c', uiState }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- inSettings: Settings has no thread list, so nextThread/prevThread keys
// must fall through unclaimed there so native arrow/scroll behavior works ---

test('j is a no-op in Settings (falls through unclaimed, browser scrolling works)', () => {
  expect(routeShortcut(input({ key: 'j', uiState: { ...baseUiState, inSettings: true } }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('k is a no-op in Settings too, even with a thread open', () => {
  expect(
    routeShortcut(input({ key: 'k', uiState: { ...baseUiState, hasOpenThread: true, inSettings: true } }), null),
  ).toEqual({ action: null, pending: null, preventDefault: false })
})

test('j still routes to nextThread outside Settings', () => {
  expect(route({ key: 'j', uiState: { ...baseUiState, inSettings: false } })).toBe('nextThread')
})

// --- shortcutsEnabled=false: fully off ---

test('shortcutsEnabled=false suppresses every key, including Escape', () => {
  const uiState: ShortcutUiState = { ...baseUiState, hasOpenThread: true, hasSearchQuery: true }
  for (const key of ['c', '/', 'j', 'k', 'e', '#', 'r', 's', 'Escape']) {
    expect(route({ key, shortcutsEnabled: false, uiState })).toBeNull()
  }
})

// --- ctrl/meta/alt chords: never shadow browser/Electron combos in the gmail scheme ---

test('ctrl/meta/alt chords always route to null, even for otherwise-valid keys', () => {
  const uiState: ShortcutUiState = { ...baseUiState, hasOpenThread: true, canArchive: true, hasSearchQuery: true }
  expect(route({ key: 'c', ctrlKey: true, uiState })).toBeNull()
  expect(route({ key: 'c', metaKey: true, uiState })).toBeNull()
  expect(route({ key: 'c', altKey: true, uiState })).toBeNull()
  expect(route({ key: 'r', ctrlKey: true, uiState })).toBeNull()
  expect(route({ key: 'Escape', metaKey: true, uiState })).toBeNull()
  expect(route({ key: '#', ctrlKey: true, shiftKey: true, uiState })).toBeNull()
})

test('shift alone (no ctrl/meta/alt) is not a chord — # still routes', () => {
  expect(route({ key: '#', shiftKey: true, uiState: { ...baseUiState, hasOpenThread: true } })).toBe('trash')
})

// --- RouteResult shape: claimed keys preventDefault, unclaimed keys fall through ---

test('a routed key claims the event (preventDefault) and carries no pending', () => {
  expect(routeShortcut(input({ key: 'c' }), null)).toEqual({
    action: 'compose',
    pending: null,
    preventDefault: true,
  })
})

test('an unrouted key falls through unclaimed', () => {
  expect(routeShortcut(input({ key: 'z' }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('gmail chords fall through unclaimed (no preventDefault)', () => {
  expect(routeShortcut(input({ key: 'c', ctrlKey: true }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- detectPlatform ---

test('detectPlatform maps navigator.platform strings', () => {
  expect(detectPlatform('MacIntel')).toBe('mac')
  expect(detectPlatform('Linux x86_64')).toBe('linux')
  expect(detectPlatform('Win32')).toBe('windows')
})

// --- cheat sheet: ? and F1 open it; suppression rules still apply ---

test('? and F1 open the cheat sheet in the gmail scheme', () => {
  expect(route({ key: '?', shiftKey: true })).toBe('openCheatSheet')
  expect(route({ key: 'F1' })).toBe('openCheatSheet')
})

test('cheat-sheet keys obey the suppression rules', () => {
  expect(route({ key: '?', inInput: true })).toBeNull()
  expect(route({ key: 'F1', uiState: { ...baseUiState, composerOpen: true } })).toBeNull()
  expect(route({ key: '?', shortcutsEnabled: false })).toBeNull()
})

// --- wave 2: reply all + forward ---

test('a replies to all on the open thread', () => {
  expect(route({ key: 'a', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('replyAll')
  expect(route({ key: 'a' })).toBeNull()
})

test('f forwards the open thread', () => {
  expect(route({ key: 'f', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('forward')
  expect(route({ key: 'f' })).toBeNull()
})

// --- wave 2: go-to-folder sequences (g then i/s/b/t/d/a) ---

test('g starts a pending goto prefix and claims the key', () => {
  expect(routeShortcut(input({ key: 'g', now: 5_000 }), null)).toEqual({
    action: null,
    pending: { prefix: { key: 'g' }, at: 5_000 },
    preventDefault: true,
  })
})

test('g then a letter jumps to its folder', () => {
  const pending = { prefix: { key: 'g' }, at: 5_000 }
  const cases: [string, ShortcutAction][] = [
    ['i', 'gotoInbox'],
    ['s', 'gotoStarred'],
    ['b', 'gotoSnoozed'],
    ['t', 'gotoSent'],
    ['d', 'gotoDrafts'],
    ['a', 'gotoAll'],
  ]
  for (const [key, action] of cases) {
    expect(routeShortcut(input({ key, now: 5_400 }), pending)).toEqual({
      action,
      pending: null,
      preventDefault: true,
    })
  }
})

test('goto completions win over same-key singles while the prefix is live (g then a is not reply all)', () => {
  const pending = { prefix: { key: 'g' }, at: 5_000 }
  const r = routeShortcut(input({ key: 'a', now: 5_100, uiState: { ...baseUiState, hasOpenThread: true } }), pending)
  expect(r.action).toBe('gotoAll')
})

test('a non-goto key after g cancels the prefix and re-routes fresh', () => {
  const pending = { prefix: { key: 'g' }, at: 5_000 }
  expect(routeShortcut(input({ key: 'c', now: 5_200 }), pending)).toEqual({
    action: 'compose',
    pending: null,
    preventDefault: true,
  })
})

// --- wave 2: selection ---

test('x toggles selection of the open conversation', () => {
  expect(route({ key: 'x', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('selectThread')
  expect(route({ key: 'x' })).toBeNull()
  expect(route({ key: 'x', uiState: { ...baseUiState, hasOpenThread: true, inSettings: true } })).toBeNull()
})

test('* starts the star-select prefix; a/n/r/u complete it', () => {
  const start = routeShortcut(input({ key: '*', shiftKey: true, now: 3_000 }), null)
  expect(start).toEqual({ action: null, pending: { prefix: { key: '*' }, at: 3_000 }, preventDefault: true })
  const cases: [string, ShortcutAction][] = [
    ['a', 'selectAll'],
    ['n', 'selectNone'],
    ['r', 'selectRead'],
    ['u', 'selectUnread'],
  ]
  for (const [key, action] of cases) {
    expect(routeShortcut(input({ key, now: 3_400 }), start.pending).action).toBe(action)
  }
})

test('star-select completions are inert in settings (no list to select)', () => {
  const pending = { prefix: { key: '*' }, at: 3_000 }
  expect(
    routeShortcut(input({ key: 'a', now: 3_200, uiState: { ...baseUiState, inSettings: true } }), pending).action,
  ).toBeNull()
})

test('g then x cancels the goto prefix and re-routes x to its select action', () => {
  const pending = { prefix: { key: 'g' }, at: 5_000 }
  expect(
    routeShortcut(input({ key: 'x', now: 5_200, uiState: { ...baseUiState, hasOpenThread: true } }), pending),
  ).toEqual({
    action: 'selectThread',
    pending: null,
    preventDefault: true,
  })
})

// --- wave 2: mark read / unread ---

test('Shift+I marks read with an open thread or a selection', () => {
  expect(route({ key: 'I', shiftKey: true, uiState: { ...baseUiState, hasOpenThread: true } })).toBe('markRead')
  expect(route({ key: 'I', shiftKey: true, uiState: { ...baseUiState, hasSelection: true } })).toBe('markRead')
  expect(route({ key: 'I', shiftKey: true })).toBeNull()
})

test('Shift+U marks the open thread unread', () => {
  expect(route({ key: 'U', shiftKey: true, uiState: { ...baseUiState, hasOpenThread: true } })).toBe('markUnread')
  expect(route({ key: 'U', shiftKey: true })).toBeNull()
})

test('plain i and u stay unbound — only the shifted chords mark read/unread', () => {
  expect(route({ key: 'i', uiState: { ...baseUiState, hasOpenThread: true } })).toBeNull()
  expect(route({ key: 'u', uiState: { ...baseUiState, hasOpenThread: true } })).toBeNull()
})

// --- wave 2: snooze ---

test('b snoozes the open thread', () => {
  expect(route({ key: 'b', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('snooze')
  expect(route({ key: 'b' })).toBeNull()
})

// --- wave 2: undo send ---

test('z undoes a send only while an undo window is open', () => {
  expect(route({ key: 'z', uiState: { ...baseUiState, canUndo: true } })).toBe('undo')
  expect(route({ key: 'z' })).toBeNull()
})

// --- wave 2: labels menu ---

test('l opens the labels menu on the open thread', () => {
  expect(route({ key: 'l', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('openLabels')
  expect(route({ key: 'l' })).toBeNull()
})

// --- wave 2: archive and advance ---

test('[ and ] archive and advance only when open and archivable', () => {
  const openInbox = { ...baseUiState, hasOpenThread: true, canArchive: true }
  expect(route({ key: '[', uiState: openInbox })).toBe('archiveAndPrev')
  expect(route({ key: ']', uiState: openInbox })).toBe('archiveAndNext')
  expect(route({ key: '[', uiState: { ...baseUiState, hasOpenThread: true } })).toBeNull()
  expect(route({ key: ']', uiState: { ...baseUiState, canArchive: true } })).toBeNull()
})
