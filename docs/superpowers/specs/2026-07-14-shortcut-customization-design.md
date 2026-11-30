# Shortcut customization — design

**Date:** 2026-07-14
**Status:** Approved

## Goal

The app ships two shortcut schemes (`gmail` / `outlook`) with fixed binding
tables. Users want to tailor those bindings: change the key for an action,
turn an action off, and reset back to the scheme default. This design adds a
**"Customize shortcuts…"** button in Settings → App that opens a modal for
rebinding and enabling/disabling every action of the active scheme, layered as
a persisted **override** on top of the scheme's defaults.

Scope (agreed):

- **Rebind + enable/disable** per action. No creating brand-new actions.
- **Rebind sequences too** — the recorder captures a single chord *or* a
  two-key sequence (e.g. `g` then `i`).
- **Per-scheme overrides** — customizing while on `gmail` affects only the
  gmail table; `outlook` keeps its own overrides. Stored as two maps.
- **Conflicts: warn + steal** — assigning a key already used by another action
  warns and, on confirm, the new binding wins and the previous owner loses that
  key.

Out of scope for this design: adding actions that don't exist, editing `when`
guards, and any change to the scheme-switching or global shortcuts on/off
toggle (both already exist).

## Prerequisite / ordering

The **shortcut-schemes Wave 3 plan**
(`docs/superpowers/plans/2026-07-14-shortcut-schemes-wave3.md`) executes
**first**, as its own standalone plan. Wave 3 adds 7 actions (report spam,
mute, important/not-important, delete-forever, move-to, print, sync-now) to the
`ShortcutAction` union and the binding tables. Because the customization editor
is driven entirely by the binding tables, those actions then appear in the
modal automatically — no extra work. Customization does not *strictly* depend
on Wave 3, but doing Wave 3 first avoids a second pass over the union and the
editor rows. This design operates over whatever actions exist in the binding
tables at implementation time.

## Architecture

### Data model

Settings persist JSON-encoded in a key/value table; `getSettings` falls back to
`DEFAULT_SETTINGS` for any missing key, so a new nested field needs **no
migration code** — only a default.

Add to `Settings` (`src/shared/settings.ts`):

```ts
shortcutOverrides: ShortcutOverrides   // default: { gmail: {}, outlook: {} }
```

with the override shape:

```ts
// A single action's override: a rebound key, or explicitly disabled.
export type ShortcutOverride =
  | { keys: KeyChord | [KeyChord, KeyChord] }   // rebound
  | { keys: null }                              // disabled

// Per-scheme, per-action. Absent action = scheme default applies.
export type SchemeOverrides = Partial<Record<ShortcutAction, ShortcutOverride>>

export type ShortcutOverrides = {
  gmail: SchemeOverrides
  outlook: SchemeOverrides
}
```

`DEFAULT_SETTINGS.shortcutOverrides = { gmail: {}, outlook: {} }`.

### Type extraction (the one forced refactor)

`ShortcutAction` and `KeyChord` currently live in the renderer's
`src/renderer/src/lib/shortcuts.ts`. `src/shared/settings.ts` cannot import
*up* into the renderer — the engine already imports `ShortcutScheme` *down*
from shared, so the reverse would be a layering cycle.

Fix: extract **only those two pure type definitions** into a new
`src/shared/shortcuts.ts` (no logic). `lib/shortcuts.ts` imports them from
there and re-exports them, so every existing import site keeps working
unchanged. The binding tables (`gmailBindings`/`outlookBindings`), the router,
and the cheat-sheet helpers all stay in `lib/shortcuts.ts`.

`ShortcutOverride` / `SchemeOverrides` / `ShortcutOverrides` also live in
`src/shared/shortcuts.ts` (they reference `ShortcutAction`/`KeyChord`), and
`shared/settings.ts` imports them from there.

### Merge model — one action = one effective binding

Rebinding replaces an action's **entire** binding set with the single new
chord/sequence. Consequences, accepted for predictability:

- An action with two defaults collapses to one key once customized
  (cheat-sheet `?`+`F1`; outlook trash `Delete`+`Ctrl+D`; outlook gotoInbox
  sequence + `Ctrl+Shift+I`). Reset restores all defaults for that action.
- The binding tables remain the single source of truth: routing *and* the
  cheat sheet both render the merged (effective) table, so custom keys and
  disabled actions show up in the cheat sheet automatically.

### Engine changes (pure, node-env-testable)

All new functions live in `lib/shortcuts.ts` and touch no DOM.

- **`applyOverrides(bindings: Binding[], overrides: SchemeOverrides): Binding[]`**
  — the merge choke point. Walks the scheme's default table in order; for each
  binding whose `action` has an override:
  - `{ keys: null }` → drop the binding (disabled).
  - `{ keys }` → the action is emitted **once** with the new keys at the
    position of its *first* default binding; later default bindings for the
    same action are dropped (collapse-to-one). `descKey`, `group`, and `when`
    are carried from the action's first default binding.
  - Actions without an override pass through unchanged.
  Table order is otherwise preserved, so Escape-priority
  (`closeThread` before `clearSearch`) and the reserved-chord filtering in
  `cheatSheetGroups` keep working.

- **`chordFromEvent(e: { key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): KeyChord`**
  — pure extraction; `ctrl = ctrlKey || metaKey`, `shift` set only when true.
  The recorder's single impure edge (a real `KeyboardEvent`) feeds this.

- **`validateChord(chord: KeyChord, scheme: ShortcutScheme, platform: ShortcutPlatform): { ok: true } | { ok: false; reasonKey: string }`**
  — rejects chords the engine would never fire, so the modal can't set a dead
  key: reserved chords (`Ctrl+W` always; `Ctrl/Cmd+Q` off Windows), alt chords,
  modifier-only keys, and — in the **gmail** scheme only — any ctrl/meta chord
  (scheme policy). `reasonKey` is an i18n key. For a sequence, both chords are
  validated.

- **`findConflicts(effective: Binding[], keys: KeyChord | [KeyChord, KeyChord], exceptAction: ShortcutAction): ShortcutAction[]`**
  — the distinct other actions in the effective table whose keys match the
  candidate (single vs single by `sameChord`; sequence vs sequence by both
  chords). Ignores `exceptAction` and disabled actions. Drives warn-and-steal.

- **`editableShortcutRows(scheme, overrides, platform, t): EditableGroup[]`**
  — presentation builder for the modal. Groups (fixed Compose / Navigation /
  Actions / Selection order) of rows, one per **action** in the effective
  table:

  ```ts
  interface EditableRow {
    action: ShortcutAction
    descKey: string
    keys: string            // formatted label, '' when disabled
    disabled: boolean       // override is { keys: null }
    overridden: boolean     // action has any override (drives the Reset control)
  }
  ```

### Routing & cheat sheet wiring

- `ShortcutInput` gains `overrides: SchemeOverrides` (the **active scheme's**
  map). `routeShortcut` computes
  `routeWithBindings(applyOverrides(bindingsForScheme(scheme), overrides), …)`.
  `App` passes `settings.shortcutOverrides[settings.shortcutScheme]`.
- `ShortcutCheatSheet` renders
  `cheatSheetGroups(applyOverrides(bindingsForScheme(scheme), overrides), …)`,
  so it always reflects the user's customizations.

### The modal — `ShortcutSettingsModal.tsx`

Same overlay pattern as `ShortcutCheatSheet`: fixed backdrop, click-outside
closes, capture-phase Escape (`stopPropagation` so App's bubble-phase router
never sees it). Content comes from `editableShortcutRows`. Each row renders:

- localized action name (`descKey`) and current key label (or a "Disabled" pill)
- **Record** button, an **enable/disable** toggle, and a **Reset** control shown
  only when `overridden`

Footer: **"Reset all to {scheme} defaults"** and Close.

**Key capture (recorder):** an inline recorder with an explicit
**Single key / Two-key sequence** segmented toggle (default single). Single mode
captures one chord; sequence mode captures two in turn ("Press first key…" →
"Press second key…"). Modifier-only keydowns are ignored while waiting. Each
keystroke runs `chordFromEvent` → `validateChord`; an invalid chord shows the
localized `reasonKey` inline and is not accepted. Before committing a valid
chord/sequence, `findConflicts` runs; a hit shows the warn-and-steal confirm.

The explicit toggle is chosen over auto-detecting a sequence from keystroke
timing: it is unambiguous, keeps the recorder simple, and needs no timeout
heuristic.

**Warn + steal:** one action = one effective binding, so stealing a key means
the previous owner loses its only binding. On confirm, **two** writes apply
atomically to `shortcutOverrides`: the edited action gets `{ keys }`, and each
conflicting action gets `{ keys: null }` (disabled). The warning names the
losers explicitly (e.g. "This removes the key from *Reply*."). The user can
then give a stolen action a new key.

**Persistence:** the modal reads `settings.shortcutOverrides` and the active
`shortcutScheme`, and writes via the same `onChange({ shortcutOverrides })` path
`AppTab` already uses. Per-row reset deletes that action's entry from the active
scheme map; reset-all replaces the active scheme map with `{}`.

### Button placement & open/close wiring

A settings row in **Settings → App**, directly under the scheme dropdown:
"Customize shortcuts…" with a button control. The open state
(`shortcutEditorOpen`) lifts to `App` exactly like the existing `cheatSheetOpen`
— `AppTab` receives an `onOpenShortcutEditor` callback, `App` renders
`<ShortcutSettingsModal>` and folds `shortcutEditorOpen` into the router's
`overlayOpen` expression so shortcuts stay inert while editing.

## i18n

All new strings in `src/renderer/src/i18n/en.ts` and `nl.ts` (informal "je",
nl key-parity type-enforced), per `.claude/skills/localizing-ui-strings`:

- Button + modal chrome: `app.customizeShortcuts.title` / `.desc` / `.button`,
  `shortcutEditor.title`, `shortcutEditor.resetAll`, `shortcutEditor.reset`,
  `shortcutEditor.disable`, `shortcutEditor.disabled`, `shortcutEditor.record`.
- Recorder: `shortcutEditor.mode.single`, `shortcutEditor.mode.sequence`,
  `shortcutEditor.capture.first`, `shortcutEditor.capture.second`,
  `shortcutEditor.capture.hint`.
- Conflict/steal: `shortcutEditor.conflict` (with the interpolated action
  name(s)).
- Validation reasons (`validateChord` `reasonKey`s): `shortcutEditor.invalid.reserved`,
  `.alt`, `.modifierOnly`, `.gmailChord`.

Group labels reuse the existing `shortcuts.group.*` keys.

## Testing

`tests/shortcut-overrides.test.ts` (vitest, node env — pure only):

- `applyOverrides`: rebind replaces keys at the first-default position; disable
  drops the action; collapse-to-one for multi-binding actions
  (`?`+`F1`, outlook `Delete`+`Ctrl+D`); no-override pass-through; table order
  and Escape-priority preserved; empty overrides ≡ defaults.
- `validateChord`: each rejection (reserved `Ctrl+W`; `Ctrl+Q` on linux/mac vs
  allowed on windows; alt; modifier-only); gmail rejects ctrl/meta while outlook
  accepts a listed-style chord; a valid single and a valid sequence pass.
- `findConflicts`: single-chord conflict; sequence conflict; ignores
  `exceptAction`; ignores disabled actions; empty when free.
- `chordFromEvent`: `ctrl = ctrlKey||metaKey`; shift only when set.
- `editableShortcutRows`: one row per action, correct group order, `keys`
  formatted, `disabled`/`overridden` flags reflect the override map.

Plus:

- Settings round-trip test for `shortcutOverrides` (get→set→get; missing-key
  fallback to `{ gmail: {}, outlook: {} }`).
- A route-level test: an override changes what `routeShortcut` returns (rebound
  key routes to the action; disabled action no longer routes; stolen key routes
  to the new owner, not the old).

The modal, recorder DOM, and AppTab button are verified by `npm run typecheck`
plus the full suite (Wave-1/2 precedent: no jsdom, React glue is not unit
tested).

## Error handling / edge cases

- **Invalid persisted override** (hand-edited store, or a chord that a scheme
  switch made illegal — e.g. a gmail ctrl chord): `applyOverrides` still emits
  it, but the router's existing chord policy simply never fires it. The editor
  shows it as the current key; the user can re-record or reset. No crash, no
  special-casing.
- **Override referencing an action no longer in the union** (e.g. a downgrade):
  `getSettings` keeps it as opaque JSON; `applyOverrides` ignores map entries
  with no matching binding. Harmless.
- **Scheme switch:** each scheme reads its own map, so switching instantly shows
  that scheme's customizations. No pending-state coupling.
- **Reserved / alt / gmail-ctrl chords** can never be *saved* (`validateChord`
  blocks them at capture), so they can only arrive via a hand-edited store —
  covered by the point above.
