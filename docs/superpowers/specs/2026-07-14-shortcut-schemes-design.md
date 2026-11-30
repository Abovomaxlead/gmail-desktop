# Shortcut schemes: Gmail & classic Outlook — design

**Date:** 2026-07-14
**Status:** Approved (full parity scope, classic desktop Outlook style)

## Goal

Many users migrated from classic Outlook for Windows and have its chords in muscle memory; others use Gmail-style keys. The app gets a `shortcutScheme` setting — `'gmail' | 'outlook'` — selectable in Settings → App next to the existing shortcuts on/off toggle. Full parity: every shortcut of the chosen scheme whose action exists in (or can be added to) the app.

## Architecture

### Keymap engine (replaces the switch in `lib/shortcuts.ts`)

The current `routeShortcut()` hardcodes ten bindings in a switch. It becomes an interpreter over per-scheme binding tables, staying a pure module (no DOM, node-env-testable):

```ts
type KeyChord = { key: string; shift?: boolean; ctrl?: boolean }   // ctrl ≡ CmdOrCtrl
type Binding = {
  keys: KeyChord | [prefix: KeyChord, then: KeyChord]              // tuple = two-key sequence
  // prefix is a full chord, not just a character: Gmail's prefixes are plain
  // keys (`g`, `*`) but Outlook's folder-jump is Ctrl+Y followed by a letter
  action: ShortcutAction
  when?: (ui: ShortcutUiState) => boolean                          // e.g. hasOpenThread
  descKey: string                                                  // i18n key for the cheat sheet
}
```

`gmailBindings: Binding[]` and `outlookBindings: Binding[]` are the single source of truth for (a) runtime routing, (b) the cheat-sheet overlay, (c) the tests.

### Sequences (`g` then `i`, `*` then `a`)

The router becomes `routeShortcut(input, pending: PendingPrefix | null) → { action: ShortcutAction | null; pending: PendingPrefix | null }` where `PendingPrefix = { prefix: KeyChord; at: number }` and `input.now` is threaded in (pure, injectable in tests). A prefix expires after 1500 ms. App.tsx keeps the pending value in the existing ref. Only keys that appear as a tuple prefix in the active scheme start a sequence; a non-matching second key cancels it and is re-routed as a fresh keystroke.

### Chord policy (the scheme-defining difference)

- **Gmail scheme:** today's rule stands — any Ctrl/Meta/Alt chord returns null (single keys and Shift-pairs only).
- **Outlook scheme:** chords listed in `outlookBindings` are claimed (`preventDefault`) **inside the mail window**; everything else still falls through. Deliberate overrides, straight from the research: Ctrl+R (reply), Ctrl+Shift+R (reply all), Ctrl+F (forward — classic Outlook's trap, intentionally not find), Ctrl+N (compose), Ctrl+E / F3 (search), Ctrl+Q / Ctrl+U (read/unread), Ctrl+D (delete), Ctrl+Y (go to folder), Delete / Shift+Delete, Backspace (archive).
- **Never claimed in any scheme:** Ctrl+Q on Linux when it would shadow quit is guarded — the binding is skipped if the platform routes it to app quit; Ctrl+C/V/X/A/Z inside inputs; Ctrl+W; DevTools chords in dev builds.
- Suppression rules are unchanged: `shortcutsEnabled=false` → inert; composer open → inert; focus in input/contentEditable → inert (the composer keeps owning its own Ctrl+Enter etc.). Escape priority (close thread → clear search) is identical in both schemes.

### Setting & UI

- `shared/settings.ts`: `shortcutScheme: 'gmail' | 'outlook'`, default `'gmail'`, with store migration and round-trip test.
- Settings → App: a dropdown row under the existing "Keyboard shortcuts" toggle. All strings via i18n (en + nl) per the localizing-ui-strings standard.

### Cheat-sheet overlay

`?` (both schemes) and F1 open a modal listing the **active scheme's** bindings, generated from the binding table, grouped (Compose / Navigation / Actions / Selection), with localized action names via each binding's `descKey`. Owns Escape via capture phase (same pattern as LabelsMenu).

## Delivery waves

**Wave 1 — engine + switcher.** Keymap engine with sequence + chord support, `shortcutScheme` setting + dropdown, both schemes covering today's ten actions (Gmail: c / / j k e # r s Esc; Outlook: Ctrl+N, Ctrl+E, ↑↓, Backspace, Delete, Ctrl+R, Insert→star, Esc), cheat-sheet overlay, full test coverage.

**Wave 2 — parity for existing capabilities.** Actions the app already has handlers/UI for:

| Action | Gmail | Outlook | Existing hook |
|---|---|---|---|
| Reply all | `a` | Ctrl+Shift+R | `reply(msg, all=true)` |
| Forward | `f` | Ctrl+F | `forward(msg)` |
| Mark read/unread | Shift+i / Shift+u | Ctrl+Q / Ctrl+U | `api.setThreadRead` |
| Go to Inbox/Starred/Snoozed/Sent/Drafts/All | `g` then i/s/b/t/d/a | Ctrl+Y then letter; Ctrl+Shift+I → Inbox | `setView` |
| Snooze | `b` | — (no classic equivalent) | `snooze()` |
| Undo last action | `z` | Ctrl+Z (outside inputs) | toast undo path |
| Select conversation / select all | `x`; `*` then a/n/r/u | Ctrl+Spacebar; Ctrl+A | ThreadList selection |
| Labels menu | `l` | — | LabelsMenu |
| Next/prev message in thread | `n` / `p` | Ctrl+. / Ctrl+, | reader message expand/collapse |
| Archive + advance | `[` / `]` | — | archive + open next |

**Wave 3 — new actions to build** (each needs API/IPC/UI work, not just a binding):

| Action | Gmail | Outlook | New work |
|---|---|---|---|
| Report spam | `!` | Ctrl+Alt+J (not junk) | Gmail modify SPAM label + IPC + toast |
| Mute | `m` | — | Gmail MUTE label + IPC |
| Important / not important | `+` / `-` | — | IMPORTANT label + IPC |
| Delete forever | — | Shift+Delete | messages.delete IPC + confirm dialog |
| Move to folder/label | `v` | Ctrl+Shift+V | move-to menu (reuses labels data) |
| Print | — | Ctrl+P | window.print of reader / print IPC |
| Sync now | — | F9 | trigger existing sync loop manually |

Compose-in-new-window (`d` / Ctrl+Shift+M) is out of scope: the app is single-window; both keys map to plain compose instead.

Anything with no meaningful app equivalent (Tasks, chat targets, inbox-section tabs, superstar cycling, ribbon KeyTips, Send/Receive groups) is explicitly out of scope; the cheat sheet simply doesn't list it.

## Testing

- Pure router tests per scheme: every binding routes to its action; suppression rules; sequence start/complete/timeout/cancel (injected `now`); chord fall-through in Gmail mode; Ctrl+Q guard.
- Settings round-trip + migration test.
- Cheat-sheet content test: every binding has a `descKey` that exists in en.ts (and nl parity is type-enforced).

## Error handling / edge cases

- Prefix pending + click elsewhere: pending clears on any routed action and on timeout; stale prefixes can't fire minutes later.
- Layout independence: match on `e.key` (produced character) as today — `#` is Shift+3 on US but its own key elsewhere; matching the character keeps it layout-correct.
- Scheme switch while a prefix is pending: pending clears when the setting changes.
