# Shortcut Schemes Wave 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Wave 1 of the approved shortcut-schemes spec (`docs/superpowers/specs/2026-07-14-shortcut-schemes-design.md`): replace the hardcoded ten-binding switch in `src/renderer/src/lib/shortcuts.ts` with a pure keymap engine driven by per-scheme binding tables, add two-key sequence support and per-scheme chord policy, add a persisted `shortcutScheme` setting (`'gmail' | 'outlook'`) with a Settings → App dropdown, cover today's ten actions in both schemes, and ship a cheat-sheet overlay (`?` / F1) generated from the active binding table. Waves 2–3 (parity actions, new actions) are explicitly out of scope.

**Architecture:** `lib/shortcuts.ts` stays a pure, node-testable module: `gmailBindings` and `outlookBindings` (arrays of `Binding`) are the single source of truth for runtime routing, the cheat-sheet overlay, and the tests, interpreted by `routeShortcut(input, pending) → { action, pending, preventDefault }`. App.tsx keeps its single document-level keydown listener, threading `pending` through a ref and `now` / `scheme` / `platform` through the input so the router stays side-effect-free. The setting rides the existing key/value settings store (`src/main/store/settings.ts` needs no change — missing keys already fall back to `DEFAULT_SETTINGS`), and the cheat sheet is a modal component fed by a pure `cheatSheetGroups()` helper.

**Tech Stack:** Electron + React + TypeScript; vitest (node environment, pure-function tests only — no DOM/jsdom); i18n via `src/renderer/src/i18n` (`en.ts` + `nl.ts`, nl key-parity type-enforced).

## Global Constraints

- TDD strictly: every behavior lands as a failing test first, then the minimal implementation.
- Commit style is type-only Conventional Commits, imperative, <72 chars, NO Co-authored-by trailer (e.g. `feat: add shortcut scheme keymap engine`).
- All user-facing strings via i18n en+nl per `.claude/skills/localizing-ui-strings/SKILL.md` (informal-"je" Dutch, keys in BOTH `en.ts` and `nl.ts`, same section position).
- vitest node env (pure tests only) — never test React components; test the pure helpers they consume.
- `npm run typecheck` and `npm test` must pass at every commit.
- Do not break the existing suppression semantics: `shortcutsEnabled` gate, composer inert, inInput inert, Escape priority (close thread → clear search).

---

### Task 1: Keymap types + Gmail binding table with behavioral parity

Replace the switch in `src/renderer/src/lib/shortcuts.ts` with the spec's types and a table-driven matcher over `gmailBindings`, proving byte-for-byte behavioral parity with the current `routeShortcut` (every routed action, every suppression rule). The router already takes the final Wave-1 signature (`(input, pending) → RouteResult`) so later tasks never churn callers; sequences and the outlook scheme are inert stubs here (Tasks 2–3). App.tsx is updated to the new call shape in this task so typecheck stays green at the commit.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (full rewrite)
- Modify: `src/renderer/src/App.tsx` (call site of `routeShortcut`, import line, one module const, one ref)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (ten `shortcuts.action.*` keys — the binding table's `descKey` data)
- Test: `tests/shortcuts.test.ts` (full rewrite to the new signature, preserving every existing assertion)

**Interfaces:**

- Consumes:
  - `export type ShortcutScheme` — does not exist yet; this task creates it in `src/shared/settings.ts` (type only; the `Settings` field lands in Task 4).
  - Existing App.tsx keydown listener at ~lines 785–859 (shown verbatim below).
- Produces (all exported from `src/renderer/src/lib/shortcuts.ts` unless noted):
  - In `src/shared/settings.ts`: `export type ShortcutScheme = 'gmail' | 'outlook'`
  - `export type ShortcutAction = 'compose' | 'focusSearch' | 'nextThread' | 'prevThread' | 'archive' | 'trash' | 'reply' | 'toggleStar' | 'closeThread' | 'clearSearch'` (unchanged union; Task 6 adds `'openCheatSheet'`)
  - `export interface ShortcutUiState { hasOpenThread: boolean; canArchive: boolean; hasSearchQuery: boolean; composerOpen: boolean }` (unchanged)
  - `export type KeyChord = { key: string; shift?: boolean; ctrl?: boolean }`
  - `export type BindingGroup = 'compose' | 'navigation' | 'actions' | 'selection'`
  - `export type Binding = { keys: KeyChord | [KeyChord, KeyChord]; action: ShortcutAction; when?: (ui: ShortcutUiState) => boolean; descKey: string; group: BindingGroup }`
  - `export type PendingPrefix = { prefix: KeyChord; at: number }`
  - `export type ShortcutPlatform = 'linux' | 'mac' | 'windows'`
  - `export interface ShortcutInput { key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean; inInput: boolean; shortcutsEnabled: boolean; scheme: ShortcutScheme; platform: ShortcutPlatform; now: number; uiState: ShortcutUiState }`
  - `export interface RouteResult { action: ShortcutAction | null; pending: PendingPrefix | null; preventDefault: boolean }`
  - `export function detectPlatform(navPlatform: string): ShortcutPlatform`
  - `export const gmailBindings: Binding[]`
  - `export function routeWithBindings(bindings: Binding[], input: ShortcutInput, pending: PendingPrefix | null): RouteResult`
  - `export function routeShortcut(input: ShortcutInput, pending: PendingPrefix | null): RouteResult`

**Steps:**

- [ ] Rewrite `tests/shortcuts.test.ts` against the new signature. Every assertion from the current file is preserved (same keys, same uiState, same expected action), plus `preventDefault` / `pending` shape checks and `detectPlatform`:

```ts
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
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/shortcuts.test.ts
```

Expected: the suite fails — `SyntaxError: The requested module '.../lib/shortcuts' does not provide an export named 'detectPlatform'`. (If the import error is bypassed, the assertions fail with `expected undefined to be 'compose'` because the old one-argument `routeShortcut` returns a string, not a `RouteResult`.)

- [ ] Add the scheme type to `src/shared/settings.ts`. Insert after the existing `export type AppLanguage = 'en' | 'nl'` line (~line 12):

```ts
// Which keyboard-shortcut vocabulary the app speaks: Gmail-style single keys
// or classic-Outlook chords. The Settings field itself lands with the wiring
// (shortcut-schemes Wave 1, Task 4).
export type ShortcutScheme = 'gmail' | 'outlook'
```

- [ ] Rewrite `src/renderer/src/lib/shortcuts.ts` in full:

```ts
// Pure keyboard-shortcut engine. The old routeShortcut() hardcoded ten
// bindings in a switch; it is now an interpreter over per-scheme binding
// tables (spec: docs/superpowers/specs/2026-07-14-shortcut-schemes-design.md).
// The tables are the single source of truth for (a) runtime routing, (b) the
// cheat-sheet overlay, (c) the tests. No DOM access, no side effects —
// App.tsx owns the one document-level listener and the actual handler wiring.

import type { ShortcutScheme } from '../../../shared/settings'

export type ShortcutAction =
  | 'compose'
  | 'focusSearch'
  | 'nextThread'
  | 'prevThread'
  | 'archive'
  | 'trash'
  | 'reply'
  | 'toggleStar'
  | 'closeThread'
  | 'clearSearch'

export interface ShortcutUiState {
  /** A thread is currently open in the reader. */
  hasOpenThread: boolean
  /** The open thread's archive affordance is meaningful (reader's chip.kind === 'inbox'). */
  canArchive: boolean
  /** The current view is a search with a live query (there's something to clear). */
  hasSearchQuery: boolean
  /** The composer is open. It's its own input context — the router stays fully inert. */
  composerOpen: boolean
}

/**
 * ctrl means CmdOrCtrl (e.ctrlKey || e.metaKey). Matching is on the PRODUCED
 * character (layout independence: '#' is Shift+3 on US layouts but its own
 * key elsewhere), so shift is only compared when a chord declares it.
 */
export type KeyChord = { key: string; shift?: boolean; ctrl?: boolean }

/** Cheat-sheet grouping (spec: Compose / Navigation / Actions / Selection). */
export type BindingGroup = 'compose' | 'navigation' | 'actions' | 'selection'

export type Binding = {
  /** A single chord, or a two-key sequence [prefix, then]. */
  keys: KeyChord | [KeyChord, KeyChord]
  action: ShortcutAction
  when?: (ui: ShortcutUiState) => boolean
  /** i18n key naming the action in the cheat sheet (must exist in en.ts + nl.ts). */
  descKey: string
  group: BindingGroup
}

/** A live two-key sequence: the prefix chord plus the input.now it was pressed at. */
export type PendingPrefix = { prefix: KeyChord; at: number }

export type ShortcutPlatform = 'linux' | 'mac' | 'windows'

export interface ShortcutInput {
  key: string
  shiftKey: boolean
  ctrlKey: boolean
  metaKey: boolean
  altKey: boolean
  /** Focus is in an INPUT/TEXTAREA/SELECT, or a contentEditable element. */
  inInput: boolean
  /** The persisted `shortcuts` setting. */
  shortcutsEnabled: boolean
  /** The active scheme (the persisted `shortcutScheme` setting from Task 4 on). */
  scheme: ShortcutScheme
  /** For the reserved-chord guard: Ctrl/Cmd+Q shadows app quit off Windows. */
  platform: ShortcutPlatform
  /** Injected clock (Date.now() at the call site) — keeps sequence timeouts pure. */
  now: number
  uiState: ShortcutUiState
}

export interface RouteResult {
  action: ShortcutAction | null
  /** The pending prefix to carry into the next keydown (App stores it in a ref). */
  pending: PendingPrefix | null
  /** True when the router claimed the key — the caller must e.preventDefault(). */
  preventDefault: boolean
}

export function detectPlatform(navPlatform: string): ShortcutPlatform {
  if (/mac/i.test(navPlatform)) return 'mac'
  if (/linux/i.test(navPlatform)) return 'linux'
  return 'windows'
}

// Today's ten Gmail-style bindings, byte-for-byte the old switch. Table order
// matters only for Escape: closeThread is listed before clearSearch, so the
// first matching `when` wins — that IS the Escape priority rule.
export const gmailBindings: Binding[] = [
  { keys: { key: 'Escape' }, action: 'closeThread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.closeThread', group: 'navigation' },
  { keys: { key: 'Escape' }, action: 'clearSearch', when: (ui) => ui.hasSearchQuery, descKey: 'shortcuts.action.clearSearch', group: 'navigation' },
  { keys: { key: 'c' }, action: 'compose', descKey: 'shortcuts.action.compose', group: 'compose' },
  { keys: { key: '/' }, action: 'focusSearch', descKey: 'shortcuts.action.focusSearch', group: 'navigation' },
  { keys: { key: 'j' }, action: 'nextThread', descKey: 'shortcuts.action.nextThread', group: 'navigation' },
  { keys: { key: 'k' }, action: 'prevThread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.prevThread', group: 'navigation' },
  { keys: { key: 'e' }, action: 'archive', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archive', group: 'actions' },
  { keys: { key: '#' }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
  { keys: { key: 'r' }, action: 'reply', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.reply', group: 'actions' },
  { keys: { key: 's' }, action: 'toggleStar', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.toggleStar', group: 'actions' },
]

function chordMatches(chord: KeyChord, input: ShortcutInput): boolean {
  if (input.key !== chord.key) return false
  if ((input.ctrlKey || input.metaKey) !== (chord.ctrl ?? false)) return false
  if (input.altKey) return false
  if (chord.shift !== undefined && input.shiftKey !== chord.shift) return false
  return true
}

function none(): RouteResult {
  return { action: null, pending: null, preventDefault: false }
}

/**
 * Routes one keydown snapshot against a binding table.
 *
 * Suppression rules (unchanged from the old router):
 * - shortcutsEnabled=false → inert for everything.
 * - composerOpen → inert for everything, including Escape.
 * - inInput → inert for everything, including Escape.
 *   (All three also drop any pending sequence prefix.)
 * - Any ctrl/meta/alt chord → inert. (Task 3 makes this per-scheme: gmail
 *   keeps rejecting all chords; outlook claims only the chords in its table.)
 *
 * Exported separately from routeShortcut so engine tests can drive synthetic
 * binding tables (sequences in Task 2, reserved chords in Task 3).
 */
export function routeWithBindings(
  bindings: Binding[],
  input: ShortcutInput,
  pending: PendingPrefix | null,
): RouteResult {
  if (!input.shortcutsEnabled) return none()
  if (input.uiState.composerOpen) return none()
  if (input.inInput) return none()
  if (input.ctrlKey || input.metaKey || input.altKey) return none()

  for (const b of bindings) {
    if (Array.isArray(b.keys)) continue // two-key sequences land in Task 2
    if (!chordMatches(b.keys, input)) continue
    if (b.when && !b.when(input.uiState)) continue
    return { action: b.action, pending: null, preventDefault: true }
  }
  return none()
}

/** Routes against the active scheme's table (Task 3 adds the outlook table). */
export function routeShortcut(input: ShortcutInput, pending: PendingPrefix | null): RouteResult {
  return routeWithBindings(gmailBindings, input, pending)
}
```

- [ ] Add the ten action-name i18n keys (they are the table's `descKey` data; the cheat sheet reads them in Task 6). In `src/renderer/src/i18n/en.ts`, insert a new section directly before the `// --- about section ---` block near the end of the file:

```ts
  // --- keyboard shortcuts ---
  'shortcuts.action.compose': 'Compose new message',
  'shortcuts.action.focusSearch': 'Search mail',
  'shortcuts.action.nextThread': 'Next conversation',
  'shortcuts.action.prevThread': 'Previous conversation',
  'shortcuts.action.archive': 'Archive',
  'shortcuts.action.trash': 'Move to trash',
  'shortcuts.action.reply': 'Reply',
  'shortcuts.action.toggleStar': 'Star or unstar',
  'shortcuts.action.closeThread': 'Close conversation',
  'shortcuts.action.clearSearch': 'Clear search',
```

In `src/renderer/src/i18n/nl.ts`, same position (directly before its `// --- about section ---` block):

```ts
  // --- keyboard shortcuts ---
  'shortcuts.action.compose': 'Nieuw bericht opstellen',
  'shortcuts.action.focusSearch': 'Zoeken in e-mail',
  'shortcuts.action.nextThread': 'Volgend gesprek',
  'shortcuts.action.prevThread': 'Vorig gesprek',
  'shortcuts.action.archive': 'Archiveren',
  'shortcuts.action.trash': 'Naar Prullenbak verplaatsen',
  'shortcuts.action.reply': 'Beantwoorden',
  'shortcuts.action.toggleStar': 'Ster toevoegen of verwijderen',
  'shortcuts.action.closeThread': 'Gesprek sluiten',
  'shortcuts.action.clearSearch': 'Zoekopdracht wissen',
```

- [ ] Update `src/renderer/src/App.tsx` to the new call shape. Three edits:

  1. Change the import line (currently `import { routeShortcut } from './lib/shortcuts'`):

```ts
import { detectPlatform, routeShortcut, type PendingPrefix } from './lib/shortcuts'
```

  2. Add a module-level const directly after the `applyAccent` function (before `export default function App` / the App component):

```ts
// Resolved once: the renderer's OS, for the reserved-chord guard (Ctrl+Q
// shadows app quit off Windows) and the cheat sheet's key labels.
const SHORTCUT_PLATFORM = detectPlatform(navigator.platform)
```

  3. Inside the App component, add a ref directly above the shortcuts `useEffect` (after the `shortcutCtxRef.current = { ... }` assignment, ~line 783), then replace the router call. New ref:

```ts
  // Live two-key sequence prefix (spec: sequences). The Wave-1 tables define
  // no sequences yet, but the engine threads it through from day one.
  const pendingRef = useRef<PendingPrefix | null>(null)
```

Replace this block inside `handleKeyDown`:

```ts
      const action = routeShortcut({
        key: e.key,
        shiftKey: e.shiftKey,
        ctrlKey: e.ctrlKey,
        metaKey: e.metaKey,
        altKey: e.altKey,
        inInput,
        shortcutsEnabled: ctx.settings.shortcuts,
        uiState: {
          hasOpenThread: ctx.openedThread !== null,
          canArchive: chip?.kind === 'inbox',
          hasSearchQuery: ctx.view.kind === 'search',
          composerOpen: ctx.composer !== null,
        },
      })
      if (!action) return
      e.preventDefault()

      switch (action) {
```

with:

```ts
      const result = routeShortcut(
        {
          key: e.key,
          shiftKey: e.shiftKey,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          altKey: e.altKey,
          inInput,
          shortcutsEnabled: ctx.settings.shortcuts,
          // Task 4 (shortcutScheme setting) replaces this literal with the
          // persisted ctx.settings.shortcutScheme.
          scheme: 'gmail',
          platform: SHORTCUT_PLATFORM,
          now: Date.now(),
          uiState: {
            hasOpenThread: ctx.openedThread !== null,
            canArchive: chip?.kind === 'inbox',
            hasSearchQuery: ctx.view.kind === 'search',
            composerOpen: ctx.composer !== null,
          },
        },
        pendingRef.current,
      )
      pendingRef.current = result.pending
      if (result.preventDefault) e.preventDefault()
      if (!result.action) return

      switch (result.action) {
```

- [ ] Run the suite and typecheck; both must pass:

```bash
npx vitest run tests/shortcuts.test.ts && npm run typecheck && npm test
```

Expected: all `tests/shortcuts.test.ts` tests pass (parity proven), typecheck clean, full suite green.

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/shared/settings.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts.test.ts
git commit -m "refactor: drive shortcut routing from a gmail binding table"
```

---

### Task 2: Two-key sequence support (pending prefix, timeout, cancel)

Implement the spec's sequence machinery in `routeWithBindings`: a tuple binding's prefix chord starts a `PendingPrefix` (claimed with preventDefault), the second chord completes it within `SEQUENCE_TIMEOUT_MS` (1500 ms, injected `now`), a non-matching second key cancels the prefix and re-routes as a fresh keystroke, expired prefixes are ignored, lone modifier keydowns preserve a live prefix, and suppressed contexts drop it. Wave 1's real tables contain no sequences, so the tests drive a synthetic table through `routeWithBindings`.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (replace `routeWithBindings` body; add `SEQUENCE_TIMEOUT_MS`, `sameChord`, `MODIFIER_KEYS`)
- Test: Create `tests/shortcut-sequences.test.ts`

**Interfaces:**

- Consumes (from Task 1, exact signatures unchanged):
  - `routeWithBindings(bindings: Binding[], input: ShortcutInput, pending: PendingPrefix | null): RouteResult`
  - `type Binding = { keys: KeyChord | [KeyChord, KeyChord]; action: ShortcutAction; when?: (ui: ShortcutUiState) => boolean; descKey: string; group: BindingGroup }`
  - `type PendingPrefix = { prefix: KeyChord; at: number }`
  - `interface RouteResult { action: ShortcutAction | null; pending: PendingPrefix | null; preventDefault: boolean }`
- Produces:
  - `export const SEQUENCE_TIMEOUT_MS = 1500` (new export from `src/renderer/src/lib/shortcuts.ts`)
  - Sequence semantics inside `routeWithBindings` (signature unchanged): prefix start → `{ action: null, pending: { prefix, at: input.now }, preventDefault: true }`; completion → `{ action, pending: null, preventDefault: true }`; cancel/expiry → fresh routing with `pending: null` out.

**Steps:**

- [ ] Write the failing test `tests/shortcut-sequences.test.ts`:

```ts
import { expect, test } from 'vitest'
import {
  routeWithBindings,
  SEQUENCE_TIMEOUT_MS,
  type Binding,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

const ui: ShortcutUiState = { hasOpenThread: false, canArchive: false, hasSearchQuery: false, composerOpen: false }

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
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/shortcut-sequences.test.ts
```

Expected: `SyntaxError: The requested module '.../lib/shortcuts' does not provide an export named 'SEQUENCE_TIMEOUT_MS'`.

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`. Add above `chordMatches`:

```ts
/** A sequence prefix expires this many ms after it was pressed (spec: 1500). */
export const SEQUENCE_TIMEOUT_MS = 1500

// Keydowns of the modifier keys themselves; they must not cancel a pending
// sequence (the user may be mid-chord) and never route.
const MODIFIER_KEYS = new Set(['Control', 'Meta', 'Alt', 'Shift'])

function sameChord(a: KeyChord, b: KeyChord): boolean {
  return a.key === b.key && !!a.shift === !!b.shift && !!a.ctrl === !!b.ctrl
}
```

Replace the whole body of `routeWithBindings` with:

```ts
export function routeWithBindings(
  bindings: Binding[],
  input: ShortcutInput,
  pending: PendingPrefix | null,
): RouteResult {
  if (!input.shortcutsEnabled) return none()
  if (input.uiState.composerOpen) return none()
  if (input.inInput) return none()
  if (MODIFIER_KEYS.has(input.key)) return { action: null, pending, preventDefault: false }
  if (input.ctrlKey || input.metaKey || input.altKey) return none() // Task 3 makes this per-scheme

  // 1. A live (unexpired) prefix: try to complete a sequence. A non-matching
  //    key cancels the prefix and falls through to fresh routing below —
  //    stale prefixes can never fire minutes later (spec edge case).
  if (pending !== null && input.now - pending.at <= SEQUENCE_TIMEOUT_MS) {
    for (const b of bindings) {
      if (!Array.isArray(b.keys)) continue
      if (!sameChord(b.keys[0], pending.prefix)) continue
      if (!chordMatches(b.keys[1], input)) continue
      if (b.when && !b.when(input.uiState)) continue
      return { action: b.action, pending: null, preventDefault: true }
    }
  }

  // 2. Fresh keystroke: only keys that appear as a tuple prefix in the active
  //    table start a sequence (claimed). Prefix keys never double as singles.
  for (const b of bindings) {
    if (!Array.isArray(b.keys)) continue
    if (!chordMatches(b.keys[0], input)) continue
    return { action: null, pending: { prefix: b.keys[0], at: input.now }, preventDefault: true }
  }

  // 3. Single-chord bindings: first match with a passing guard wins (this
  //    table order IS the Escape closeThread > clearSearch priority).
  for (const b of bindings) {
    if (Array.isArray(b.keys)) continue
    if (!chordMatches(b.keys, input)) continue
    if (b.when && !b.when(input.uiState)) continue
    return { action: b.action, pending: null, preventDefault: true }
  }
  return none()
}
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcut-sequences.test.ts tests/shortcuts.test.ts && npm run typecheck && npm test
```

Expected: both shortcut suites pass (Task 1 parity tests still green), typecheck clean, full suite green.

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts tests/shortcut-sequences.test.ts
git commit -m "feat: support two-key sequences in the shortcut router"
```

---

### Task 3: Outlook binding table + per-scheme chord policy + reserved-chord guard

Add `outlookBindings` covering the same ten actions (Ctrl+N compose, Ctrl+E focus search, ArrowUp/ArrowDown prev/next thread, Backspace archive, Delete + Ctrl+D trash, Ctrl+R reply, Insert toggle star, Esc close/clear), make the chord policy per-scheme (gmail rejects every ctrl/meta chord; outlook claims only chords its table lists and lets everything else fall through unclaimed; alt chords fall through in both), and add the reserved-chord guard (Ctrl+W never claimable; Ctrl/Cmd+Q not claimable on linux/mac where it shadows app quit). `routeShortcut` now selects the table from `input.scheme`.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts`
- Test: Create `tests/shortcuts-outlook.test.ts`

**Interfaces:**

- Consumes (from Tasks 1–2, exact signatures unchanged):
  - `routeShortcut(input: ShortcutInput, pending: PendingPrefix | null): RouteResult`
  - `routeWithBindings(bindings: Binding[], input: ShortcutInput, pending: PendingPrefix | null): RouteResult`
  - `type ShortcutPlatform = 'linux' | 'mac' | 'windows'`; `input.platform: ShortcutPlatform`; `input.scheme: ShortcutScheme`
- Produces (new exports from `src/renderer/src/lib/shortcuts.ts`):
  - `export const outlookBindings: Binding[]`
  - `export function bindingsForScheme(scheme: ShortcutScheme): Binding[]`
  - Per-scheme chord policy + reserved-chord guard inside `routeWithBindings` (signature unchanged).

**Steps:**

- [ ] Write the failing test `tests/shortcuts-outlook.test.ts`:

```ts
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

const base: ShortcutUiState = { hasOpenThread: false, canArchive: false, hasSearchQuery: false, composerOpen: false }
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
  for (const key of ['f', 'p', 'a', 'z']) {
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
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/shortcuts-outlook.test.ts
```

Expected: `SyntaxError: The requested module '.../lib/shortcuts' does not provide an export named 'bindingsForScheme'`.

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Add the outlook table and scheme selector directly after `gmailBindings`:

```ts
// Classic-Outlook vocabulary for the same ten actions (spec Wave 1). Same
// Escape-priority ordering rule as gmailBindings. Ctrl means CmdOrCtrl.
export const outlookBindings: Binding[] = [
  { keys: { key: 'Escape' }, action: 'closeThread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.closeThread', group: 'navigation' },
  { keys: { key: 'Escape' }, action: 'clearSearch', when: (ui) => ui.hasSearchQuery, descKey: 'shortcuts.action.clearSearch', group: 'navigation' },
  { keys: { key: 'n', ctrl: true }, action: 'compose', descKey: 'shortcuts.action.compose', group: 'compose' },
  { keys: { key: 'e', ctrl: true }, action: 'focusSearch', descKey: 'shortcuts.action.focusSearch', group: 'navigation' },
  { keys: { key: 'ArrowDown' }, action: 'nextThread', descKey: 'shortcuts.action.nextThread', group: 'navigation' },
  { keys: { key: 'ArrowUp' }, action: 'prevThread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.prevThread', group: 'navigation' },
  { keys: { key: 'Backspace' }, action: 'archive', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archive', group: 'actions' },
  { keys: { key: 'Delete' }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
  { keys: { key: 'd', ctrl: true }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
  { keys: { key: 'r', ctrl: true }, action: 'reply', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.reply', group: 'actions' },
  { keys: { key: 'Insert' }, action: 'toggleStar', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.toggleStar', group: 'actions' },
]

export function bindingsForScheme(scheme: ShortcutScheme): Binding[] {
  return scheme === 'outlook' ? outlookBindings : gmailBindings
}
```

  2. Add the reserved-chord guard next to `chordMatches`:

```ts
// Chords the app must never claim: Ctrl+W (close window) everywhere, and
// Ctrl/Cmd+Q wherever the platform routes it to app quit (linux, mac).
// DevTools chords and Ctrl+C/V/X/A/Z need no entry — the router only claims
// what a table lists (outlook) or no chords at all (gmail), and inInput is
// already fully inert, so those always fall through untouched.
function isReservedChord(chord: KeyChord, platform: ShortcutPlatform): boolean {
  if (!chord.ctrl) return false
  if (chord.key === 'w') return true
  if (chord.key === 'q' && platform !== 'windows') return true
  return false
}
```

  3. In `routeWithBindings`, replace the single chord-reject line

```ts
  if (input.ctrlKey || input.metaKey || input.altKey) return none() // Task 3 makes this per-scheme
```

with the per-scheme policy:

```ts
  // Chord policy (the scheme-defining difference): alt chords are never
  // claimed by any scheme; the gmail scheme rejects every ctrl/meta chord
  // (today's rule); the outlook scheme claims only chords its table lists —
  // everything else falls through to the browser/Electron unclaimed.
  if (input.altKey) return none()
  if (input.scheme === 'gmail' && (input.ctrlKey || input.metaKey)) return none()
```

  4. In the doc comment above `routeWithBindings`, replace the line `* - Any ctrl/meta/alt chord → inert. (Task 3 makes this per-scheme: gmail` and its continuation line with:

```ts
 * - Chord policy is per-scheme: gmail rejects every ctrl/meta chord; outlook
 *   claims only chords its table lists; alt chords are never claimed.
```

  5. Apply the reserved guard in all three matching loops of `routeWithBindings`:
     - sequence-completion loop: after the `sameChord` check, add `if (isReservedChord(b.keys[1], input.platform)) continue`
     - prefix-start loop: before `chordMatches(b.keys[0], input)`, add `if (isReservedChord(b.keys[0], input.platform)) continue`
     - single-binding loop: before `chordMatches(b.keys, input)`, add `if (isReservedChord(b.keys, input.platform)) continue`

  6. Replace `routeShortcut` so it selects by scheme:

```ts
/** Routes against the active scheme's table. */
export function routeShortcut(input: ShortcutInput, pending: PendingPrefix | null): RouteResult {
  return routeWithBindings(bindingsForScheme(input.scheme), input, pending)
}
```

- [ ] Run everything; all green (App still passes `scheme: 'gmail'`, so runtime behavior is unchanged until Task 4):

```bash
npx vitest run tests/shortcuts-outlook.test.ts tests/shortcuts.test.ts tests/shortcut-sequences.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts tests/shortcuts-outlook.test.ts
git commit -m "feat: add outlook scheme with per-scheme chord policy"
```

---

### Task 4: `shortcutScheme` setting (default, migration, round-trip) + App wiring

Add `shortcutScheme: ShortcutScheme` to the shared `Settings` struct with default `'gmail'`. The key/value store (`src/main/store/settings.ts`) needs no code change — missing keys already fall back to `DEFAULT_SETTINGS`, which is exactly the migration story for stores written before this key existed; the tests prove it. Then wire the persisted scheme into App.tsx's listener and clear any pending sequence prefix when the scheme changes (spec edge case).

**Files:**

- Modify: `src/shared/settings.ts`
- Modify: `src/renderer/src/App.tsx`
- Test: `tests/settings-store.test.ts` (extend existing tests)

**Interfaces:**

- Consumes (from Task 1):
  - `export type ShortcutScheme = 'gmail' | 'outlook'` (already in `src/shared/settings.ts`)
  - App.tsx router call containing the literal `scheme: 'gmail',` and the ref `pendingRef: React.MutableRefObject<PendingPrefix | null>`
  - `getSettings(db: DB): Settings` / `setSettings(db: DB, partial: Partial<Settings>): void` from `src/main/store/settings.ts` (unchanged)
- Produces:
  - `Settings` gains `shortcutScheme: ShortcutScheme`; `DEFAULT_SETTINGS.shortcutScheme === 'gmail'`
  - App.tsx routes with `scheme: ctx.settings.shortcutScheme`

**Steps:**

- [ ] Extend `tests/settings-store.test.ts` (failing first). Three edits:

  1. In the test `'set/get round-trips all setting kinds'`, add `shortcutScheme: 'outlook',` to BOTH object literals (the one passed to `setSettings` and the one expected from `getSettings`), each directly after the `appLanguage: 'nl',` line.

  2. In the test `'a newly-added key never written to the store reads its default'`, add at the end of the test body:

```ts
  // shortcutScheme added after the store already existed (shortcut schemes Wave 1).
  expect(getSettings(db).shortcutScheme).toBe(DEFAULT_SETTINGS.shortcutScheme)
```

  3. Add a new test after `'set/get round-trips all setting kinds'`:

```ts
test('shortcutScheme defaults to gmail and round-trips outlook', () => {
  const db = openDb(':memory:')
  expect(getSettings(db).shortcutScheme).toBe('gmail')
  setSettings(db, { shortcutScheme: 'outlook' })
  expect(getSettings(db).shortcutScheme).toBe('outlook')
})
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/settings-store.test.ts
```

Expected: `'set/get round-trips all setting kinds'` fails with a `toEqual` diff (the returned object is missing `shortcutScheme` because unknown keys are skipped by `getSettings`), and the new test fails with `expected undefined to be 'gmail'`. (`npm run typecheck` would also flag `shortcutScheme` as an unknown property of `Partial<Settings>` — that is the point.)

- [ ] Implement in `src/shared/settings.ts`:

  1. Add to the `Settings` interface, after `appLanguage: AppLanguage`:

```ts
  shortcutScheme: ShortcutScheme
```

  2. Add to `DEFAULT_SETTINGS`, after `appLanguage: 'en',`:

```ts
  shortcutScheme: 'gmail',
```

- [ ] Run the store tests; green:

```bash
npx vitest run tests/settings-store.test.ts
```

- [ ] Wire the scheme into `src/renderer/src/App.tsx`. Two edits:

  1. In the `routeShortcut` call inside `handleKeyDown`, replace

```ts
          // Task 4 (shortcutScheme setting) replaces this literal with the
          // persisted ctx.settings.shortcutScheme.
          scheme: 'gmail',
```

with:

```ts
          scheme: ctx.settings.shortcutScheme,
```

  2. Add an effect directly after the shortcuts `useEffect` (the one ending in `}, [])` that removes the keydown listener):

```ts
  // A pending sequence prefix must not survive a scheme switch (spec edge
  // case): the prefix chord may mean something entirely different — or
  // nothing — in the other scheme.
  useEffect(() => {
    pendingRef.current = null
  }, [settings.shortcutScheme])
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/shared/settings.ts src/renderer/src/App.tsx tests/settings-store.test.ts
git commit -m "feat: add the shortcutScheme setting and wire it into routing"
```

---

### Task 5: Settings → App dropdown row for the scheme

Add a "Shortcut scheme" `<select>` row to the App tab, directly under the existing "Keyboard shortcuts" toggle, following the exact pattern of the `appLanguage` row. This task has no pure-function surface (React component, vitest is node-only), so its verification is typecheck (which also enforces en/nl key parity via `Record<keyof typeof en, string>`) plus the full suite.

**Files:**

- Modify: `src/renderer/src/components/settings/AppTab.tsx`
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`

**Interfaces:**

- Consumes:
  - `settings.shortcutScheme: ShortcutScheme` and `onChange: (partial: Partial<Settings>) => void` — both already flow into `AppTab` via its existing props (Task 4 added the field).
  - `type ShortcutScheme` from `src/shared/settings.ts` (Task 1).
  - `Row`, `selectStyle` from `src/renderer/src/components/settings/primitives.tsx`; `useT` from `src/renderer/src/i18n`.
- Produces: the dropdown row; four new i18n keys (`app.scheme.title`, `app.scheme.desc`, `app.scheme.gmail`, `app.scheme.outlook`).

**Steps:**

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, directly after the `'app.shortcuts.desc': 'Enable single-key actions.',` line:

```ts
  'app.scheme.title': 'Shortcut scheme',
  'app.scheme.desc': 'Gmail-style single keys, or classic Outlook key combinations.',
  'app.scheme.gmail': 'Gmail',
  'app.scheme.outlook': 'Outlook (classic)',
```

In `src/renderer/src/i18n/nl.ts`, same position (directly after `'app.shortcuts.desc': 'Acties met één toets inschakelen.',`):

```ts
  'app.scheme.title': 'Sneltoetsschema',
  'app.scheme.desc': 'Losse toetsen in Gmail-stijl, of klassieke Outlook-toetscombinaties.',
  'app.scheme.gmail': 'Gmail',
  'app.scheme.outlook': 'Outlook (klassiek)',
```

- [ ] Run `npm run typecheck` — must stay clean (adding a key to only one locale file fails here; that is the parity guard working).

- [ ] Add the row in `src/renderer/src/components/settings/AppTab.tsx`:

  1. Extend the shared-settings type import on line 1:

```ts
import { type AppLanguage, type NotifClick, type QuietHours, type Settings, type ShortcutScheme } from '../../../../shared/settings'
```

  2. Insert directly after the existing keyboard-shortcuts `<Row ... settings.shortcuts ... />` element (and before `<AboutSection />`):

```tsx
      <Row
        title={t('app.scheme.title')}
        description={t('app.scheme.desc')}
        control={
          <select
            value={settings.shortcutScheme}
            onChange={(e) => onChange({ shortcutScheme: e.target.value as ShortcutScheme })}
            aria-label={t('app.scheme.title')}
            style={selectStyle()}
          >
            <option value="gmail">{t('app.scheme.gmail')}</option>
            <option value="outlook">{t('app.scheme.outlook')}</option>
          </select>
        }
      />
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/components/settings/AppTab.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: add a shortcut scheme dropdown to the app tab"
```

---

### Task 6: Cheat-sheet overlay (`?` / F1), generated from the active binding table

Add an `'openCheatSheet'` action bound to `?` and `F1` in BOTH schemes, pure helpers that turn a binding table into localized, grouped cheat-sheet data (`formatKeys`, `cheatSheetGroups`), a modal `ShortcutCheatSheet` component that owns Escape via capture phase (same pattern as ThreadReader's LabelsMenu: capture listener + `stopPropagation` so App's bubble-phase router never sees the keystroke), and App wiring. Pure tests cover the helpers, the new bindings, and that every binding's `descKey` exists in `en` (nl parity is type-enforced by `nl: Record<keyof typeof en, string>`).

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (action union, two bindings per table, `formatKeys`, `cheatSheetGroups`, `GROUP_LABEL_KEYS`)
- Create: `src/renderer/src/components/ShortcutCheatSheet.tsx`
- Modify: `src/renderer/src/App.tsx` (state, dispatch case, render, import)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`
- Test: Create `tests/shortcut-cheatsheet.test.ts`; extend `tests/shortcuts.test.ts` and `tests/shortcuts-outlook.test.ts`

**Interfaces:**

- Consumes (exact signatures from Tasks 1–4):
  - `gmailBindings: Binding[]`, `outlookBindings: Binding[]`, `bindingsForScheme(scheme: ShortcutScheme): Binding[]`
  - `type Binding`, `type KeyChord`, `type BindingGroup`, `type ShortcutPlatform` from `src/renderer/src/lib/shortcuts.ts`
  - `type TFunction = (key: string, vars?: Record<string, string | number>) => string` from `src/renderer/src/i18n` (import type only — keeps the lib node-testable)
  - `t` (non-reactive translator) and `en` for tests: `import { t } from '../src/renderer/src/i18n'`, `import { en } from '../src/renderer/src/i18n/en'`
  - In App.tsx: `SHORTCUT_PLATFORM: ShortcutPlatform` (Task 1) and `settings.shortcutScheme` (Task 4)
- Produces:
  - `ShortcutAction` union gains `'openCheatSheet'`
  - `export function formatKeys(keys: KeyChord | [KeyChord, KeyChord], platform: ShortcutPlatform, t: TFunction): string`
  - `export interface CheatSheetRow { descKey: string; keys: string }`
  - `export interface CheatSheetGroup { group: BindingGroup; labelKey: string; rows: CheatSheetRow[] }`
  - `export const GROUP_LABEL_KEYS: Record<BindingGroup, string>`
  - `export function cheatSheetGroups(bindings: Binding[], platform: ShortcutPlatform, t: TFunction): CheatSheetGroup[]`
  - `export function ShortcutCheatSheet(props: { scheme: ShortcutScheme; platform: ShortcutPlatform; onClose: () => void }): JSX.Element` in `src/renderer/src/components/ShortcutCheatSheet.tsx`

**Steps:**

- [ ] Add routing tests for the new action. Append to `tests/shortcuts.test.ts`:

```ts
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
```

And append to `tests/shortcuts-outlook.test.ts`:

```ts
test('? and F1 open the cheat sheet in the outlook scheme too', () => {
  expect(route({ key: '?', shiftKey: true })).toBe('openCheatSheet')
  expect(route({ key: 'F1' })).toBe('openCheatSheet')
})
```

- [ ] Write the failing pure-helper test `tests/shortcut-cheatsheet.test.ts`:

```ts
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

test('cheatSheetGroups covers every binding of both real tables', () => {
  for (const table of [gmailBindings, outlookBindings]) {
    const rowCount = cheatSheetGroups(table, 'linux', t)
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
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/shortcut-cheatsheet.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
```

Expected: `tests/shortcut-cheatsheet.test.ts` fails with `SyntaxError: ... does not provide an export named 'GROUP_LABEL_KEYS'` (or `cheatSheetGroups`); the appended routing tests fail with `expected null to be 'openCheatSheet'`.

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Add the type-only translator import next to the existing import:

```ts
import type { TFunction } from '../i18n'
```

  2. Extend the action union with a new final member:

```ts
  | 'openCheatSheet'
```

  3. Append two bindings to the END of `gmailBindings` AND the END of `outlookBindings` (identical entries in both):

```ts
  { keys: { key: '?' }, action: 'openCheatSheet', descKey: 'shortcuts.action.openCheatSheet', group: 'actions' },
  { keys: { key: 'F1' }, action: 'openCheatSheet', descKey: 'shortcuts.action.openCheatSheet', group: 'actions' },
```

  4. Add the cheat-sheet helpers at the end of the file:

```ts
// ---------------------------------------------------------------------------
// Cheat-sheet presentation (pure; the overlay component just renders this).

const KEY_LABELS: Record<string, string> = {
  Escape: 'Esc',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ' ': 'Space',
}

function chordLabel(chord: KeyChord, platform: ShortcutPlatform): string {
  const base = KEY_LABELS[chord.key] ?? (chord.key.length === 1 ? chord.key.toUpperCase() : chord.key)
  const shift = chord.shift ? 'Shift+' : ''
  const mod = chord.ctrl ? (platform === 'mac' ? '⌘' : 'Ctrl+') : ''
  return mod + shift + base
}

/** Human-readable key label(s) for a binding: 'Ctrl+N', 'Esc', 'G then I'. */
export function formatKeys(keys: KeyChord | [KeyChord, KeyChord], platform: ShortcutPlatform, t: TFunction): string {
  if (Array.isArray(keys)) {
    return t('shortcuts.then', { first: chordLabel(keys[0], platform), second: chordLabel(keys[1], platform) })
  }
  return chordLabel(keys, platform)
}

export interface CheatSheetRow {
  descKey: string
  /** Already-formatted key label(s); alternatives joined with ' / '. */
  keys: string
}

export interface CheatSheetGroup {
  group: BindingGroup
  labelKey: string
  rows: CheatSheetRow[]
}

export const GROUP_LABEL_KEYS: Record<BindingGroup, string> = {
  compose: 'shortcuts.group.compose',
  navigation: 'shortcuts.group.navigation',
  actions: 'shortcuts.group.actions',
  selection: 'shortcuts.group.selection',
}

const GROUP_ORDER: BindingGroup[] = ['compose', 'navigation', 'actions', 'selection']

/**
 * Turns a binding table into grouped, localized cheat-sheet data. Groups keep
 * a fixed order and vanish when empty; bindings sharing a descKey (e.g.
 * outlook's Delete and Ctrl+D → trash) merge into one row.
 */
export function cheatSheetGroups(bindings: Binding[], platform: ShortcutPlatform, t: TFunction): CheatSheetGroup[] {
  const groups: CheatSheetGroup[] = []
  for (const group of GROUP_ORDER) {
    const rows: CheatSheetRow[] = []
    for (const b of bindings) {
      if (b.group !== group) continue
      const formatted = formatKeys(b.keys, platform, t)
      const existing = rows.find((r) => r.descKey === b.descKey)
      if (existing) existing.keys += ' / ' + formatted
      else rows.push({ descKey: b.descKey, keys: formatted })
    }
    if (rows.length > 0) groups.push({ group, labelKey: GROUP_LABEL_KEYS[group], rows })
  }
  return groups
}
```

  5. Add the i18n keys. In `src/renderer/src/i18n/en.ts`, extend the `// --- keyboard shortcuts ---` section (added in Task 1):

```ts
  'shortcuts.action.openCheatSheet': 'Show keyboard shortcuts',
  'shortcuts.sheet.title': 'Keyboard shortcuts',
  'shortcuts.then': '{first} then {second}',
  'shortcuts.group.compose': 'Compose',
  'shortcuts.group.navigation': 'Navigation',
  'shortcuts.group.actions': 'Actions',
  'shortcuts.group.selection': 'Selection',
```

In `src/renderer/src/i18n/nl.ts`, same position:

```ts
  'shortcuts.action.openCheatSheet': 'Sneltoetsen tonen',
  'shortcuts.sheet.title': 'Sneltoetsen',
  'shortcuts.then': '{first} daarna {second}',
  'shortcuts.group.compose': 'Opstellen',
  'shortcuts.group.navigation': 'Navigatie',
  'shortcuts.group.actions': 'Acties',
  'shortcuts.group.selection': 'Selectie',
```

- [ ] Run the pure tests; green:

```bash
npx vitest run tests/shortcut-cheatsheet.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
```

- [ ] Create `src/renderer/src/components/ShortcutCheatSheet.tsx`:

```tsx
import { useEffect } from 'react'
import type { ShortcutScheme } from '../../../shared/settings'
import { useT } from '../i18n'
import { bindingsForScheme, cheatSheetGroups, type ShortcutPlatform } from '../lib/shortcuts'

// Modal listing the ACTIVE scheme's bindings, generated straight from the
// binding table (single source of truth — a new binding shows up here for
// free). Owns Escape via capture phase + stopPropagation (same pattern as
// ThreadReader's LabelsMenu) so App's bubble-phase shortcut router never sees
// the keystroke and can't also close the open thread on the same press.
export function ShortcutCheatSheet({
  scheme,
  platform,
  onClose,
}: {
  scheme: ShortcutScheme
  platform: ShortcutPlatform
  onClose: () => void
}) {
  const t = useT()

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  const groups = cheatSheetGroups(bindingsForScheme(scheme), platform, t)

  return (
    <div className="fixed inset-0 z-30 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('shortcuts.sheet.title')}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[80vh] w-[560px] overflow-y-auto rounded-2xl p-6"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 style={{ fontSize: 16, fontWeight: 600 }}>{t('shortcuts.sheet.title')}</h2>
          <button
            type="button"
            aria-label={t('common.close')}
            onClick={onClose}
            className="rounded-full px-2 py-1 text-[var(--text-2)] hover:bg-[var(--hover)]"
          >
            ✕
          </button>
        </div>
        {groups.map((g) => (
          <div key={g.group} className="mb-4">
            <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-2)', textTransform: 'uppercase', letterSpacing: '.04em', marginBottom: 6 }}>
              {t(g.labelKey)}
            </div>
            {g.rows.map((row) => (
              <div key={row.descKey} className="flex items-center justify-between py-1.5" style={{ borderTop: '1px solid var(--hairline)' }}>
                <span style={{ fontSize: 13 }}>{t(row.descKey)}</span>
                <kbd
                  style={{
                    fontSize: 12,
                    fontFamily: 'inherit',
                    color: 'var(--text-2)',
                    background: 'var(--hover)',
                    borderRadius: 6,
                    padding: '2px 8px',
                  }}
                >
                  {row.keys}
                </kbd>
              </div>
            ))}
          </div>
        ))}
      </div>
    </div>
  )
}
```

- [ ] Wire it into `src/renderer/src/App.tsx`. Four edits:

  1. Add the component import next to the other component imports:

```ts
import { ShortcutCheatSheet } from './components/ShortcutCheatSheet'
```

  2. Add state directly after the `const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS)` line:

```ts
  const [cheatSheetOpen, setCheatSheetOpen] = useState(false)
```

  3. Add a dispatch case in the `switch (result.action)` block, after the `case 'clearSearch':` case (`setCheatSheetOpen` is a stable setState — no ref threading needed):

```ts
        case 'openCheatSheet':
          setCheatSheetOpen(true)
          break
```

  4. Render the overlay directly after the `{managingLabels && ( <LabelManager ... /> )}` block near the end of the component's JSX:

```tsx
      {cheatSheetOpen && (
        <ShortcutCheatSheet
          scheme={settings.shortcutScheme}
          platform={SHORTCUT_PLATFORM}
          onClose={() => setCheatSheetOpen(false)}
        />
      )}
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/components/ShortcutCheatSheet.tsx src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcut-cheatsheet.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
git commit -m "feat: add a keyboard shortcut cheat-sheet overlay"
```

---

## Final verification (after Task 6)

- [ ] `npm run typecheck` — clean.
- [ ] `npm test` — full suite green.
- [ ] Spec cross-check against Wave 1: table-driven engine ✔, sequences with injected `now` + 1500 ms timeout + cancel ✔, per-scheme chord policy + Ctrl+Q/Ctrl+W guard ✔, `shortcutScheme` setting (default `'gmail'`, migration-by-default-fallback, round-trip test) ✔, Settings → App dropdown (en+nl) ✔, both schemes cover the ten actions ✔, cheat sheet from the active table with `?`/F1, grouped + localized, capture-phase Escape ✔, pending cleared on scheme switch, timeout, and any routed action ✔, suppression semantics untouched ✔.
- [ ] Optional manual smoke (not automatable in node vitest): launch the app, confirm `c` still composes, switch the scheme to Outlook in Settings → App, confirm Ctrl+N composes and `c` no longer does, press `?` for the cheat sheet, Esc closes it without closing the open thread.

## Notes / deliberate deviations from the spec text

- `Binding` gains a `group: BindingGroup` field beyond the spec's sketch — the spec requires the cheat sheet to be "grouped (Compose / Actions / Navigation / Selection)" and generated from the table, so the grouping must live in the table.
- `RouteResult` carries `preventDefault: boolean` beyond the spec's `{ action, pending }` sketch — the outlook scheme must claim listed chords and let unlisted ones fall through, and a sequence prefix (e.g. Wave 2's Ctrl+Y) must be claimed even though it produces no action yet; only the pure router can decide that, so it tells the caller explicitly.
- Wave 1's F3-for-search and the Ctrl+Q/Ctrl+U/Ctrl+F/Ctrl+Shift+R/Ctrl+Y outlook chords named in the spec's chord-policy paragraph are Wave-2 bindings (they map to reply-all/forward/read-unread/folder-jump actions not in Wave 1's ten); Wave 1 ships the policy mechanisms (allowlist claiming, reserved-chord guard, chord prefixes) fully tested so those bindings are pure table additions later.
