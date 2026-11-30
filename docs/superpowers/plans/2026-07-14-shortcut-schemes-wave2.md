# Shortcut Schemes Wave 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Wave 2 of the approved shortcut-schemes spec (`docs/superpowers/specs/2026-07-14-shortcut-schemes-design.md`) — parity bindings for capabilities the app already has handlers/UI for: reply all (`a` / Ctrl+Shift+R), forward (`f` / Ctrl+F), mark read/unread (Shift+I / Shift+U / Ctrl+Q / Ctrl+U), go-to-folder sequences (`g` then i/s/b/t/d/a; Ctrl+Y then the same letters; Ctrl+Shift+I → Inbox), F3 → search, snooze (`b`), undo send (`z` / Ctrl+Z), select conversation / select all (`x`, `*` then a/n/r/u; Ctrl+Space, Ctrl+A), labels menu (`l`), and archive-and-advance (`[` / `]`). All of these are pure additions to the Wave-1 binding tables plus App.tsx dispatch wiring; the engine (`routeWithBindings`, sequences, per-scheme chord policy, reserved-chord guard, cheat-sheet generation) ships in Wave 1 and is **not** modified structurally — except one Wave-1-review fix (mac chord-label ordering) and one presentation rule (reserved chords hidden from the cheat sheet). The spec's "Next/prev message in thread" row (`n`/`p`, Ctrl+./Ctrl+,) is **excluded**: ThreadReader renders every message fully expanded and has no expand/collapse state or handler, so it fails the wave-2 "existing capability" criterion and is bumped to Wave 3. Wave 3 (spam, mute, important, delete forever, move-to, print, sync now, next/prev message) is a separate plan.

**Architecture:** `src/renderer/src/lib/shortcuts.ts` stays a pure, node-testable module; every new action is (a) a member of the `ShortcutAction` union, (b) one or more `Binding` rows in `gmailBindings`/`outlookBindings` (tuple rows for sequences), (c) a `descKey` in en+nl, and (d) a `case` in App.tsx's `handleKeyDown` switch dispatching to an existing App handler through `shortcutCtxRef`. Two new `ShortcutUiState` fields carry context the new guards need: `hasSelection` (thread-list multi-select is non-empty) and `canUndo` (an outbox entry is inside its undo-send window). Two small pure helpers move logic out of App so it stays TDD-able: `selectWhere` (star-select filters) joins `nextSelection` in `lib/selection.ts`, and `undoTarget` (which outbox row "undo send" cancels) lands in `lib/undoSend.ts`; `snoozePresets` is extracted from ThreadList into `lib/snoozePresets.ts` (with an injected clock) so the `b` shortcut and the row-hover menu share one source of truth. The labels menu opens via a numeric signal prop threaded App → ThreadReader → last message's LabelsMenu (the menu is a private per-message component; a counter bump is the minimal cross-tree "open now" channel).

**Tech Stack:** Electron + React + TypeScript; vitest (node environment, pure-function tests only — no DOM/jsdom); i18n via `src/renderer/src/i18n` (`en.ts` + `nl.ts`, nl key-parity type-enforced).

## Global Constraints

- **This plan executes in a worktree stacked on Wave 1.** Base branch: `wt/shortcut-schemes-wave1` (currently at `d5216d3 fix: suppress shortcuts behind overlays and settings view`), NOT `feature/postbox-shell`. Before Task 1, re-read `src/renderer/src/lib/shortcuts.ts` in the worktree — review fixes may have landed on the wave-1 branch after this plan was written; if signatures moved, follow the file, not this plan's copies.
- TDD strictly: every behavior lands as a failing test first, then the minimal implementation. (Exception: Task 2's regression pins pass immediately by design — they pin current behavior so every later task's table additions are born guarded.)
- Commit style is type-only Conventional Commits, imperative, <72 chars, NO Co-authored-by trailer.
- All user-facing strings via i18n en+nl per `.claude/skills/localizing-ui-strings/SKILL.md` (informal-"je" Dutch, keys in BOTH `en.ts` and `nl.ts`, same section position — extend the existing `// --- keyboard shortcuts ---` section).
- vitest node env — never test React components; test the pure helpers and binding tables they consume.
- `npm run typecheck` and `npm test` must pass at every commit. Every existing test survives; the only permitted edits to existing test files are (a) adding new required `ShortcutUiState` fields to fixture literals, (b) the deliberate, called-out updates in Tasks 3 and 6 (unlisted-chord key list; cheat-sheet coverage platform) whose reasons are stated inline.
- **overlayOpen gates everything new.** The engine already checks it before all matching loops; Task 2 adds a table-driven sweep so every binding added later is automatically proven inert behind an overlay.
- **`when` guards never claim.** A listed chord whose guard fails must fall through unclaimed (`preventDefault: false`) — that is existing loop behavior; Task 3 pins it with an explicit test (Ctrl+F with no open thread).
- **Delete/Shift+Delete ordering discipline (Wave-3 compatibility):** the outlook `{ key: 'Delete' }` trash binding declares no `shift`, so it matches Shift+Delete too. Wave 3's delete-forever binding `{ key: 'Delete', shift: true }` must be inserted ABOVE it and win by first-match order. No Wave-2 task may add a Delete-key binding or reorder the existing ones; Task 3 adds the guarding comment to the table.
- Approved Outlook ctrl-chord overrides (spec §chord policy + wave-2 table) are the ONLY ctrl chords `outlookBindings` may contain: Ctrl+N, Ctrl+E, Ctrl+R, Ctrl+Shift+R, Ctrl+F, Ctrl+Q, Ctrl+U, Ctrl+D, Ctrl+Y, Ctrl+Z, Ctrl+Space, Ctrl+A, Ctrl+Shift+I. Task 2's allowlist test enforces this.

---

### Task 1: Fix mac chord labels — Shift renders before the command glyph

Wave-1 review note: `chordLabel` renders `mod + shift + base`, which yields `⌘Shift+R` on mac — modifier order is wrong for macOS convention (shift precedes the command key: `Shift+⌘R`). This must land before Task 3 binds Ctrl+Shift+R, or the cheat sheet ships a wrong label.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (`chordLabel` only)
- Test: extend `tests/shortcut-cheatsheet.test.ts`

**Interfaces:**

- Consumes (unchanged): `formatKeys(keys: KeyChord | [KeyChord, KeyChord], platform: ShortcutPlatform, t: TFunction): string`; the module-private `chordLabel(chord: KeyChord, platform: ShortcutPlatform): string`.
- Produces: no signature change — only the mac ordering inside `chordLabel`.

**Steps:**

- [ ] Append to `tests/shortcut-cheatsheet.test.ts`, after the `'formatKeys renders CmdOrCtrl per platform'` test:

```ts
test('formatKeys puts Shift before the command glyph on mac, after Ctrl elsewhere', () => {
  expect(formatKeys({ key: 'R', ctrl: true, shift: true }, 'mac', t)).toBe('Shift+⌘R')
  expect(formatKeys({ key: 'R', ctrl: true, shift: true }, 'windows', t)).toBe('Ctrl+Shift+R')
  expect(formatKeys({ key: 'R', ctrl: true, shift: true }, 'linux', t)).toBe('Ctrl+Shift+R')
  // Shift-only chords are unaffected on every platform.
  expect(formatKeys({ key: 'I', shift: true }, 'mac', t)).toBe('Shift+I')
})
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/shortcut-cheatsheet.test.ts
```

Expected: the new test fails with `expected '⌘Shift+R' to be 'Shift+⌘R'`; every other test stays green.

- [ ] Replace the body of `chordLabel` in `src/renderer/src/lib/shortcuts.ts`:

```ts
function chordLabel(chord: KeyChord, platform: ShortcutPlatform): string {
  const base = KEY_LABELS[chord.key] ?? (chord.key.length === 1 ? chord.key.toUpperCase() : chord.key)
  const shift = chord.shift ? 'Shift+' : ''
  const mod = chord.ctrl ? (platform === 'mac' ? '⌘' : 'Ctrl+') : ''
  // macOS convention orders shift before the command key (⇧⌘R); on
  // windows/linux Ctrl comes first (Ctrl+Shift+R).
  return platform === 'mac' ? shift + mod + base : mod + shift + base
}
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcut-cheatsheet.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts tests/shortcut-cheatsheet.test.ts
git commit -m "fix: order shift before cmd in mac chord labels"
```

---

### Task 2: Regression pins — chord allowlist, platform default, overlay sweep

Three engine-policy tests that pass immediately against the Wave-1 tables and then guard every table addition Tasks 3–10 make: (1) every ctrl chord in `outlookBindings` is on the spec's approved override list; (2) `detectPlatform` defaults unknown platforms to `'windows'` — the platform where Ctrl+Q (bound to markRead in Task 6) is claimable, so the default's consequence is pinned; (3) a table-driven sweep proving `overlayOpen` suppresses every binding of both tables — singles, sequence prefixes, and completions.

**Files:**

- Test: Create `tests/shortcut-guards.test.ts`

**Interfaces:**

- Consumes (Wave-1 exports, unchanged): `detectPlatform`, `gmailBindings`, `outlookBindings`, `routeWithBindings`, `type Binding`, `type KeyChord`, `type PendingPrefix`, `type ShortcutInput`, `type ShortcutUiState`.
- Produces: the test file only. No source change.

**Steps:**

- [ ] Create `tests/shortcut-guards.test.ts`:

```ts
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
// jump, undo, select conversation, select all, jump-to-inbox. Any new
// ctrl-chord in outlookBindings must first be approved in the spec and then
// added here — this test is the tripwire.
const APPROVED_OUTLOOK_CTRL_KEYS = new Set(['n', 'e', 'r', 'R', 'f', 'q', 'u', 'd', 'y', 'z', ' ', 'a', 'I'])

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
```

- [ ] Run it — all four tests pass immediately (they pin current behavior; that is the point):

```bash
npx vitest run tests/shortcut-guards.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add tests/shortcut-guards.test.ts
git commit -m "test: pin outlook chord allowlist and overlay suppression"
```

---

### Task 3: Reply all + forward

`a` / Ctrl+Shift+R → replyAll, `f` / Ctrl+F → forward. Both dispatch to existing App handlers: `reply(msg: MessageRow, all: boolean)` (App.tsx, same handler the Wave-1 `reply` case uses with `all=false`) and `forward(msg: MessageRow)`. Ctrl+F is classic Outlook's famous trap — deliberately forward, not find (spec-approved override). This task also makes the one-time edits to `tests/shortcuts-outlook.test.ts` that Wave 2 forces: the unlisted-chord fall-through test currently iterates `['f', 'p', 'a', 'z']`, and Wave 2 claims Ctrl+F (here), Ctrl+A (Task 5), and Ctrl+Z (Task 8) — replace the list ONCE with keys that stay unlisted through all of Wave 2. And it adds the Wave-3 Delete-ordering comment while the outlook table is open.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (action union + 2 bindings per table + one comment)
- Modify: `src/renderer/src/App.tsx` (ctx gains `forward`; two switch cases)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (2 keys)
- Test: extend `tests/shortcuts.test.ts`, `tests/shortcuts-outlook.test.ts`

**Interfaces:**

- Consumes (real, current App.tsx handlers — verified against source):
  - `const reply = (msg: MessageRow, all: boolean) => { … openComposer(replyDraft(msg, openedThread.thread, selectedAccount.email, all)) }` — already in `shortcutCtxRef`.
  - `const forward = (msg: MessageRow) => withAccount(async (accountId) => { …; openComposer({ ...forwardSeed(msg), attachments }) })` — NOT yet in `shortcutCtxRef`; this task adds it.
- Produces: `ShortcutAction` gains `'replyAll' | 'forward'`; two bindings per table; `shortcuts.action.replyAll` / `shortcuts.action.forward` i18n keys.

**Steps:**

- [ ] Append to `tests/shortcuts.test.ts`:

```ts
// --- wave 2: reply all + forward ---

test('a replies to all on the open thread', () => {
  expect(route({ key: 'a', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('replyAll')
  expect(route({ key: 'a' })).toBeNull()
})

test('f forwards the open thread', () => {
  expect(route({ key: 'f', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('forward')
  expect(route({ key: 'f' })).toBeNull()
})
```

- [ ] Append to `tests/shortcuts-outlook.test.ts`:

```ts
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
```

- [ ] In `tests/shortcuts-outlook.test.ts`, update the existing unlisted-chord test — Wave 2 claims Ctrl+F/Ctrl+A/Ctrl+Z, so the iterated keys move to chords that stay unlisted through Wave 2 (Ctrl+P becomes print in Wave 3 and will move again then):

Replace:

```ts
test('outlook scheme lets unlisted chords fall through unclaimed', () => {
  for (const key of ['f', 'p', 'a', 'z']) {
```

with:

```ts
test('outlook scheme lets unlisted chords fall through unclaimed', () => {
  // f/a/z were claimed by wave 2 (forward, select all, undo); these four stay
  // unlisted until wave 3 revisits p (print).
  for (const key of ['p', 'g', 'b', 'k']) {
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
```

Expected: the four new tests fail with `expected null to be 'replyAll'` / `'forward'`; the edited unlisted-chord test passes.

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Extend the action union (after `| 'openCheatSheet'`):

```ts
  | 'replyAll'
  | 'forward'
```

  2. Append to `gmailBindings` (after the F1 entry):

```ts
  { keys: { key: 'a' }, action: 'replyAll', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.replyAll', group: 'actions' },
  { keys: { key: 'f' }, action: 'forward', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.forward', group: 'actions' },
```

  3. Append to `outlookBindings` (after its F1 entry). Ctrl+Shift+R produces `e.key === 'R'` (uppercase), hence the shifted uppercase chord:

```ts
  { keys: { key: 'R', ctrl: true, shift: true }, action: 'replyAll', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.replyAll', group: 'actions' },
  { keys: { key: 'f', ctrl: true }, action: 'forward', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.forward', group: 'actions' },
```

  4. Add the Wave-3 discipline comment directly ABOVE the existing `{ keys: { key: 'Delete' }, action: 'trash', … }` line in `outlookBindings`:

```ts
  // Wave-3 discipline: Shift+Delete (delete forever) must be INSERTED ABOVE
  // this unshifted Delete binding — `shift` is unspecified here so it matches
  // shifted presses too, and first-match order is what disambiguates.
```

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, directly after the `'shortcuts.action.openCheatSheet': 'Show keyboard shortcuts',` line:

```ts
  'shortcuts.action.replyAll': 'Reply all',
  'shortcuts.action.forward': 'Forward',
```

In `src/renderer/src/i18n/nl.ts`, same position (directly after `'shortcuts.action.openCheatSheet': 'Sneltoetsen tonen',`):

```ts
  'shortcuts.action.replyAll': 'Allen beantwoorden',
  'shortcuts.action.forward': 'Doorsturen',
```

- [ ] Wire `src/renderer/src/App.tsx`. Three edits:

  1. Add `forward,` to BOTH `shortcutCtxRef` object literals (the initial `useRef({ … })` value and the `shortcutCtxRef.current = { … }` assignment), directly after the existing `reply,` line in each.

  2. Add two cases to the `switch (result.action)` block, directly after the existing `case 'reply': { … }` block (same last-message convention as the reply case):

```ts
        case 'replyAll': {
          const msgs = ctx.openedThread?.messages
          const lastMsg = msgs && msgs.length > 0 ? msgs[msgs.length - 1] : null
          if (lastMsg) ctx.reply(lastMsg, true)
          break
        }
        case 'forward': {
          const msgs = ctx.openedThread?.messages
          const lastMsg = msgs && msgs.length > 0 ? msgs[msgs.length - 1] : null
          if (lastMsg) ctx.forward(lastMsg)
          break
        }
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-guards.test.ts tests/shortcut-cheatsheet.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
git commit -m "feat: add reply all and forward shortcuts"
```

---

### Task 4: Go-to-folder sequences (`g` then …, Ctrl+Y then …, Ctrl+Shift+I, F3)

Six navigation actions dispatching to the real navigation handler `selectView(v: View)` (the spec's table says `setView`, but `setView` is the raw state setter; `selectView` is the handler that also resets pagination, closes the reader, loads the view, and triggers label/draft refreshes — the plan follows reality). Folder mapping follows the app's actual views: Starred/Sent are `{ kind: 'label' }` views over the STARRED/SENT system labels, and Gmail's "All mail" (`g` then `a`) maps to the app's Archive view (`labelId: 'ARCHIVE'` — the sidebar comment says Archive "replaces All Mail"). Outlook gets the same six letters behind the Ctrl+Y prefix, plus the direct Ctrl+Shift+I → Inbox chord, plus F3 → focusSearch (the last Wave-1 leftover from the spec's chord-policy list). Note: Ctrl+Shift+I is also Chromium's DevTools chord in dev builds — DevTools shortcuts are handled at browser level before page keydown, so claiming it here cannot block DevTools; in production builds there is no conflict at all.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (action union + 6 gmail tuples + 6 outlook tuples + 2 outlook singles)
- Modify: `src/renderer/src/App.tsx` (ctx gains `selectView`; six switch cases)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (6 keys)
- Test: extend `tests/shortcuts.test.ts`, `tests/shortcuts-outlook.test.ts`

**Interfaces:**

- Consumes (real App.tsx):
  - `const selectView = (v: View) => { … setView(v); setOpenedThread(null); setPage(0); loadView(accountId, v, 0); … }`
  - `export type View = { kind: 'inbox' } | { kind: 'label'; labelId: string; labelName: string } | { kind: 'search'; query: string } | { kind: 'drafts' } | { kind: 'snoozed' } | { kind: 'settings' }` (App.tsx)
  - i18n folder names: `folder.starred` / `folder.sent` / `folder.archive` (existing keys; `labelName` is display text, so it is localized at dispatch time with the component's `t` — the same closure `t` the listener already uses for `folderChipFor`).
- Produces: `ShortcutAction` gains `'gotoInbox' | 'gotoStarred' | 'gotoSnoozed' | 'gotoSent' | 'gotoDrafts' | 'gotoAll'`; six `shortcuts.action.goto*` i18n keys.

**Steps:**

- [ ] Append to `tests/shortcuts.test.ts` (the `ShortcutAction` type is already imported there):

```ts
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
```

- [ ] Append to `tests/shortcuts-outlook.test.ts` (add `type ShortcutAction` to its import list from `../src/renderer/src/lib/shortcuts` if not present):

```ts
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
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
```

Expected: `'g starts a pending goto prefix'` fails with `expected { action: null, pending: null, preventDefault: false } to deeply equal { …, pending: { prefix: { key: 'g' }, … }, preventDefault: true }`; the completion/Ctrl+Y/Ctrl+Shift+I/F3 tests fail with null actions.

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Extend the action union:

```ts
  | 'gotoInbox'
  | 'gotoStarred'
  | 'gotoSnoozed'
  | 'gotoSent'
  | 'gotoDrafts'
  | 'gotoAll'
```

  2. Append to `gmailBindings`:

```ts
  // Go-to-folder sequences. Gmail's "all mail" (g then a) maps to the app's
  // Archive view — the sidebar's ARCHIVE view replaces All Mail here.
  { keys: [{ key: 'g' }, { key: 'i' }], action: 'gotoInbox', descKey: 'shortcuts.action.gotoInbox', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 's' }], action: 'gotoStarred', descKey: 'shortcuts.action.gotoStarred', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 'b' }], action: 'gotoSnoozed', descKey: 'shortcuts.action.gotoSnoozed', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 't' }], action: 'gotoSent', descKey: 'shortcuts.action.gotoSent', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 'd' }], action: 'gotoDrafts', descKey: 'shortcuts.action.gotoDrafts', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 'a' }], action: 'gotoAll', descKey: 'shortcuts.action.gotoAll', group: 'navigation' },
```

  3. Append to `outlookBindings` (chord prefix — the engine already claims chord prefixes; Wave 1 shipped a synthetic-table test for exactly this shape):

```ts
  // Classic Outlook's Ctrl+Y "go to folder" dialog, flattened into a sequence
  // over the same letters as the gmail scheme. Ctrl+Shift+I is the direct
  // inbox jump; both share a descKey so the cheat sheet merges them.
  { keys: [{ key: 'y', ctrl: true }, { key: 'i' }], action: 'gotoInbox', descKey: 'shortcuts.action.gotoInbox', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 's' }], action: 'gotoStarred', descKey: 'shortcuts.action.gotoStarred', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 'b' }], action: 'gotoSnoozed', descKey: 'shortcuts.action.gotoSnoozed', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 't' }], action: 'gotoSent', descKey: 'shortcuts.action.gotoSent', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 'd' }], action: 'gotoDrafts', descKey: 'shortcuts.action.gotoDrafts', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 'a' }], action: 'gotoAll', descKey: 'shortcuts.action.gotoAll', group: 'navigation' },
  { keys: { key: 'I', ctrl: true, shift: true }, action: 'gotoInbox', descKey: 'shortcuts.action.gotoInbox', group: 'navigation' },
  { keys: { key: 'F3' }, action: 'focusSearch', descKey: 'shortcuts.action.focusSearch', group: 'navigation' },
```

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.forward': 'Forward',`:

```ts
  'shortcuts.action.gotoInbox': 'Go to Inbox',
  'shortcuts.action.gotoStarred': 'Go to Starred',
  'shortcuts.action.gotoSnoozed': 'Go to Snoozed',
  'shortcuts.action.gotoSent': 'Go to Sent',
  'shortcuts.action.gotoDrafts': 'Go to Drafts',
  'shortcuts.action.gotoAll': 'Go to Archive',
```

In `src/renderer/src/i18n/nl.ts`, same position (folder names mirror the existing `folder.*` Dutch entries):

```ts
  'shortcuts.action.gotoInbox': 'Ga naar Postvak IN',
  'shortcuts.action.gotoStarred': 'Ga naar Met ster',
  'shortcuts.action.gotoSnoozed': 'Ga naar Uitgesteld',
  'shortcuts.action.gotoSent': 'Ga naar Verzonden',
  'shortcuts.action.gotoDrafts': 'Ga naar Concepten',
  'shortcuts.action.gotoAll': 'Ga naar Archief',
```

- [ ] Wire `src/renderer/src/App.tsx`:

  1. Add `selectView,` to BOTH `shortcutCtxRef` literals (after `clearSearch,` in each).

  2. Add six cases after the `case 'clearSearch':` case (the closure `t` is the same translator the listener already uses for `folderChipFor`; STARRED/SENT/ARCHIVE views are label views and carry their localized display name, exactly as the sidebar builds them):

```ts
        case 'gotoInbox':
          ctx.selectView({ kind: 'inbox' })
          break
        case 'gotoStarred':
          ctx.selectView({ kind: 'label', labelId: 'STARRED', labelName: t('folder.starred') })
          break
        case 'gotoSnoozed':
          ctx.selectView({ kind: 'snoozed' })
          break
        case 'gotoSent':
          ctx.selectView({ kind: 'label', labelId: 'SENT', labelName: t('folder.sent') })
          break
        case 'gotoDrafts':
          ctx.selectView({ kind: 'drafts' })
          break
        case 'gotoAll':
          ctx.selectView({ kind: 'label', labelId: 'ARCHIVE', labelName: t('folder.archive') })
          break
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-guards.test.ts tests/shortcut-cheatsheet.test.ts && npm run typecheck && npm test
```

(The Task-2 allowlist already approves `y` and `I`; the cheat-sheet coverage test keeps passing because each goto action has its own descKey and the two gotoInbox outlook bindings merge into one row.)

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
git commit -m "feat: add go-to-folder shortcut sequences"
```

---

### Task 5: Selection — `x`, star-select sequences, Ctrl+Space, Ctrl+A (+ `hasSelection` uiState)

Five actions over the thread list's existing multi-select state (`selectedIds` / `anchorId` / `selectThread(threadId, mode)` in App.tsx): `selectThread` toggles the open conversation's row (the app's keyboard cursor IS the open thread — j/k navigate by opening); `selectAll`/`selectNone`/`selectRead`/`selectUnread` set the selection over the current page via a new pure `selectWhere` helper next to `nextSelection`. Gmail: `x` and the `*` prefix sequences; Outlook: Ctrl+Space and Ctrl+A (spec-approved override — outside inputs only, which `inInput` inertness already guarantees). `ShortcutUiState` gains `hasSelection` here — the same task wires it in App and updates every existing test fixture.

**Files:**

- Modify: `src/renderer/src/lib/selection.ts` (add `SelectFilter`, `selectWhere`)
- Modify: `src/renderer/src/lib/shortcuts.ts` (uiState field, action union, bindings)
- Modify: `src/renderer/src/App.tsx` (uiState wiring; ctx gains `selectedIds`, `selectThread`; switch cases)
- Test: extend `tests/selection.test.ts`, `tests/shortcuts.test.ts`, `tests/shortcuts-outlook.test.ts`; fixture updates in `tests/shortcut-sequences.test.ts`, `tests/shortcut-guards.test.ts`

**Interfaces:**

- Consumes (real, current App.tsx):
  - `const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set())`, `const [anchorId, setAnchorId] = useState<string | null>(null)` — stable setters, callable directly from the switch.
  - `const selectThread = useCallback((threadId: string, mode: 'toggle' | 'range') => { … nextSelection({ … }) … }, [])`
  - `ThreadRow.unread: boolean` (shared/types.ts)
- Produces:
  - `export type SelectFilter = 'all' | 'none' | 'read' | 'unread'` and `export function selectWhere(threads: readonly { id: string; unread: boolean }[], filter: SelectFilter): Set<string>` in `src/renderer/src/lib/selection.ts`
  - `ShortcutUiState` gains `hasSelection: boolean`
  - `ShortcutAction` gains `'selectThread' | 'selectAll' | 'selectNone' | 'selectRead' | 'selectUnread'`; five i18n keys; the cheat sheet's `selection` group becomes non-empty for the first time.

**Steps:**

- [ ] Append to `tests/selection.test.ts`:

```ts
// --- selectWhere: the star-select shortcuts (* then a/n/r/u; Ctrl+A) ---

import { selectWhere } from '../src/renderer/src/lib/selection'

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
```

(Move the `import { selectWhere } …` line up to the file's import block when adding — imports live at the top.)

- [ ] Append routing tests to `tests/shortcuts.test.ts`:

```ts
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
```

- [ ] Append to `tests/shortcuts-outlook.test.ts`:

```ts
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
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/selection.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
```

Expected: `tests/selection.test.ts` fails with `SyntaxError: The requested module '.../lib/selection' does not provide an export named 'selectWhere'`; the routing tests fail with null actions.

- [ ] Implement `selectWhere` at the end of `src/renderer/src/lib/selection.ts`:

```ts
/**
 * Bulk select for the star-select shortcuts (* then a/n/r/u; Ctrl+A): the
 * whole visible page, none of it, or its read/unread rows. Pure — the caller
 * (App) passes the current page's rows and stores the returned set.
 */
export type SelectFilter = 'all' | 'none' | 'read' | 'unread'

export function selectWhere(threads: readonly { id: string; unread: boolean }[], filter: SelectFilter): Set<string> {
  switch (filter) {
    case 'all':
      return new Set(threads.map((t) => t.id))
    case 'none':
      return new Set()
    case 'read':
      return new Set(threads.filter((t) => !t.unread).map((t) => t.id))
    case 'unread':
      return new Set(threads.filter((t) => t.unread).map((t) => t.id))
  }
}
```

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Add to `ShortcutUiState`, after the `inSettings` member:

```ts
  /** At least one thread row is selected in the list (bulk-action context). */
  hasSelection: boolean
```

  2. Extend the action union:

```ts
  | 'selectThread'
  | 'selectAll'
  | 'selectNone'
  | 'selectRead'
  | 'selectUnread'
```

  3. Append to `gmailBindings` (`*` is matched on the produced character, like `#` — `shift` stays undeclared so non-US layouts keep working):

```ts
  { keys: { key: 'x' }, action: 'selectThread', when: (ui) => ui.hasOpenThread && !ui.inSettings, descKey: 'shortcuts.action.selectThread', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'a' }], action: 'selectAll', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectAll', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'n' }], action: 'selectNone', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectNone', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'r' }], action: 'selectRead', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectRead', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'u' }], action: 'selectUnread', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectUnread', group: 'selection' },
```

  4. Append to `outlookBindings`:

```ts
  { keys: { key: ' ', ctrl: true }, action: 'selectThread', when: (ui) => ui.hasOpenThread && !ui.inSettings, descKey: 'shortcuts.action.selectThread', group: 'selection' },
  { keys: { key: 'a', ctrl: true }, action: 'selectAll', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectAll', group: 'selection' },
```

- [ ] Update the existing fixtures — `hasSelection` is a new REQUIRED field, so typecheck forces exactly these edits. Add `hasSelection: false,` after the `inSettings: false,` line in:
  - `tests/shortcuts.test.ts` (`baseUiState`)
  - `tests/shortcuts-outlook.test.ts` (`base`)
  - `tests/shortcut-sequences.test.ts` (`ui`)
  - `tests/shortcut-guards.test.ts` (`overlayUi` — use `hasSelection: true,` there; the sweep wants every guard satisfiable)

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.gotoAll': 'Go to Archive',`:

```ts
  'shortcuts.action.selectThread': 'Select conversation',
  'shortcuts.action.selectAll': 'Select all',
  'shortcuts.action.selectNone': 'Deselect all',
  'shortcuts.action.selectRead': 'Select read',
  'shortcuts.action.selectUnread': 'Select unread',
```

In `src/renderer/src/i18n/nl.ts`, same position:

```ts
  'shortcuts.action.selectThread': 'Gesprek selecteren',
  'shortcuts.action.selectAll': 'Alles selecteren',
  'shortcuts.action.selectNone': 'Selectie opheffen',
  'shortcuts.action.selectRead': 'Gelezen selecteren',
  'shortcuts.action.selectUnread': 'Ongelezen selecteren',
```

- [ ] Wire `src/renderer/src/App.tsx`. Four edits:

  1. Extend the selection import: `import { nextSelection, selectWhere } from './lib/selection'`.

  2. Add `selectedIds,` and `selectThread,` to BOTH `shortcutCtxRef` literals (after `labels,` in each).

  3. Add the new uiState field in the `routeShortcut` call, after `inSettings: ctx.view.kind === 'settings',`:

```ts
            hasSelection: ctx.selectedIds.size > 0,
```

  4. Add the cases (after the goto cases; `setSelectedIds`/`setAnchorId` are stable setters, used directly like `setOpenedThread` in the `closeThread` case):

```ts
        case 'selectThread':
          if (ctx.openedThread) ctx.selectThread(ctx.openedThread.thread.id, 'toggle')
          break
        case 'selectAll':
        case 'selectNone':
        case 'selectRead':
        case 'selectUnread': {
          const filter =
            result.action === 'selectAll'
              ? 'all'
              : result.action === 'selectNone'
                ? 'none'
                : result.action === 'selectRead'
                  ? 'read'
                  : 'unread'
          setSelectedIds(selectWhere(ctx.threads, filter))
          // Like the toolbar's select-all: no single acted-on row, no anchor.
          setAnchorId(null)
          break
        }
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/selection.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-sequences.test.ts tests/shortcut-guards.test.ts tests/shortcut-cheatsheet.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/selection.ts src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/selection.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-sequences.test.ts tests/shortcut-guards.test.ts
git commit -m "feat: add selection shortcuts and star-select sequences"
```

---

### Task 6: Mark read / mark unread (+ hide reserved chords from the cheat sheet)

Shift+I / Ctrl+Q → markRead, Shift+U / Ctrl+U → markUnread, over the existing `api.setThreadRead(accountId, threadId, read)` IPC (the spec's named hook — real and verified). markRead is selection-aware through the existing bulk path (`runBulk('markRead')`, the same handler the toolbar button uses) and otherwise targets the open thread; markUnread targets the open thread only (`BulkAction` has no unread member — extending bulk IPC is new work, out of wave-2 scope). Ctrl+Q rides the Wave-1 reserved-chord guard: claimable on windows only, since it shadows app quit on linux/mac — and therefore the cheat sheet must stop showing reserved chords on platforms that reserve them, or the linux sheet would advertise a key that quits the app.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (action union, bindings, reserved filter in `cheatSheetGroups`)
- Modify: `src/renderer/src/App.tsx` (new `markOpenedRead` helper; ctx gains `markOpenedRead`, `runBulk`; two switch cases)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (2 keys)
- Test: extend `tests/shortcuts.test.ts`, `tests/shortcuts-outlook.test.ts`, `tests/shortcut-cheatsheet.test.ts` (incl. one deliberate platform change in the coverage test)

**Interfaces:**

- Consumes (real, current App.tsx):
  - `api.setThreadRead(accountId: number, threadId: string, read: boolean): Promise<void>` — used today by `toggleRead` and by auto-mark-on-open.
  - `const runBulk = (action: BulkAction) => { … api.bulkModify(accountId, ids, action) … }` with `BulkAction = 'archive' | 'trash' | 'markRead'` (shared/types.ts).
  - `const withAccount = (fn: (accountId: number) => Promise<void>) => …`
  - Module-private `isReservedChord(chord: KeyChord, platform: ShortcutPlatform): boolean` (same file as `cheatSheetGroups`).
- Produces: `ShortcutAction` gains `'markRead' | 'markUnread'`; `cheatSheetGroups` skips bindings containing a platform-reserved chord; `const markOpenedRead = (read: boolean) => void` in App.

**Steps:**

- [ ] Append to `tests/shortcuts.test.ts`:

```ts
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
```

- [ ] Append to `tests/shortcuts-outlook.test.ts` (note the helper's default platform is `'linux'`, so the windows case passes `platform` explicitly):

```ts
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
```

- [ ] Append to `tests/shortcut-cheatsheet.test.ts`:

```ts
test('reserved chords are hidden from the cheat sheet on platforms that reserve them', () => {
  const linuxKeys = cheatSheetGroups(outlookBindings, 'linux', t).flatMap((g) => g.rows.map((r) => r.keys))
  expect(linuxKeys.some((k) => k.includes('Ctrl+Q'))).toBe(false)
  const windowsKeys = cheatSheetGroups(outlookBindings, 'windows', t).flatMap((g) => g.rows.map((r) => r.keys))
  expect(windowsKeys.some((k) => k.includes('Ctrl+Q'))).toBe(true)
})
```

- [ ] In `tests/shortcut-cheatsheet.test.ts`, update the coverage test `'cheatSheetGroups covers every binding of both real tables'` — on linux the outlook markRead row (whose only chord is the reserved Ctrl+Q) is now deliberately absent, so the every-descKey invariant holds on windows, where nothing is reserved. Replace:

```ts
    const rowCount = cheatSheetGroups(table, 'linux', t)
```

with:

```ts
    // 'windows' reserves no chord, so every distinct descKey must surface.
    const rowCount = cheatSheetGroups(table, 'windows', t)
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-cheatsheet.test.ts
```

Expected: markRead/markUnread routing tests fail with null actions; the reserved-hiding test fails on the windows half (`expected false to be true` — Ctrl+Q not in the table yet).

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Extend the action union:

```ts
  | 'markRead'
  | 'markUnread'
```

  2. Append to `gmailBindings` (shifted letters produce uppercase `e.key`, hence `'I'`/`'U'` with `shift: true`):

```ts
  { keys: { key: 'I', shift: true }, action: 'markRead', when: (ui) => ui.hasSelection || ui.hasOpenThread, descKey: 'shortcuts.action.markRead', group: 'actions' },
  { keys: { key: 'U', shift: true }, action: 'markUnread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markUnread', group: 'actions' },
```

  3. Append to `outlookBindings` (Ctrl+Q is skipped by `isReservedChord` off windows — the binding is listed; the engine guard decides claimability per platform):

```ts
  { keys: { key: 'q', ctrl: true }, action: 'markRead', when: (ui) => ui.hasSelection || ui.hasOpenThread, descKey: 'shortcuts.action.markRead', group: 'actions' },
  { keys: { key: 'u', ctrl: true }, action: 'markUnread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markUnread', group: 'actions' },
```

  4. In `cheatSheetGroups`, hide bindings the platform cannot fire. Replace the inner loop's first two lines:

```ts
    for (const b of bindings) {
      if (b.group !== group) continue
```

with:

```ts
    for (const b of bindings) {
      if (b.group !== group) continue
      // A binding whose chord is reserved on this platform can never fire
      // there (e.g. Ctrl+Q off windows) — showing it would advertise a key
      // that quits the app instead.
      const chords = Array.isArray(b.keys) ? b.keys : [b.keys]
      if (chords.some((c) => isReservedChord(c, platform))) continue
```

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.selectUnread': 'Select unread',`:

```ts
  'shortcuts.action.markRead': 'Mark as read',
  'shortcuts.action.markUnread': 'Mark as unread',
```

In `src/renderer/src/i18n/nl.ts`, same position:

```ts
  'shortcuts.action.markRead': 'Markeren als gelezen',
  'shortcuts.action.markUnread': 'Markeren als ongelezen',
```

- [ ] Wire `src/renderer/src/App.tsx`. Three edits:

  1. Add the helper directly after the existing `toggleRead` definition:

```ts
  // Shortcut target for Shift+I / Shift+U (Ctrl+Q / Ctrl+U): explicit
  // read-state on the OPEN thread, unlike toggleRead's row-hover flip.
  const markOpenedRead = (read: boolean) => {
    const threadId = openedThread?.thread.id
    if (threadId) withAccount((accountId) => api.setThreadRead(accountId, threadId, read))
  }
```

  2. Add `markOpenedRead,` and `runBulk,` to BOTH `shortcutCtxRef` literals (after `selectThread,` in each).

  3. Add the cases (after the selection cases):

```ts
        case 'markRead':
          // Selection wins (same behavior as the toolbar's bulk button);
          // otherwise the open thread.
          if (ctx.selectedIds.size > 0) ctx.runBulk('markRead')
          else ctx.markOpenedRead(true)
          break
        case 'markUnread':
          ctx.markOpenedRead(false)
          break
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-cheatsheet.test.ts tests/shortcut-guards.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-cheatsheet.test.ts
git commit -m "feat: add mark read and mark unread shortcuts"
```

---

### Task 7: Snooze (`b`) via shared snooze presets

Gmail-only (`b`; the spec marks no classic-Outlook equivalent). The real handler is `snooze(t: ThreadRow, at: number)` → `api.snoozeThread` — it needs a concrete wake time, and the app's only snooze-time UI is the preset menu living privately inside ThreadList's row-hover actions. Reality-following design: extract those presets into a pure `lib/snoozePresets.ts` (injected clock, stable ids), have ThreadList consume it, and let `b` snooze the open thread to the "tomorrow 9:00" preset directly, closing the reader and confirming with a toast — no new picker UI (a floating preset chooser would be new UI work, i.e. Wave-3 material).

**Files:**

- Create: `src/renderer/src/lib/snoozePresets.ts`
- Modify: `src/renderer/src/components/ThreadList.tsx` (delete the local `snoozePresets`, consume the lib)
- Modify: `src/renderer/src/lib/shortcuts.ts` (action union + 1 binding)
- Modify: `src/renderer/src/App.tsx` (ctx gains `snooze`; one switch case)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (2 keys)
- Test: Create `tests/snooze-presets.test.ts`; extend `tests/shortcuts.test.ts`

**Interfaces:**

- Consumes (real, current source):
  - `const snooze = (t: ThreadRow, at: number) => withAccount((id) => api.snoozeThread(id, t.id, at))` (App.tsx)
  - ThreadList's current private `function snoozePresets(t: TFunction): { label: string; at: number }[]` (+3h / tomorrow 9:00 / next-week Monday 9:00) and its render call `snoozePresets(tr).map((p) => …)` with `key={p.label}`.
  - Existing i18n keys `threadList.snoozeLaterToday` / `threadList.snoozeTomorrow` / `threadList.snoozeNextWeek`.
  - `setToast: (s: string | null) => void`, `setOpenedThread` — stable setters in the listener's scope.
- Produces:
  - `export type SnoozePresetId = 'laterToday' | 'tomorrow' | 'nextWeek'`; `export interface SnoozePreset { id: SnoozePresetId; label: string; at: number }`; `export function snoozePresets(nowMs: number, t: TFunction): SnoozePreset[]` in `src/renderer/src/lib/snoozePresets.ts`
  - `ShortcutAction` gains `'snooze'`; keys `shortcuts.action.snooze` and `shortcuts.toast.snoozed`.

**Steps:**

- [ ] Create `tests/snooze-presets.test.ts` (local-time `Date` constructor keeps the assertions timezone-safe; Wed 2026-01-07 → next Monday is 2026-01-12):

```ts
import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { snoozePresets } from '../src/renderer/src/lib/snoozePresets'

const NOW = new Date(2026, 0, 7, 12, 0, 0).getTime() // Wednesday, noon

test('three presets with stable ids, in menu order', () => {
  expect(snoozePresets(NOW, t).map((p) => p.id)).toEqual(['laterToday', 'tomorrow', 'nextWeek'])
})

test('laterToday is exactly three hours out', () => {
  const p = snoozePresets(NOW, t).find((x) => x.id === 'laterToday')!
  expect(p.at).toBe(NOW + 3 * 60 * 60 * 1000)
})

test('tomorrow is the next calendar day at 09:00 local', () => {
  const p = snoozePresets(NOW, t).find((x) => x.id === 'tomorrow')!
  const d = new Date(p.at)
  expect([d.getFullYear(), d.getMonth(), d.getDate()]).toEqual([2026, 0, 8])
  expect([d.getHours(), d.getMinutes()]).toEqual([9, 0])
})

test('nextWeek is the following Monday at 09:00 local', () => {
  const p = snoozePresets(NOW, t).find((x) => x.id === 'nextWeek')!
  const d = new Date(p.at)
  expect(d.getDay()).toBe(1)
  expect([d.getFullYear(), d.getMonth(), d.getDate()]).toEqual([2026, 0, 12])
  expect([d.getHours(), d.getMinutes()]).toEqual([9, 0])
})

test('labels come from i18n', () => {
  const labels = snoozePresets(NOW, t).map((p) => p.label)
  expect(labels).toEqual(['Later today (+3h)', 'Tomorrow 9:00', 'Next week Mon 9:00'])
})
```

- [ ] Append the routing test to `tests/shortcuts.test.ts`:

```ts
test('b snoozes the open thread', () => {
  expect(route({ key: 'b', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('snooze')
  expect(route({ key: 'b' })).toBeNull()
})
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/snooze-presets.test.ts tests/shortcuts.test.ts
```

Expected: `tests/snooze-presets.test.ts` fails with `Cannot find module '.../lib/snoozePresets'` (or the equivalent vite resolve error); the `b` test fails with `expected null to be 'snooze'`.

- [ ] Create `src/renderer/src/lib/snoozePresets.ts` (moved verbatim from ThreadList, plus injected clock and ids):

```ts
import type { TFunction } from '../i18n'

// The snooze preset menu, shared by ThreadList's row-hover menu and the `b`
// shortcut (which snoozes straight to 'tomorrow'). Pure: the clock is
// injected so tests can pin a fixed Wednesday.
export type SnoozePresetId = 'laterToday' | 'tomorrow' | 'nextWeek'

export interface SnoozePreset {
  id: SnoozePresetId
  label: string
  at: number
}

export function snoozePresets(nowMs: number, t: TFunction): SnoozePreset[] {
  const now = new Date(nowMs)
  const later = new Date(now)
  later.setHours(now.getHours() + 3)
  const tomorrow = new Date(now)
  tomorrow.setDate(now.getDate() + 1)
  tomorrow.setHours(9, 0, 0, 0)
  const nextWeek = new Date(now)
  nextWeek.setDate(now.getDate() + ((8 - now.getDay()) % 7 || 7))
  nextWeek.setHours(9, 0, 0, 0)
  return [
    { id: 'laterToday', label: t('threadList.snoozeLaterToday'), at: later.getTime() },
    { id: 'tomorrow', label: t('threadList.snoozeTomorrow'), at: tomorrow.getTime() },
    { id: 'nextWeek', label: t('threadList.snoozeNextWeek'), at: nextWeek.getTime() },
  ]
}
```

- [ ] Update `src/renderer/src/components/ThreadList.tsx`:
  1. Delete the local `function snoozePresets(t: TFunction) { … }` block (lines ~19–34) and add `import { snoozePresets } from '../lib/snoozePresets'` next to the other lib imports. If `TFunction` was imported only for that function, drop it from the import list (verify with typecheck).
  2. Change the menu render call from `{snoozePresets(tr).map((p) => (` to `{snoozePresets(Date.now(), tr).map((p) => (` and the row key from `key={p.label}` to `key={p.id}`.

- [ ] Implement the binding in `src/renderer/src/lib/shortcuts.ts`:

  1. Extend the action union with `| 'snooze'`.
  2. Append to `gmailBindings`:

```ts
  { keys: { key: 'b' }, action: 'snooze', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.snooze', group: 'actions' },
```

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.markUnread': 'Mark as unread',`:

```ts
  'shortcuts.action.snooze': 'Snooze until tomorrow',
```

and after the `'shortcuts.group.selection': 'Selection',` line:

```ts
  'shortcuts.toast.snoozed': 'Snoozed until {when}',
```

In `src/renderer/src/i18n/nl.ts`, same positions:

```ts
  'shortcuts.action.snooze': 'Uitstellen tot morgen',
```

```ts
  'shortcuts.toast.snoozed': 'Uitgesteld tot {when}',
```

- [ ] Wire `src/renderer/src/App.tsx`. Three edits:

  1. Add `import { snoozePresets } from './lib/snoozePresets'` next to the other lib imports.
  2. Add `snooze,` to BOTH `shortcutCtxRef` literals (after `runBulk,` in each).
  3. Add the case:

```ts
        case 'snooze': {
          const opened = ctx.openedThread
          if (!opened) break
          const preset = snoozePresets(Date.now(), t).find((p) => p.id === 'tomorrow')
          if (!preset) break
          ctx.snooze(opened.thread, preset.at)
          setOpenedThread(null)
          setToast(t('shortcuts.toast.snoozed', { when: preset.label }))
          break
        }
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/snooze-presets.test.ts tests/shortcuts.test.ts tests/shortcut-guards.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/snoozePresets.ts src/renderer/src/components/ThreadList.tsx src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/snooze-presets.test.ts tests/shortcuts.test.ts
git commit -m "feat: snooze the open thread with the b shortcut"
```

---

### Task 8: Undo send (`z` / Ctrl+Z) (+ `canUndo` uiState)

The spec's "toast undo path" is, in reality, the outbox undo-send flow — the only undo the app has (there is no archive/trash undo toast). The shortcut mirrors the toast's Undo button exactly: cancel the most recent outbox entry still inside its undo window (`state === 'pending'` and `nextAttemptAt > now`) via `api.cancelOutbox`, and reopen the payload in the composer. A pure `undoTarget` helper picks the row; `ShortcutUiState` gains `canUndo` so `z` stays an unclaimed no-op (and Ctrl+Z falls through to native undo semantics) when nothing is cancellable.

**Files:**

- Create: `src/renderer/src/lib/undoSend.ts`
- Modify: `src/renderer/src/lib/shortcuts.ts` (uiState field, action union, 1 binding per table)
- Modify: `src/renderer/src/App.tsx` (`undoSend` handler; ctx gains `undoSend`, `outbox`; uiState wiring; one case)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (1 key)
- Test: Create `tests/undo-send.test.ts`; extend `tests/shortcuts.test.ts`, `tests/shortcuts-outlook.test.ts`; fixture updates in `tests/shortcut-sequences.test.ts`, `tests/shortcut-guards.test.ts`

**Interfaces:**

- Consumes (real, current source):
  - `interface OutboxRow { id: number; accountId: number; payload: ComposePayload; state: OutboxState; attempts: number; nextAttemptAt: number; lastError: string | null }` with `OutboxState = 'pending' | 'sending' | 'sent' | 'failed'` (shared/types.ts)
  - The toast's undo flow (App.tsx): `const payload = await api.cancelOutbox(accountId, o.id); if (payload) openComposer(payloadToSeed(payload))` — `payloadToSeed` is already imported in App.
- Produces:
  - `export function undoTarget(outbox: OutboxRow[], now: number): OutboxRow | null` in `src/renderer/src/lib/undoSend.ts`
  - `ShortcutUiState` gains `canUndo: boolean`; `ShortcutAction` gains `'undo'`; key `shortcuts.action.undo`.

**Steps:**

- [ ] Create `tests/undo-send.test.ts`:

```ts
import { expect, test } from 'vitest'
import type { OutboxRow } from '../src/shared/types'
import { undoTarget } from '../src/renderer/src/lib/undoSend'

function row(id: number, state: OutboxRow['state'], nextAttemptAt: number): OutboxRow {
  return {
    id,
    accountId: 1,
    payload: { from: 'me@example.com', to: ['you@example.com'], cc: [], subject: 'hi', text: '', html: '', attachments: [] },
    state,
    attempts: 0,
    nextAttemptAt,
    lastError: null,
  }
}

test('picks the most recent pending row still inside its undo window', () => {
  expect(undoTarget([row(1, 'pending', 5_000), row(2, 'pending', 6_000)], 1_000)?.id).toBe(2)
  // Order in the array must not matter — recency is the id.
  expect(undoTarget([row(2, 'pending', 6_000), row(1, 'pending', 5_000)], 1_000)?.id).toBe(2)
})

test('ignores expired windows and non-pending states', () => {
  const rows = [row(1, 'pending', 900), row(2, 'sending', 5_000), row(3, 'failed', 5_000), row(4, 'sent', 5_000)]
  expect(undoTarget(rows, 1_000)).toBeNull()
})

test('boundary: a row firing exactly now is no longer cancellable', () => {
  expect(undoTarget([row(1, 'pending', 1_000)], 1_000)).toBeNull()
})

test('empty outbox has no undo target', () => {
  expect(undoTarget([], 1_000)).toBeNull()
})
```

- [ ] Append to `tests/shortcuts.test.ts`:

```ts
test('z undoes a send only while an undo window is open', () => {
  expect(route({ key: 'z', uiState: { ...baseUiState, canUndo: true } })).toBe('undo')
  expect(route({ key: 'z' })).toBeNull()
})
```

- [ ] Append to `tests/shortcuts-outlook.test.ts`:

```ts
test('Ctrl+Z undoes a send; with no undo window it falls through unclaimed', () => {
  expect(route({ key: 'z', ctrlKey: true, uiState: { ...base, canUndo: true } })).toBe('undo')
  expect(routeShortcut(input({ key: 'z', ctrlKey: true }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})
```

- [ ] Run and confirm the expected failures:

```bash
npx vitest run tests/undo-send.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts
```

Expected: `tests/undo-send.test.ts` fails resolving `.../lib/undoSend`; the routing tests fail with typecheck-visible unknown `canUndo` field / null actions.

- [ ] Create `src/renderer/src/lib/undoSend.ts`:

```ts
import type { OutboxRow } from '../../../shared/types'

/**
 * The outbox row an "undo send" (z / Ctrl+Z) would cancel: the most recent
 * (highest id) entry still pending inside its undo window. Null when nothing
 * is cancellable — the binding's `when` guard keeps the key unclaimed then.
 */
export function undoTarget(outbox: OutboxRow[], now: number): OutboxRow | null {
  let best: OutboxRow | null = null
  for (const o of outbox) {
    if (o.state !== 'pending' || o.nextAttemptAt <= now) continue
    if (best === null || o.id > best.id) best = o
  }
  return best
}
```

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`:

  1. Add to `ShortcutUiState`, after `hasSelection`:

```ts
  /** An outbox entry is still inside its undo-send window ("z" has a target). */
  canUndo: boolean
```

  2. Extend the action union with `| 'undo'`.
  3. Append to `gmailBindings`:

```ts
  { keys: { key: 'z' }, action: 'undo', when: (ui) => ui.canUndo, descKey: 'shortcuts.action.undo', group: 'actions' },
```

  4. Append to `outlookBindings`:

```ts
  { keys: { key: 'z', ctrl: true }, action: 'undo', when: (ui) => ui.canUndo, descKey: 'shortcuts.action.undo', group: 'actions' },
```

- [ ] Update the fixtures for the new required field. Add `canUndo: false,` after the `hasSelection: false,` line in:
  - `tests/shortcuts.test.ts` (`baseUiState`)
  - `tests/shortcuts-outlook.test.ts` (`base`)
  - `tests/shortcut-sequences.test.ts` (`ui`)
  - `tests/shortcut-guards.test.ts` (`overlayUi` — use `canUndo: true,` there)

- [ ] Add the i18n key. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.snooze': 'Snooze until tomorrow',`:

```ts
  'shortcuts.action.undo': 'Undo send',
```

In `src/renderer/src/i18n/nl.ts`, same position:

```ts
  'shortcuts.action.undo': 'Verzenden ongedaan maken',
```

- [ ] Wire `src/renderer/src/App.tsx`. Four edits:

  1. Add `import { undoTarget } from './lib/undoSend'` next to the other lib imports.
  2. Add the handler directly after the `unsnooze` definition:

```ts
  // "Undo send" (z / Ctrl+Z): cancel the most recent outbox entry still
  // inside its undo window and reopen it in the composer — the exact same
  // path as the toast's Undo button.
  const undoSend = () => {
    const target = undoTarget(outbox, Date.now())
    if (!target) return
    withAccount(async (accountId) => {
      const payload = await api.cancelOutbox(accountId, target.id)
      if (payload) openComposer(payloadToSeed(payload))
    })
  }
```

  3. Add `outbox,` and `undoSend,` to BOTH `shortcutCtxRef` literals (after `snooze,` in each), and the uiState field after `hasSelection: …,`:

```ts
            canUndo: undoTarget(ctx.outbox, Date.now()) !== null,
```

  4. Add the case:

```ts
        case 'undo':
          ctx.undoSend()
          break
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/undo-send.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-sequences.test.ts tests/shortcut-guards.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/undoSend.ts src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/undo-send.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-sequences.test.ts tests/shortcut-guards.test.ts
git commit -m "feat: add an undo send shortcut"
```

---

### Task 9: Labels menu (`l`)

Gmail-only. The labels menu is a private per-message component inside ThreadReader with its own `open` state (it already owns Escape via a capture-phase listener — that pattern stays untouched). The minimal cross-tree "open now" channel is a numeric signal: App bumps a counter on the `openLabels` action; ThreadReader forwards it to the LAST message's `LabelsMenu` (the same message reply/forward shortcuts target); the menu opens when the signal *changes*, with a ref comparison so a remembered nonzero signal cannot auto-open the menu when the reader remounts on a different thread. No pure-function surface beyond the binding itself (React wiring; vitest is node-only), so the routing test is the TDD anchor and the rest is typecheck-verified — the same precedent as Wave 1's Task 5.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (action union + 1 binding)
- Modify: `src/renderer/src/components/ThreadReader.tsx` (`labelsSignal` prop threading: ThreadReader → MessageView → LabelsMenu + open-on-change effect)
- Modify: `src/renderer/src/App.tsx` (signal state; case; prop)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (1 key)
- Test: extend `tests/shortcuts.test.ts`

**Interfaces:**

- Consumes (real, current ThreadReader.tsx): private `LabelsMenu({ thread, labels, onSetLabels })` with `const [open, setOpen] = useState(false)`; `MessageView` renders `<LabelsMenu thread={thread} labels={labels} onSetLabels={onSetLabels} />`; `ThreadReader` maps `messages.map((m) => <MessageView key={m.id} … />)`.
- Produces: `ShortcutAction` gains `'openLabels'`; optional `labelsSignal?: number` prop on ThreadReader/MessageView and `openSignal?: number` on LabelsMenu; key `shortcuts.action.openLabels`.

**Steps:**

- [ ] Append to `tests/shortcuts.test.ts`:

```ts
test('l opens the labels menu on the open thread', () => {
  expect(route({ key: 'l', uiState: { ...baseUiState, hasOpenThread: true } })).toBe('openLabels')
  expect(route({ key: 'l' })).toBeNull()
})
```

- [ ] Run and confirm the expected failure (`expected null to be 'openLabels'`):

```bash
npx vitest run tests/shortcuts.test.ts
```

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`: extend the action union with `| 'openLabels'` and append to `gmailBindings`:

```ts
  { keys: { key: 'l' }, action: 'openLabels', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.openLabels', group: 'actions' },
```

- [ ] Add the i18n key. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.undo': 'Undo send',`:

```ts
  'shortcuts.action.openLabels': 'Label conversation',
```

In `src/renderer/src/i18n/nl.ts`, same position:

```ts
  'shortcuts.action.openLabels': 'Gesprek labelen',
```

- [ ] Thread the signal through `src/renderer/src/components/ThreadReader.tsx`:

  1. `LabelsMenu`: add `openSignal` to the props type and destructuring (`openSignal?: number`), and add this effect after the existing outside-click/Escape effect:

```ts
  // The `l` shortcut: App bumps a counter; a CHANGE (not the mount value)
  // opens the menu. Comparing against the mount-time value keeps a remembered
  // nonzero signal from auto-opening the menu when the reader remounts on a
  // different thread.
  const lastSignal = useRef(openSignal)
  useEffect(() => {
    if (openSignal !== undefined && openSignal !== lastSignal.current) {
      lastSignal.current = openSignal
      setOpen(true)
    }
  }, [openSignal])
```

  2. `MessageView`: add `labelsSignal?: number` to its props (type + destructuring) and pass it down: `<LabelsMenu thread={thread} labels={labels} onSetLabels={onSetLabels} openSignal={labelsSignal} />`.

  3. `ThreadReader`: add `labelsSignal?: number` to its props (type + destructuring), give the message map an index — `messages.map((m, i) => (` — and pass the signal only to the last message (the one reply/forward also target):

```tsx
            labelsSignal={i === messages.length - 1 ? labelsSignal : undefined}
```

- [ ] Wire `src/renderer/src/App.tsx`. Three edits:

  1. Add state directly after the `cheatSheetOpen` state line:

```ts
  const [labelsSignal, setLabelsSignal] = useState(0)
```

  2. Add the case (stable setter — no ctx threading needed):

```ts
        case 'openLabels':
          if (ctx.openedThread) setLabelsSignal((n) => n + 1)
          break
```

  3. Pass the prop in the `readerEl` JSX: add `labelsSignal={labelsSignal}` to the `<ThreadReader … />` props.

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcut-guards.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/components/ThreadReader.tsx src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts.test.ts
git commit -m "feat: open the labels menu with the l shortcut"
```

---

### Task 10: Archive and advance (`[` / `]`)

Gmail-only. `]` archives the open thread and opens the next one down the visible list; `[` archives and opens the previous one; at a list edge the thread is archived and the reader simply closes (the existing `archive` handler already nulls `openedThread`). The neighbor is computed from the same `groupByDate`-flattened ordering the Wave-1 j/k case uses, BEFORE archiving mutates the list. Guarded like `e`: open thread + archivable context.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (action union + 2 bindings)
- Modify: `src/renderer/src/App.tsx` (one combined switch case)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (2 keys)
- Test: extend `tests/shortcuts.test.ts`

**Interfaces:**

- Consumes (all already in `shortcutCtxRef` from Wave 1): `archive(threadId: string)`, `openThread(threadId: string)`, `threads: ThreadRow[]`, plus `groupByDate` (already imported in App).
- Produces: `ShortcutAction` gains `'archiveAndPrev' | 'archiveAndNext'`; two i18n keys.

**Steps:**

- [ ] Append to `tests/shortcuts.test.ts`:

```ts
test('[ and ] archive and advance only when open and archivable', () => {
  const openInbox = { ...baseUiState, hasOpenThread: true, canArchive: true }
  expect(route({ key: '[', uiState: openInbox })).toBe('archiveAndPrev')
  expect(route({ key: ']', uiState: openInbox })).toBe('archiveAndNext')
  expect(route({ key: '[', uiState: { ...baseUiState, hasOpenThread: true } })).toBeNull()
  expect(route({ key: ']', uiState: { ...baseUiState, canArchive: true } })).toBeNull()
})
```

- [ ] Run and confirm the expected failure (`expected null to be 'archiveAndPrev'`):

```bash
npx vitest run tests/shortcuts.test.ts
```

- [ ] Implement in `src/renderer/src/lib/shortcuts.ts`: extend the action union with `| 'archiveAndPrev'` and `| 'archiveAndNext'`, and append to `gmailBindings`:

```ts
  { keys: { key: '[' }, action: 'archiveAndPrev', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archiveAndPrev', group: 'actions' },
  { keys: { key: ']' }, action: 'archiveAndNext', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archiveAndNext', group: 'actions' },
```

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, after `'shortcuts.action.openLabels': 'Label conversation',`:

```ts
  'shortcuts.action.archiveAndPrev': 'Archive and go to previous',
  'shortcuts.action.archiveAndNext': 'Archive and go to next',
```

In `src/renderer/src/i18n/nl.ts`, same position:

```ts
  'shortcuts.action.archiveAndPrev': 'Archiveren en naar vorige',
  'shortcuts.action.archiveAndNext': 'Archiveren en naar volgende',
```

- [ ] Wire `src/renderer/src/App.tsx` — one combined case (after `case 'openLabels'`; same ordering source as the Wave-1 `nextThread`/`prevThread` case):

```ts
        case 'archiveAndPrev':
        case 'archiveAndNext': {
          const opened = ctx.openedThread
          if (!opened) break
          // Neighbor is resolved BEFORE archiving mutates the list; at a list
          // edge we just archive (archive() already closes the reader).
          const orderedIds = groupByDate(ctx.threads).flatMap((g) => g.items.map((t) => t.id))
          const idx = orderedIds.indexOf(opened.thread.id)
          const neighborId =
            idx === -1 ? null : (orderedIds[result.action === 'archiveAndNext' ? idx + 1 : idx - 1] ?? null)
          ctx.archive(opened.thread.id)
          if (neighborId !== null) ctx.openThread(neighborId)
          break
        }
```

- [ ] Run everything; all green:

```bash
npx vitest run tests/shortcuts.test.ts tests/shortcut-guards.test.ts tests/shortcut-cheatsheet.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts.test.ts
git commit -m "feat: archive and advance with bracket shortcuts"
```

---

## Final verification (after Task 10)

- [ ] `npm run typecheck` — clean.
- [ ] `npm test` — full suite green.
- [ ] Spec cross-check against the Wave-2 table: reply all `a`/Ctrl+Shift+R ✔; forward `f`/Ctrl+F ✔; mark read/unread Shift+I / Shift+U / Ctrl+Q / Ctrl+U (Ctrl+Q windows-only by the reserved guard, hidden from linux/mac cheat sheets) ✔; go to Inbox/Starred/Snoozed/Sent/Drafts/All via `g` then i/s/b/t/d/a, Ctrl+Y then the same letters, Ctrl+Shift+I → Inbox ("All" = Archive view) ✔; F3 → search ✔; snooze `b` (tomorrow preset + toast) ✔; undo `z`/Ctrl+Z (undo send) ✔; select conversation/all `x` + `*` a/n/r/u, Ctrl+Space + Ctrl+A ✔; labels menu `l` ✔; archive+advance `[`/`]` ✔; next/prev message — deliberately absent (bumped to Wave 3, see notes).
- [ ] Wave-1-review constraints check: mac shift-chord label order fixed before Ctrl+Shift+R shipped ✔; detectPlatform windows-default pinned with its Ctrl+Q consequence ✔; outlook ctrl-chord allowlist test in place ✔; guard-failing listed chords proven to fall through unclaimed ✔; overlayOpen sweep covers every binding of both tables ✔; Delete/Shift+Delete ordering discipline encoded as constraint + table comment ✔.
- [ ] Cheat sheet sanity: every new descKey exists in `en` (the Wave-1 `descKey in en` test iterates both tables, so new bindings are auto-covered); the `selection` group now renders; outlook's two gotoInbox bindings merge into one row.
- [ ] Optional manual smoke (not automatable in node vitest): `g` then `i`/`t` navigates; `*` then `a` selects the page and Shift+I bulk-marks it read; `a` opens a reply-all composer; send a mail and press `z` inside the undo window; press `l` on an open thread and Escape closes only the menu; `]` archives and opens the next conversation; switch to Outlook scheme and verify Ctrl+F forwards, Ctrl+Y `s` jumps to Starred, Ctrl+A selects the page.

## Notes / deliberate deviations from the spec text

- **Next/prev message in thread (`n`/`p`, Ctrl+./Ctrl+,) is NOT implemented.** The spec's "existing hook" ("reader message expand/collapse") does not exist: ThreadReader renders every message fully expanded with no per-message collapse state anywhere. Building expand/collapse is new reader UI — exactly the Wave-3 "new actions to build" criterion. Bumped to the Wave-3 plan.
- **`setView` is really `selectView`.** The spec's hook name is the raw state setter; the actual navigation handler (pagination reset, reader close, view load, label/draft refresh) is `selectView` — the plan binds to that.
- **`g` then `a` "All" maps to the Archive view** (`labelId: 'ARCHIVE'`): the sidebar has no All-Mail view; its Archive view explicitly "replaces All Mail".
- **Snooze has no picker:** the only snooze-time UI is ThreadList's row-hover preset menu, unreachable from the reader. `b` snoozes the open thread straight to the shared "tomorrow 9:00" preset (now lib-extracted) and confirms via toast. A proper snooze popover is new UI (Wave-3 material if wanted).
- **"Undo last action" is undo-send only.** The app's single undo path is the outbox cancel window; `z`/Ctrl+Z bind to it, guarded by `canUndo` so Ctrl+Z falls through unclaimed when there is nothing to undo.
- **markRead is selection-aware, markUnread is not:** bulk mark-read exists (`runBulk('markRead')`); `BulkAction` has no unread member, and adding IPC is out of wave-2 scope. Shift+U/Ctrl+U act on the open thread only.
- **Ctrl+Q on linux/mac never fires** (reserved-chord guard — it shadows app quit) and is hidden from the cheat sheet there; outlook-scheme users on those platforms simply have no mark-read chord, matching the spec's "never claimed" rule.
- **Ctrl+Shift+I → Inbox vs DevTools:** Chromium handles the DevTools accelerator before page keydown, so the binding cannot block DevTools in dev builds; in production there is no DevTools chord at all.
- The existing `'outlook scheme lets unlisted chords fall through unclaimed'` test keys change once (Task 3) because Wave 2 legitimately claims Ctrl+F/Ctrl+A/Ctrl+Z, and the cheat-sheet coverage test moves to the `'windows'` platform once (Task 6) because reserved chords are now deliberately hidden per-platform. Both edits keep the tests' intent intact.
