# Shortcut Customization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a "Customize shortcuts…" button in Settings → App that opens a modal for rebinding and enabling/disabling every shortcut action of the active scheme, persisted as a per-scheme override layer on top of the built-in `gmail`/`outlook` binding tables.

**Architecture:** Overrides are stored per-scheme, per-action in a new `Settings.shortcutOverrides` field (JSON in the existing key/value settings table — no migration needed). A pure `applyOverrides(bindings, schemeOverrides)` merges the override map onto a scheme's default binding table; both the router (`routeShortcut`) and the cheat sheet render the merged result, so custom keys and disabled actions propagate for free. The modal is a React overlay following the existing `ShortcutCheatSheet` pattern, fed by pure helpers (`editableShortcutRows`, `chordFromEvent`, `validateChord`, `findConflicts`) that are node-testable. `ShortcutAction`/`KeyChord` move to a new `src/shared/shortcuts.ts` so `shared/settings.ts` can type the override field without importing up into the renderer.

**Tech Stack:** Electron + React + TypeScript; vitest (node environment, pure-function tests only — no DOM/jsdom); better-sqlite3 store; i18n via `src/renderer/src/i18n` (`en.ts` + `nl.ts`, nl key-parity type-enforced).

## Global Constraints

- **Prerequisite:** Shortcut-schemes Wave 3 is complete on this branch — the `ShortcutAction` union contains all 8 wave-3 members and both binding tables carry their rows. This plan operates over whatever actions exist in the binding tables at implementation time; do not hardcode an action list anywhere except the (moved) union.
- **Layering:** `src/shared/` must never import from `src/renderer/` or `src/main/`. `src/shared/shortcuts.ts` imports nothing from those trees (in particular it must NOT reference `ShortcutScheme` — use literal `gmail`/`outlook` keys to avoid a cycle with `shared/settings.ts`).
- **Overrides model — one action = one effective binding.** Rebinding replaces an action's entire binding set with the single new chord/sequence, emitted at its first default position. Disabling drops it. Reset removes the override. Actions with no default binding in a scheme are never offered and any stray override for them is ignored.
- **Conflicts = warn + steal:** assigning a key already used by another action warns, naming the losers; on confirm the edited action gets the key and each conflicting action gets `{ keys: null }` (disabled) — both writes applied together.
- **Never weaken engine policies:** suppression semantics, the gmail no-ctrl-chords rule, the reserved-chord never-claim list (Ctrl+W always; Ctrl/Cmd+Q off Windows), and alt-chords-never-claimed all stay intact. `validateChord` mirrors these so the modal can never persist a chord the router would refuse to fire.
- **TDD strictly** for every pure surface: failing test first, then minimal implementation. React/Electron glue tasks (the modal component, AppTab button, App wiring) have no pure surface and are verified by `npm run typecheck` + full suite, per the wave-1/2/3 precedent (no jsdom).
- **i18n:** every user-facing string via `src/renderer/src/i18n` in BOTH `en.ts` and `nl.ts` at the same section position (nl parity is type-enforced by `Record<keyof typeof en, string>`). Dutch uses informal "je" for direct-address strings; impersonal labels/status need no "je".
- **Commit style:** type-only Conventional Commits, imperative, <72 chars, NO `Co-authored-by` trailer.
- `npm run typecheck` and `npm test` must pass at every commit. (`npm test`'s pretest rebuilds better-sqlite3 for the node ABI — expected; if a bare `npx vitest` shows mass `NODE_MODULE_VERSION` failures, run `npm test` or `npm rebuild better-sqlite3` first.)

## File Structure

- `src/shared/shortcuts.ts` — **new.** Pure types: `ShortcutAction`, `KeyChord` (moved from `lib/shortcuts.ts`), and the override types `ShortcutOverride`, `SchemeOverrides`, `ShortcutOverrides`.
- `src/shared/settings.ts` — add `shortcutOverrides` to `Settings` + `DEFAULT_SETTINGS`.
- `src/renderer/src/lib/shortcuts.ts` — re-export the moved types; add `applyOverrides`, `chordFromEvent`, `validateChord`, `findConflicts`, `editableShortcutRows` and their result types; thread an optional `overrides` field through `ShortcutInput` + `routeShortcut`.
- `src/renderer/src/components/ShortcutSettingsModal.tsx` — **new.** The customization modal + inline key recorder.
- `src/renderer/src/components/settings/AppTab.tsx` — add the "Customize shortcuts…" row.
- `src/renderer/src/App.tsx` — lift `shortcutEditorOpen` state, pass overrides into `routeShortcut` and `ShortcutCheatSheet`, render the modal, wire the save path.
- `src/renderer/src/components/ShortcutCheatSheet.tsx` — render the override-merged table.
- `src/renderer/src/i18n/en.ts`, `nl.ts` — new strings.
- Tests: `tests/shortcut-overrides.test.ts` (**new**, Tasks 3–5), `tests/settings-store.test.ts` (extend, Task 2).

---

### Task 1: Extract shared shortcut types + override types

Move `ShortcutAction` and `KeyChord` into a new `src/shared/shortcuts.ts` (so `shared/settings.ts` can reference them without a layering cycle) and add the override types. `lib/shortcuts.ts` re-exports the two moved types so every existing importer keeps working unchanged. Pure type move — no behavior change, verified by typecheck + the full suite staying green.

**Files:**
- Create: `src/shared/shortcuts.ts`
- Modify: `src/renderer/src/lib/shortcuts.ts`

**Interfaces:**
- Produces (from `src/shared/shortcuts.ts`):
  - `export type ShortcutAction = 'compose' | … | 'syncNow'` (the full union, moved verbatim)
  - `export type KeyChord = { key: string; shift?: boolean; ctrl?: boolean }`
  - `export type ShortcutOverride = { keys: KeyChord | [KeyChord, KeyChord] } | { keys: null }`
  - `export type SchemeOverrides = Partial<Record<ShortcutAction, ShortcutOverride>>`
  - `export type ShortcutOverrides = { gmail: SchemeOverrides; outlook: SchemeOverrides }`
- `lib/shortcuts.ts` re-exports `ShortcutAction` and `KeyChord` (type-only) — consumers still `import { …, type ShortcutAction } from '../lib/shortcuts'`.

**Steps:**

- [ ] **Step 1: Create `src/shared/shortcuts.ts`.** Copy the exact `ShortcutAction` union currently in `src/renderer/src/lib/shortcuts.ts` (all members through `'syncNow'`) and the `KeyChord` definition, then add the override types:

```ts
// Pure shortcut types shared across main/renderer. Lives in shared/ (not the
// renderer engine) so shared/settings.ts can type the persisted override map
// without importing up into the renderer. No imports from renderer/ or main/.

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
  | 'openCheatSheet'
  | 'replyAll'
  | 'forward'
  | 'gotoInbox'
  | 'gotoStarred'
  | 'gotoSnoozed'
  | 'gotoSent'
  | 'gotoDrafts'
  | 'gotoAll'
  | 'selectThread'
  | 'selectAll'
  | 'selectNone'
  | 'selectRead'
  | 'selectUnread'
  | 'markRead'
  | 'markUnread'
  | 'snooze'
  | 'undo'
  | 'openLabels'
  | 'archiveAndPrev'
  | 'archiveAndNext'
  | 'reportSpam'
  | 'mute'
  | 'markImportant'
  | 'markNotImportant'
  | 'deleteForever'
  | 'moveTo'
  | 'print'
  | 'syncNow'

/**
 * ctrl means CmdOrCtrl (e.ctrlKey || e.metaKey). Matching is on the PRODUCED
 * character (layout independence), so shift is only compared when a chord
 * declares it.
 */
export type KeyChord = { key: string; shift?: boolean; ctrl?: boolean }

/** A single action's user override: a rebound key, or explicitly disabled. */
export type ShortcutOverride = { keys: KeyChord | [KeyChord, KeyChord] } | { keys: null }

/** Per-action override map for one scheme. Absent action = scheme default. */
export type SchemeOverrides = Partial<Record<ShortcutAction, ShortcutOverride>>

/** Per-scheme override maps. Literal keys (not ShortcutScheme) to avoid a
 *  shared/settings.ts import cycle. */
export type ShortcutOverrides = {
  gmail: SchemeOverrides
  outlook: SchemeOverrides
}
```

- [ ] **Step 2: Update `src/renderer/src/lib/shortcuts.ts`.** Delete the local `ShortcutAction` union (the `export type ShortcutAction = … | 'syncNow'` block) and the local `KeyChord` line. Add, near the top imports (after the existing `import type { ShortcutScheme } from '../../../shared/settings'`):

```ts
import type { KeyChord, ShortcutAction, SchemeOverrides } from '../../../shared/shortcuts'
export type { KeyChord, ShortcutAction } from '../../../shared/shortcuts'
```

(Leave the `KeyChord` doc-comment behavior as-is; the type now lives in shared. `SchemeOverrides` is imported here for Task 3 — importing it now is harmless.)

- [ ] **Step 3: Verify typecheck + full suite pass (no behavior change).**

Run: `npm run typecheck && npm test`
Expected: typecheck clean; full suite green (same count as before this task).

- [ ] **Step 4: Commit**

```bash
git add src/shared/shortcuts.ts src/renderer/src/lib/shortcuts.ts
git commit -m "refactor: move shortcut types to shared for overrides"
```

---

### Task 2: `Settings.shortcutOverrides` field + default + round-trip test

Add the persisted field. `getSettings` already falls back to `DEFAULT_SETTINGS` for missing keys, so no migration code — an old store surfaces the default `{ gmail: {}, outlook: {} }`.

**Files:**
- Modify: `src/shared/settings.ts`
- Test: `tests/settings-store.test.ts` (extend)

**Interfaces:**
- Consumes: `ShortcutOverrides` from `src/shared/shortcuts.ts`.
- Produces: `Settings.shortcutOverrides: ShortcutOverrides`; `DEFAULT_SETTINGS.shortcutOverrides = { gmail: {}, outlook: {} }`.

**Steps:**

- [ ] **Step 1: Write the failing tests.** In `tests/settings-store.test.ts`, (a) add `shortcutOverrides` to the existing `'set/get round-trips all setting kinds'` test — add it to BOTH the `setSettings(db, { … })` call and the `expect(getSettings(db)).toEqual({ … })` object, and (b) append two new tests:

```ts
test('shortcutOverrides defaults to empty per-scheme maps and round-trips', () => {
  const db = openDb(':memory:')
  expect(getSettings(db).shortcutOverrides).toEqual({ gmail: {}, outlook: {} })
  setSettings(db, {
    shortcutOverrides: {
      gmail: { archive: { keys: { key: 'y' } }, snooze: { keys: null } },
      outlook: { moveTo: { keys: [{ key: 'g' }, { key: 'm' }] } },
    },
  })
  expect(getSettings(db).shortcutOverrides).toEqual({
    gmail: { archive: { keys: { key: 'y' } }, snooze: { keys: null } },
    outlook: { moveTo: { keys: [{ key: 'g' }, { key: 'm' }] } },
  })
})

test('shortcutOverrides falls back to the default when absent from an older store', () => {
  const db = openDb(':memory:')
  setSettings(db, { accent: 'red' }) // store predating the field
  expect(getSettings(db).shortcutOverrides).toEqual({ gmail: {}, outlook: {} })
})
```

For the round-trip "all kinds" test, use `shortcutOverrides: { gmail: { archive: { keys: { key: 'y' } } }, outlook: {} }` as the value in both the set and the expected object.

- [ ] **Step 2: Run to verify it fails.**

Run: `npx vitest run tests/settings-store.test.ts`
Expected: FAIL — `Object literal may only specify known properties` at the `setSettings` calls (or a `toEqual` mismatch), because `shortcutOverrides` is not yet on `Settings`.

- [ ] **Step 3: Add the field.** In `src/shared/settings.ts`, add the import and the field:

```ts
import type { ShortcutOverrides } from './shortcuts'
```

In `interface Settings`, after `shortcutScheme: ShortcutScheme`:

```ts
  shortcutOverrides: ShortcutOverrides
```

In `DEFAULT_SETTINGS`, after `shortcutScheme: 'gmail',`:

```ts
  shortcutOverrides: { gmail: {}, outlook: {} },
```

- [ ] **Step 4: Run tests to verify they pass.**

Run: `npx vitest run tests/settings-store.test.ts`
Expected: PASS.

- [ ] **Step 5: Full suite + typecheck.**

Run: `npm run typecheck && npm test`
Expected: green. (Any other test that deep-equals a whole `Settings`/`DEFAULT_SETTINGS` object now includes `shortcutOverrides` automatically since it reads from `DEFAULT_SETTINGS`.)

- [ ] **Step 6: Commit**

```bash
git add src/shared/settings.ts tests/settings-store.test.ts
git commit -m "feat: persist per-scheme shortcut overrides"
```

---

### Task 3: `applyOverrides` + route/cheat-sheet threading

The merge choke point, plus an optional `overrides` field on `ShortcutInput` so `routeShortcut` applies it. Optional (defaulting to `{}`) keeps every existing `ShortcutInput` test fixture valid — only the new route-level tests pass overrides.

**Files:**
- Modify: `src/renderer/src/lib/shortcuts.ts`
- Test: Create `tests/shortcut-overrides.test.ts`

**Interfaces:**
- Consumes: `bindingsForScheme`, `Binding`, `routeWithBindings`, `SchemeOverrides` (all in-module or imported in Task 1).
- Produces:
  - `export function applyOverrides(bindings: Binding[], overrides: SchemeOverrides): Binding[]`
  - `ShortcutInput` gains `overrides?: SchemeOverrides`
  - `routeShortcut` applies `applyOverrides(bindingsForScheme(scheme), input.overrides ?? {})` before routing.

**Steps:**

- [ ] **Step 1: Write the failing tests** in a new file `tests/shortcut-overrides.test.ts`:

```ts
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
```

- [ ] **Step 2: Run to verify it fails.**

Run: `npx vitest run tests/shortcut-overrides.test.ts`
Expected: FAIL — `applyOverrides` is not exported (`does not provide an export named 'applyOverrides'`), and `overrides` is not a valid `ShortcutInput` field.

- [ ] **Step 3: Implement.** In `src/renderer/src/lib/shortcuts.ts`:

(a) Add `overrides?: SchemeOverrides` to `interface ShortcutInput`, after the `now: number` field:

```ts
  /** The active scheme's user overrides (rebinds / disables). Absent ≡ {}. */
  overrides?: SchemeOverrides
```

(b) Add `applyOverrides`, directly after `bindingsForScheme`:

```ts
/**
 * Merge a scheme's user overrides onto its default binding table (the one-
 * action-one-binding model). For each action with an override: `keys: null`
 * drops all its bindings (disabled); a chord/sequence replaces the action with
 * ONE binding — emitted at the position of its first default binding, carrying
 * that binding's descKey/group/when — and its other default bindings are
 * dropped (collapse-to-one). Actions without an override pass through
 * unchanged; an override for an action absent from this scheme is ignored.
 * Table order is otherwise preserved, so Escape priority and reserved-chord
 * filtering downstream keep working. Consumed by routeShortcut (below) and the
 * cheat sheet, so custom keys and disabled actions propagate everywhere.
 */
export function applyOverrides(bindings: Binding[], overrides: SchemeOverrides): Binding[] {
  const result: Binding[] = []
  const emitted = new Set<ShortcutAction>()
  for (const b of bindings) {
    const ov = overrides[b.action]
    if (ov === undefined) {
      result.push(b)
      continue
    }
    if (ov.keys === null) continue // disabled — drop every binding of this action
    if (emitted.has(b.action)) continue // collapse — only the first position emits
    emitted.add(b.action)
    result.push({ ...b, keys: ov.keys })
  }
  return result
}
```

(c) Change `routeShortcut` to apply overrides:

```ts
/** Routes against the active scheme's table with user overrides applied. */
export function routeShortcut(input: ShortcutInput, pending: PendingPrefix | null): RouteResult {
  return routeWithBindings(applyOverrides(bindingsForScheme(input.scheme), input.overrides ?? {}), input, pending)
}
```

- [ ] **Step 4: Run tests to verify they pass.**

Run: `npx vitest run tests/shortcut-overrides.test.ts`
Expected: PASS.

- [ ] **Step 5: Full suite + typecheck.**

Run: `npm run typecheck && npm test`
Expected: green (existing router tests unaffected — `overrides` is optional and defaults to `{}`).

- [ ] **Step 6: Commit**

```bash
git add src/renderer/src/lib/shortcuts.ts tests/shortcut-overrides.test.ts
git commit -m "feat: apply shortcut overrides in the router"
```

---

### Task 4: `chordFromEvent`, `validateChord`, `findConflicts`

Pure capture/validation/conflict helpers. `validateChord` takes the raw key-event snapshot (not a `KeyChord`) because `KeyChord` has no `alt` field and the alt / modifier-only rejections need the event. It reuses the module-private `MODIFIER_KEYS`, `isReservedChord`, and `sameChord`.

**Files:**
- Modify: `src/renderer/src/lib/shortcuts.ts`
- Test: `tests/shortcut-overrides.test.ts` (extend)

**Interfaces:**
- Produces:
  - `export interface ChordEventInput { key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }`
  - `export function chordFromEvent(e: ChordEventInput): KeyChord`
  - `export function validateChord(e: ChordEventInput, scheme: ShortcutScheme, platform: ShortcutPlatform): { ok: true } | { ok: false; reasonKey: string }` — reasonKeys: `shortcutEditor.invalid.modifierOnly`, `.alt`, `.reserved`, `.gmailChord`
  - `export function findConflicts(effective: Binding[], keys: KeyChord | [KeyChord, KeyChord], exceptAction: ShortcutAction): ShortcutAction[]`

**Steps:**

- [ ] **Step 1: Write the failing tests.** First, extend the EXISTING top-of-file import from `'../src/renderer/src/lib/shortcuts'` to also include `chordFromEvent`, `findConflicts`, and `validateChord` (add them to the existing `import { … }` list — do not add a second import statement). Then append these tests to `tests/shortcut-overrides.test.ts`:

```ts
test('chordFromEvent maps ctrl OR meta to ctrl and keeps shift only when set', () => {
  expect(chordFromEvent({ key: 'a', shiftKey: false, ctrlKey: true, metaKey: false, altKey: false })).toEqual({ key: 'a', ctrl: true })
  expect(chordFromEvent({ key: 'a', shiftKey: false, ctrlKey: false, metaKey: true, altKey: false })).toEqual({ key: 'a', ctrl: true })
  expect(chordFromEvent({ key: 'V', shiftKey: true, ctrlKey: true, metaKey: false, altKey: false })).toEqual({ key: 'V', ctrl: true, shift: true })
  expect(chordFromEvent({ key: 'e', shiftKey: false, ctrlKey: false, metaKey: false, altKey: false })).toEqual({ key: 'e' })
})

function ev(partial: Partial<{ key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }> & { key: string }) {
  return { key: partial.key, shiftKey: partial.shiftKey ?? false, ctrlKey: partial.ctrlKey ?? false, metaKey: partial.metaKey ?? false, altKey: partial.altKey ?? false }
}

test('validateChord rejects a modifier-only keypress', () => {
  const r = validateChord(ev({ key: 'Control', ctrlKey: true }), 'outlook', 'linux')
  expect(r).toEqual({ ok: false, reasonKey: 'shortcutEditor.invalid.modifierOnly' })
})

test('validateChord rejects alt chords in either scheme', () => {
  expect(validateChord(ev({ key: 'j', altKey: true }), 'gmail', 'linux').ok).toBe(false)
  expect(validateChord(ev({ key: 'j', altKey: true }), 'outlook', 'linux')).toEqual({ ok: false, reasonKey: 'shortcutEditor.invalid.alt' })
})

test('validateChord rejects reserved chords per platform', () => {
  expect(validateChord(ev({ key: 'w', ctrlKey: true }), 'outlook', 'linux')).toEqual({ ok: false, reasonKey: 'shortcutEditor.invalid.reserved' })
  // Ctrl+Q shadows quit off Windows, allowed on Windows
  expect(validateChord(ev({ key: 'q', ctrlKey: true }), 'outlook', 'linux').ok).toBe(false)
  expect(validateChord(ev({ key: 'q', ctrlKey: true }), 'outlook', 'mac').ok).toBe(false)
  expect(validateChord(ev({ key: 'q', ctrlKey: true }), 'outlook', 'windows').ok).toBe(true)
})

test('validateChord rejects ctrl/meta chords in the gmail scheme only', () => {
  expect(validateChord(ev({ key: 'r', ctrlKey: true }), 'gmail', 'linux')).toEqual({ ok: false, reasonKey: 'shortcutEditor.invalid.gmailChord' })
  expect(validateChord(ev({ key: 'r', ctrlKey: true }), 'outlook', 'linux').ok).toBe(true)
})

test('validateChord accepts a plain key and a shift-pair', () => {
  expect(validateChord(ev({ key: 'y' }), 'gmail', 'linux').ok).toBe(true)
  expect(validateChord(ev({ key: 'I', shiftKey: true }), 'gmail', 'linux').ok).toBe(true)
})

test('findConflicts reports other actions on the same key, ignoring self and disabled', () => {
  const effective = applyOverrides(bindingsForScheme('gmail'), {})
  // 'e' is archive's key by default
  expect(findConflicts(effective, { key: 'e' }, 'reply')).toContain('archive')
  // querying as archive itself → no self-conflict
  expect(findConflicts(effective, { key: 'e' }, 'archive')).not.toContain('archive')
  // a free key conflicts with nothing
  expect(findConflicts(effective, { key: 'y' }, 'reply')).toEqual([])
})

test('findConflicts matches two-key sequences whole', () => {
  const effective = applyOverrides(bindingsForScheme('gmail'), {})
  // 'g' then 'i' is gotoInbox
  expect(findConflicts(effective, [{ key: 'g' }, { key: 'i' }], 'reply')).toContain('gotoInbox')
  // a single 'g' is not the same as the sequence
  expect(findConflicts(effective, { key: 'g' }, 'reply')).not.toContain('gotoInbox')
})
```

- [ ] **Step 2: Run to verify it fails.**

Run: `npx vitest run tests/shortcut-overrides.test.ts`
Expected: FAIL — `chordFromEvent`/`validateChord`/`findConflicts` not exported.

- [ ] **Step 3: Implement.** In `src/renderer/src/lib/shortcuts.ts`, after `applyOverrides` (all three reuse the existing module-private `MODIFIER_KEYS`, `isReservedChord`, `sameChord`):

```ts
export interface ChordEventInput {
  key: string
  shiftKey: boolean
  ctrlKey: boolean
  metaKey: boolean
  altKey: boolean
}

/** Build the stored chord from a keydown snapshot. ctrl ≡ Ctrl-or-Meta; shift
 *  recorded only when held. Alt is intentionally dropped (never a chord). */
export function chordFromEvent(e: ChordEventInput): KeyChord {
  const chord: KeyChord = { key: e.key }
  if (e.shiftKey) chord.shift = true
  if (e.ctrlKey || e.metaKey) chord.ctrl = true
  return chord
}

/**
 * Reject chords the router would never fire, so the editor can't persist a
 * dead key: modifier-only presses, alt chords (never claimed), reserved chords
 * (Ctrl+W always; Ctrl/Cmd+Q off Windows), and — in the gmail scheme only —
 * any ctrl/meta chord (scheme policy). reasonKey is an i18n key.
 */
export function validateChord(
  e: ChordEventInput,
  scheme: ShortcutScheme,
  platform: ShortcutPlatform,
): { ok: true } | { ok: false; reasonKey: string } {
  if (MODIFIER_KEYS.has(e.key)) return { ok: false, reasonKey: 'shortcutEditor.invalid.modifierOnly' }
  if (e.altKey) return { ok: false, reasonKey: 'shortcutEditor.invalid.alt' }
  const chord = chordFromEvent(e)
  if (isReservedChord(chord, platform)) return { ok: false, reasonKey: 'shortcutEditor.invalid.reserved' }
  if (scheme === 'gmail' && chord.ctrl) return { ok: false, reasonKey: 'shortcutEditor.invalid.gmailChord' }
  return { ok: true }
}

function keysEqual(a: KeyChord | [KeyChord, KeyChord], b: KeyChord | [KeyChord, KeyChord]): boolean {
  const aSeq = Array.isArray(a)
  const bSeq = Array.isArray(b)
  if (aSeq !== bSeq) return false
  if (aSeq && bSeq) return sameChord(a[0], b[0]) && sameChord(a[1], b[1])
  return sameChord(a as KeyChord, b as KeyChord)
}

/** Distinct other actions in the effective table bound to `keys` (single vs
 *  single, or sequence vs sequence). Ignores exceptAction. Disabled actions
 *  are already absent from `effective`, so they never conflict. */
export function findConflicts(
  effective: Binding[],
  keys: KeyChord | [KeyChord, KeyChord],
  exceptAction: ShortcutAction,
): ShortcutAction[] {
  const out: ShortcutAction[] = []
  for (const b of effective) {
    if (b.action === exceptAction) continue
    if (keysEqual(b.keys, keys) && !out.includes(b.action)) out.push(b.action)
  }
  return out
}
```

- [ ] **Step 4: Run tests to verify they pass.**

Run: `npx vitest run tests/shortcut-overrides.test.ts`
Expected: PASS.

- [ ] **Step 5: Full suite + typecheck.**

Run: `npm run typecheck && npm test`
Expected: green.

- [ ] **Step 6: Commit**

```bash
git add src/renderer/src/lib/shortcuts.ts tests/shortcut-overrides.test.ts
git commit -m "feat: add chord capture, validation and conflict helpers"
```

---

### Task 5: `editableShortcutRows` — the modal's row model

Presentation builder: one row per action of the active scheme, built from the DEFAULT scheme table overlaid with the override state (so disabled actions still appear and can be re-enabled). Grouped in the fixed Compose/Navigation/Actions/Selection order.

**Files:**
- Modify: `src/renderer/src/lib/shortcuts.ts`
- Test: `tests/shortcut-overrides.test.ts` (extend)

**Interfaces:**
- Produces:
  - `export interface EditableRow { action: ShortcutAction; descKey: string; keys: string; disabled: boolean; overridden: boolean }`
  - `export interface EditableGroup { group: BindingGroup; labelKey: string; rows: EditableRow[] }`
  - `export function editableShortcutRows(scheme: ShortcutScheme, overrides: SchemeOverrides, platform: ShortcutPlatform, t: TFunction): EditableGroup[]`

**Steps:**

- [ ] **Step 1: Write the failing tests.** Extend the top-of-file import to also include `editableShortcutRows`, then append:

```ts
test('editableShortcutRows yields one row per action in fixed group order', () => {
  const groups = editableShortcutRows('gmail', {}, 'linux', t)
  expect(groups.map((g) => g.group)).toEqual(['compose', 'navigation', 'actions', 'selection'])
  // no action appears twice within its group (e.g. openCheatSheet's ?/F1 collapse to one row)
  for (const g of groups) {
    const actions = g.rows.map((r) => r.action)
    expect(new Set(actions).size).toBe(actions.length)
  }
  // a non-overridden row shows its default (primary) key label, not overridden/disabled
  const actionsGroup = groups.find((g) => g.group === 'actions')!
  const archive = actionsGroup.rows.find((r) => r.action === 'archive')!
  expect(archive).toMatchObject({ disabled: false, overridden: false, keys: 'E' })
})

test('editableShortcutRows reflects a rebind and a disable', () => {
  const groups = editableShortcutRows('gmail', { archive: { keys: { key: 'y' } }, snooze: { keys: null } }, 'linux', t)
  const rows = groups.flatMap((g) => g.rows)
  const archive = rows.find((r) => r.action === 'archive')!
  expect(archive).toMatchObject({ overridden: true, disabled: false, keys: 'Y' })
  const snooze = rows.find((r) => r.action === 'snooze')!
  expect(snooze).toMatchObject({ overridden: true, disabled: true, keys: '' })
})
```

- [ ] **Step 2: Run to verify it fails.**

Run: `npx vitest run tests/shortcut-overrides.test.ts`
Expected: FAIL — `editableShortcutRows` not exported.

- [ ] **Step 3: Implement.** In `src/renderer/src/lib/shortcuts.ts`, after `findConflicts` (reuses the existing module-private `GROUP_ORDER` and the exported `GROUP_LABEL_KEYS`, `formatKeys`):

```ts
export interface EditableRow {
  action: ShortcutAction
  descKey: string
  /** Formatted key label; '' when disabled. */
  keys: string
  disabled: boolean
  /** The action has any override entry (drives the per-row Reset affordance). */
  overridden: boolean
}

export interface EditableGroup {
  group: BindingGroup
  labelKey: string
  rows: EditableRow[]
}

/**
 * One editable row per action of the active scheme, grouped in fixed order.
 * Built from the DEFAULT table (not applyOverrides output) so a disabled action
 * still appears and can be re-enabled. For a non-overridden action the row shows
 * its first default binding's key; a rebind shows the override key; a disable
 * shows an empty key with disabled=true.
 */
export function editableShortcutRows(
  scheme: ShortcutScheme,
  overrides: SchemeOverrides,
  platform: ShortcutPlatform,
  t: TFunction,
): EditableGroup[] {
  const defaults = bindingsForScheme(scheme)
  const groups: EditableGroup[] = []
  for (const group of GROUP_ORDER) {
    const rows: EditableRow[] = []
    const seen = new Set<ShortcutAction>()
    for (const b of defaults) {
      if (b.group !== group) continue
      if (seen.has(b.action)) continue
      seen.add(b.action)
      const ov = overrides[b.action]
      if (ov === undefined) {
        rows.push({ action: b.action, descKey: b.descKey, keys: formatKeys(b.keys, platform, t), disabled: false, overridden: false })
      } else if (ov.keys === null) {
        rows.push({ action: b.action, descKey: b.descKey, keys: '', disabled: true, overridden: true })
      } else {
        rows.push({ action: b.action, descKey: b.descKey, keys: formatKeys(ov.keys, platform, t), disabled: false, overridden: true })
      }
    }
    if (rows.length > 0) groups.push({ group, labelKey: GROUP_LABEL_KEYS[group], rows })
  }
  return groups
}
```

- [ ] **Step 4: Run tests to verify they pass.**

Run: `npx vitest run tests/shortcut-overrides.test.ts`
Expected: PASS. (If the `keys: 'E'`/`'Y'` assertions mismatch, confirm `formatKeys`/`chordLabel` uppercases single letters — it does; adjust the expected label to match `formatKeys` output if the engine's labeling differs.)

- [ ] **Step 5: Full suite + typecheck.**

Run: `npm run typecheck && npm test`
Expected: green.

- [ ] **Step 6: Commit**

```bash
git add src/renderer/src/lib/shortcuts.ts tests/shortcut-overrides.test.ts
git commit -m "feat: build editable shortcut rows for the customization modal"
```

---

### Task 6: `ShortcutSettingsModal` component + recorder + i18n strings

The React modal. No pure surface beyond Task 3–5 helpers, so verified by typecheck + full suite (wave-1/2/3 precedent). All new user-facing strings land here in en+nl.

**Files:**
- Create: `src/renderer/src/components/ShortcutSettingsModal.tsx`
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`

**Interfaces:**
- Consumes: `editableShortcutRows`, `chordFromEvent`, `validateChord`, `findConflicts`, `applyOverrides`, `bindingsForScheme`, `formatKeys`, `type ShortcutPlatform`, `type ChordEventInput` from `../lib/shortcuts`; `type ShortcutScheme` from `../../../shared/settings`; `type KeyChord, type ShortcutAction, type SchemeOverrides, type ShortcutOverrides` from `../../../shared/shortcuts`; `useT` from `../i18n`.
- Produces: `export function ShortcutSettingsModal(props: { scheme: ShortcutScheme; platform: ShortcutPlatform; overrides: ShortcutOverrides; onChange: (next: ShortcutOverrides) => void; onClose: () => void }): JSX.Element`

**Steps:**

- [ ] **Step 1: Add the i18n strings.** In `src/renderer/src/i18n/en.ts`, add a new section (a sensible spot is directly after the `// --- keyboard shortcuts ---` action-name block):

```ts
  // --- shortcut customization modal ---
  'app.customizeShortcuts.title': 'Customize shortcuts',
  'app.customizeShortcuts.desc': 'Rebind or turn off individual keyboard shortcuts for the current scheme.',
  'app.customizeShortcuts.button': 'Customize…',
  'shortcutEditor.title': 'Customize shortcuts',
  'shortcutEditor.resetAll': 'Reset all to defaults',
  'shortcutEditor.reset': 'Reset',
  'shortcutEditor.record': 'Record',
  'shortcutEditor.recording': 'Press keys…',
  'shortcutEditor.save': 'Save',
  'shortcutEditor.cancel': 'Cancel',
  'shortcutEditor.disable': 'Off',
  'shortcutEditor.disabled': 'Disabled',
  'shortcutEditor.mode.single': 'Single key',
  'shortcutEditor.mode.sequence': 'Two-key sequence',
  'shortcutEditor.capture.first': 'Press the first key…',
  'shortcutEditor.capture.second': 'Now press the second key…',
  'shortcutEditor.conflict': 'This key is used by {actions}. Saving removes it from {actions}.',
  'shortcutEditor.invalid.modifierOnly': 'Press a key together with the modifier, not the modifier alone.',
  'shortcutEditor.invalid.alt': 'Alt shortcuts aren’t supported.',
  'shortcutEditor.invalid.reserved': 'That combination is reserved by the system.',
  'shortcutEditor.invalid.gmailChord': 'The Gmail scheme uses single keys — Ctrl/⌘ combinations aren’t allowed here.',
```

In `src/renderer/src/i18n/nl.ts`, add the same keys at the same position (informal "je"):

```ts
  // --- shortcut customization modal ---
  'app.customizeShortcuts.title': 'Sneltoetsen aanpassen',
  'app.customizeShortcuts.desc': 'Wijzig of schakel losse sneltoetsen uit voor het huidige schema.',
  'app.customizeShortcuts.button': 'Aanpassen…',
  'shortcutEditor.title': 'Sneltoetsen aanpassen',
  'shortcutEditor.resetAll': 'Alles terugzetten naar standaard',
  'shortcutEditor.reset': 'Terugzetten',
  'shortcutEditor.record': 'Opnemen',
  'shortcutEditor.recording': 'Druk op toetsen…',
  'shortcutEditor.save': 'Opslaan',
  'shortcutEditor.cancel': 'Annuleren',
  'shortcutEditor.disable': 'Uit',
  'shortcutEditor.disabled': 'Uitgeschakeld',
  'shortcutEditor.mode.single': 'Eén toets',
  'shortcutEditor.mode.sequence': 'Reeks van twee toetsen',
  'shortcutEditor.capture.first': 'Druk op de eerste toets…',
  'shortcutEditor.capture.second': 'Druk nu op de tweede toets…',
  'shortcutEditor.conflict': 'Deze toets is in gebruik door {actions}. Bij opslaan wordt hij daar verwijderd.',
  'shortcutEditor.invalid.modifierOnly': 'Druk op een toets samen met de modifier, niet de modifier alleen.',
  'shortcutEditor.invalid.alt': 'Alt-sneltoetsen worden niet ondersteund.',
  'shortcutEditor.invalid.reserved': 'Die combinatie is gereserveerd door het systeem.',
  'shortcutEditor.invalid.gmailChord': 'Het Gmail-schema gebruikt losse toetsen — Ctrl/⌘-combinaties kunnen hier niet.',
```

- [ ] **Step 2: Create the component.** Write `src/renderer/src/components/ShortcutSettingsModal.tsx`:

```tsx
import { useEffect, useMemo, useRef, useState } from 'react'
import type { ShortcutScheme } from '../../../shared/settings'
import type { KeyChord, SchemeOverrides, ShortcutAction, ShortcutOverrides } from '../../../shared/shortcuts'
import { useT } from '../i18n'
import {
  applyOverrides,
  bindingsForScheme,
  chordFromEvent,
  editableShortcutRows,
  findConflicts,
  formatKeys,
  validateChord,
  type ChordEventInput,
  type ShortcutPlatform,
} from '../lib/shortcuts'

type Mode = 'single' | 'sequence'
type Candidate = KeyChord | [KeyChord, KeyChord]

// Modal for rebinding / disabling shortcuts of the active scheme. Same overlay
// shell as ShortcutCheatSheet (fixed backdrop, click-outside closes, capture-
// phase Escape so App's bubble-phase router never sees the key). All edits are
// computed against the props and pushed up via onChange; App persists them.
export function ShortcutSettingsModal({
  scheme,
  platform,
  overrides,
  onChange,
  onClose,
}: {
  scheme: ShortcutScheme
  platform: ShortcutPlatform
  overrides: ShortcutOverrides
  onChange: (next: ShortcutOverrides) => void
  onClose: () => void
}) {
  const t = useT()
  const schemeOverrides: SchemeOverrides = overrides[scheme]
  const groups = useMemo(() => editableShortcutRows(scheme, schemeOverrides, platform, t), [scheme, schemeOverrides, platform, t])

  // The action currently being recorded (null = not recording).
  const [recording, setRecording] = useState<ShortcutAction | null>(null)
  const [mode, setMode] = useState<Mode>('single')
  const [firstChord, setFirstChord] = useState<KeyChord | null>(null)
  const [invalidReason, setInvalidReason] = useState<string | null>(null)

  // Escape closes the modal (unless recording, where it cancels recording).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      if (recording) cancelRecording()
      else onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recording, onClose])

  function cancelRecording() {
    setRecording(null)
    setFirstChord(null)
    setInvalidReason(null)
  }

  function withScheme(next: SchemeOverrides): ShortcutOverrides {
    return { ...overrides, [scheme]: next }
  }
  function withoutAction(action: ShortcutAction): SchemeOverrides {
    const next = { ...schemeOverrides }
    delete next[action]
    return next
  }

  function commit(action: ShortcutAction, keys: Candidate) {
    const effective = applyOverrides(bindingsForScheme(scheme), schemeOverrides)
    const conflicts = findConflicts(effective, keys, action)
    if (conflicts.length > 0) {
      const names = conflicts.map((a) => t(descKeyFor(a))).join(', ')
      if (!confirm(t('shortcutEditor.conflict', { actions: names }))) return
    }
    let next: SchemeOverrides = { ...schemeOverrides, [action]: { keys } }
    for (const c of conflicts) next = { ...next, [c]: { keys: null } }
    onChange(withScheme(next))
    cancelRecording()
  }

  // descKey lookup for an action (for naming conflicts). Falls back to the raw
  // action if somehow not in the table.
  function descKeyFor(action: ShortcutAction): string {
    const b = bindingsForScheme(scheme).find((x) => x.action === action)
    return b ? b.descKey : action
  }

  // Record-mode keydown handler on the modal's recorder input.
  function onRecordKeyDown(e: React.KeyboardEvent) {
    if (!recording) return
    e.preventDefault()
    e.stopPropagation()
    const snap: ChordEventInput = { key: e.key, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, metaKey: e.metaKey, altKey: e.altKey }
    // Ignore lone modifier keydowns while waiting.
    if (snap.key === 'Control' || snap.key === 'Meta' || snap.key === 'Alt' || snap.key === 'Shift') return
    const v = validateChord(snap, scheme, platform)
    if (!v.ok) {
      setInvalidReason(v.reasonKey)
      return
    }
    setInvalidReason(null)
    const chord = chordFromEvent(snap)
    if (mode === 'single') {
      commit(recording, chord)
      return
    }
    if (firstChord === null) {
      setFirstChord(chord)
      return
    }
    commit(recording, [firstChord, chord])
  }

  function startRecording(action: ShortcutAction) {
    setRecording(action)
    setFirstChord(null)
    setInvalidReason(null)
  }
  function disable(action: ShortcutAction) {
    onChange(withScheme({ ...schemeOverrides, [action]: { keys: null } }))
  }
  function reset(action: ShortcutAction) {
    onChange(withScheme(withoutAction(action)))
  }
  function resetAll() {
    onChange(withScheme({}))
  }

  const recorderRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (recording) recorderRef.current?.focus()
  }, [recording])

  return (
    <div className="fixed inset-0 z-30 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('shortcutEditor.title')}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[80vh] w-[560px] overflow-y-auto rounded-2xl p-6"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 style={{ fontSize: 16, fontWeight: 600 }}>{t('shortcutEditor.title')}</h2>
          <button type="button" aria-label={t('common.close')} onClick={onClose} className="rounded-full px-2 py-1 text-[var(--text-2)] hover:bg-[var(--hover)]">
            ✕
          </button>
        </div>

        {groups.map((g) => (
          <div key={g.group} className="mb-4">
            <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-2)', textTransform: 'uppercase', letterSpacing: '.04em', marginBottom: 6 }}>
              {t(g.labelKey)}
            </div>
            {g.rows.map((row) => (
              <div key={row.action} className="flex items-center justify-between gap-2 py-1.5" style={{ borderTop: '1px solid var(--hairline)' }}>
                <span style={{ fontSize: 13 }}>{t(row.descKey)}</span>
                <div className="flex items-center gap-2">
                  {recording === row.action ? (
                    <div
                      ref={recorderRef}
                      tabIndex={0}
                      onKeyDown={onRecordKeyDown}
                      className="rounded-md px-2 py-1 text-[12px] outline-none"
                      style={{ background: 'var(--hover)', border: '1px solid var(--accent)' }}
                    >
                      <div className="mb-1 flex gap-1">
                        <button type="button" onClick={() => setMode('single')} aria-pressed={mode === 'single'} style={{ fontWeight: mode === 'single' ? 700 : 400 }}>
                          {t('shortcutEditor.mode.single')}
                        </button>
                        <span>·</span>
                        <button type="button" onClick={() => setMode('sequence')} aria-pressed={mode === 'sequence'} style={{ fontWeight: mode === 'sequence' ? 700 : 400 }}>
                          {t('shortcutEditor.mode.sequence')}
                        </button>
                      </div>
                      <div>
                        {invalidReason
                          ? t(invalidReason)
                          : mode === 'sequence' && firstChord === null
                            ? t('shortcutEditor.capture.first')
                            : mode === 'sequence'
                              ? t('shortcutEditor.capture.second')
                              : t('shortcutEditor.recording')}
                      </div>
                      <button type="button" onClick={cancelRecording} className="mt-1 text-[var(--text-2)]">
                        {t('shortcutEditor.cancel')}
                      </button>
                    </div>
                  ) : (
                    <>
                      <kbd
                        style={{ fontSize: 12, fontFamily: 'inherit', color: 'var(--text-2)', background: 'var(--hover)', borderRadius: 6, padding: '2px 8px' }}
                      >
                        {row.disabled ? t('shortcutEditor.disabled') : row.keys}
                      </kbd>
                      <button type="button" onClick={() => startRecording(row.action)} className="text-[12px] text-[var(--accent)] hover:underline">
                        {t('shortcutEditor.record')}
                      </button>
                      {!row.disabled && (
                        <button type="button" onClick={() => disable(row.action)} className="text-[12px] text-[var(--text-2)] hover:underline">
                          {t('shortcutEditor.disable')}
                        </button>
                      )}
                      {row.overridden && (
                        <button type="button" onClick={() => reset(row.action)} className="text-[12px] text-[var(--text-2)] hover:underline">
                          {t('shortcutEditor.reset')}
                        </button>
                      )}
                    </>
                  )}
                </div>
              </div>
            ))}
          </div>
        ))}

        <div className="mt-4 flex justify-end">
          <button type="button" onClick={resetAll} className="text-[12px] text-[var(--text-2)] hover:underline">
            {t('shortcutEditor.resetAll')}
          </button>
        </div>
      </div>
    </div>
  )
}
```


- [ ] **Step 3: Typecheck + full suite.**

Run: `npm run typecheck && npm test`
Expected: green (no new tests — React component; the pure helpers it calls are already covered).

- [ ] **Step 4: Commit**

```bash
git add src/renderer/src/components/ShortcutSettingsModal.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: add the shortcut customization modal"
```

---

### Task 7: Wire the button, App state, router + cheat-sheet overrides

The final glue: the Settings → App button, the lifted `shortcutEditorOpen` state, passing overrides into `routeShortcut` and `ShortcutCheatSheet`, rendering the modal, folding the editor into `overlayOpen`, and the save path. Verified by typecheck + full suite.

**Files:**
- Modify: `src/renderer/src/components/settings/AppTab.tsx`
- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/components/ShortcutCheatSheet.tsx`

**Interfaces:**
- Consumes: `ShortcutSettingsModal` (Task 6); `applyOverrides`, `bindingsForScheme`, `cheatSheetGroups` (existing); App's settings setter (the same `Partial<Settings>` handler App passes to `SettingsView`/`AppTab` — referred to here as `changeSettings`).
- Produces: AppTab prop `onCustomizeShortcuts: () => void`; App state `shortcutEditorOpen`.

**Steps:**

- [ ] **Step 1: AppTab button.** In `src/renderer/src/components/settings/AppTab.tsx`, add `onCustomizeShortcuts: () => void` to the component's props type (alongside `settings` and `onChange`), and add a `<Row>` directly after the existing `app.scheme` Row (before `<AboutSection />`):

```tsx
      <Row
        title={t('app.customizeShortcuts.title')}
        description={t('app.customizeShortcuts.desc')}
        control={
          <button type="button" onClick={onCustomizeShortcuts} style={selectStyle()}>
            {t('app.customizeShortcuts.button')}
          </button>
        }
      />
```

Add `onCustomizeShortcuts` to the destructured params. (`selectStyle()` is the same helper the scheme `<select>` uses — reuse it for a consistent control look.)

- [ ] **Step 2: Thread the prop from wherever AppTab is rendered.** `AppTab` is rendered inside `SettingsView`. Add an `onCustomizeShortcuts: () => void` prop to `SettingsView` (pass-through to `AppTab`) and forward it. (Grep `AppTab` and `SettingsView` usages; wire the prop straight through — no logic, just plumbing. If `SettingsView` already forwards an `onChange`/settings bundle, add this callback beside it.)

- [ ] **Step 3: App state + render.** In `src/renderer/src/App.tsx`:

(a) Add state, directly after `const [moveToOpen, setMoveToOpen] = useState(false)`:

```ts
  const [shortcutEditorOpen, setShortcutEditorOpen] = useState(false)
```

(b) Pass `onCustomizeShortcuts={() => setShortcutEditorOpen(true)}` down through the `SettingsView` render (to reach AppTab).

(c) In the `routeShortcut({ … })` input object (App.tsx ~line 928), add the `overrides` field right after `scheme: ctx.settings.shortcutScheme,`:

```ts
          overrides: ctx.settings.shortcutOverrides[ctx.settings.shortcutScheme],
```

(d) Fold the editor into `overlayOpen` (the router must stay inert while the modal is open). Change the `overlayOpen` line to append `|| ctx.shortcutEditorOpen`:

```ts
            overlayOpen: ctx.cheatSheetOpen || ctx.previewOverlayOpen || ctx.moveToOpen || ctx.shortcutEditorOpen,
```

Add `shortcutEditorOpen,` to BOTH the `shortcutCtxRef` `useRef({ … })` initializer and the `shortcutCtxRef.current = { … }` assignment (next to `cheatSheetOpen`).

(e) Render the modal, directly after the `{cheatSheetOpen && (<ShortcutCheatSheet … />)}` block:

```tsx
      {shortcutEditorOpen && (
        <ShortcutSettingsModal
          scheme={settings.shortcutScheme}
          platform={SHORTCUT_PLATFORM}
          overrides={settings.shortcutOverrides}
          onChange={(next) => changeSettings({ shortcutOverrides: next })}
          onClose={() => setShortcutEditorOpen(false)}
        />
      )}
```

Add the import at the top: `import { ShortcutSettingsModal } from './components/ShortcutSettingsModal'`. Use the actual name of App's settings setter in `onChange` (the same one used by `toggleSidebar`'s `changeSettings({ sidebarCollapsed })` call — confirm it is `changeSettings` and matches the setter passed to `SettingsView`).

- [ ] **Step 4: Cheat sheet reflects overrides.** In `src/renderer/src/components/ShortcutCheatSheet.tsx`:

Add an `overrides: SchemeOverrides` prop (import `type { SchemeOverrides } from '../../../shared/shortcuts'`), add `applyOverrides` to the existing `../lib/shortcuts` import, and change the groups line to:

```ts
  const groups = cheatSheetGroups(applyOverrides(bindingsForScheme(scheme), overrides), platform, t)
```

Then, at the `<ShortcutCheatSheet … />` render site in `App.tsx`, pass `overrides={settings.shortcutOverrides[settings.shortcutScheme]}`.

- [ ] **Step 5: Typecheck + full suite.**

Run: `npm run typecheck && npm test`
Expected: green.

- [ ] **Step 6: Commit**

```bash
git add src/renderer/src/App.tsx src/renderer/src/components/settings/AppTab.tsx src/renderer/src/components/settings/SettingsView.tsx src/renderer/src/components/ShortcutCheatSheet.tsx
git commit -m "feat: open a shortcut customization modal from settings"
```

(Adjust the `git add` list to the actual file that declares `SettingsView` if it is not `settings/SettingsView.tsx`.)

---

## Final verification (after Task 7)

- [ ] `npm run typecheck` — clean.
- [ ] `npm test` — full suite green.
- [ ] Spec cross-check:
  - Data model: `Settings.shortcutOverrides` per-scheme, per-action, default `{ gmail: {}, outlook: {} }`, no migration ✔ (Task 2)
  - Type extraction to `shared/shortcuts.ts`, no layering cycle ✔ (Task 1)
  - `applyOverrides` collapse-to-one + order preserved; router + cheat sheet both merge ✔ (Tasks 3, 7)
  - `chordFromEvent` / `validateChord` (reserved, alt, modifier-only, gmail-ctrl) / `findConflicts` (single + sequence, ignores self + disabled) ✔ (Task 4)
  - `editableShortcutRows` shows disabled actions ✔ (Task 5)
  - Modal: single/sequence recorder, warn-and-steal, per-row + reset-all, Escape via capture ✔ (Task 6)
  - Button in Settings → App; `shortcutEditorOpen` lifted; `overlayOpen` includes it; save via the settings setter ✔ (Task 7)
  - i18n en+nl for every new string ✔ (Task 6)
- [ ] Manual smoke (deferred to the user, WSL2): Settings → App → Customize… → rebind Archive to `y`, confirm the cheat sheet shows `Y` and `y` archives while `e` no longer does; disable a shortcut and confirm it stops firing; assign a used key and confirm the warn-and-steal dialog; reset-all restores defaults; switch scheme and confirm the other scheme is unaffected.

## Notes / deliberate decisions

- **`overrides` is optional on `ShortcutInput`** (defaults to `{}`), so the ~5 existing router test fixtures compile unchanged; only the new route-level tests pass it.
- **`validateChord` takes the key-event snapshot, not a `KeyChord`** — `KeyChord` has no `alt` field, and the alt / modifier-only rejections need the raw event. `chordFromEvent` is applied only after validation passes.
- **`editableShortcutRows` is built from the DEFAULT table overlaid with overrides**, not from `applyOverrides` output — otherwise a disabled action would vanish from the list and could never be re-enabled.
- **A non-overridden multi-binding action (e.g. `?`+`F1`) shows its primary (first) key** in the editor; rebinding collapses it to one. The cheat sheet still shows all default keys for non-overridden actions.
- **Steal disables the previous owner** (`{ keys: null }`) since one action = one key; the warning names it and the user can rebind it afterward.
