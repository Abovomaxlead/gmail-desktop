# Compose pickers: modals, viewport safety and layout previews

Date: 2026-07-29
Status: approved
Branch: `worktree-compose-redesign` (PR #20)

## Context

The six compose pickers shipped as popovers anchored to their toolbar button with
`absolute bottom-full left-0` (or `right-full` for the labels submenu). None of them
consults the viewport. The layout button sits at the right of the toolbar, so its 360 px
panel runs off the window edge, and the labels submenu flies out past the other edge.
Both were reported from a native run, with a screenshot.

Two of the pickers are also simply too cramped: the compose panel is ~560 px wide, and a
Drive file browser and a week of time slots do not fit in a 300–360 px popover hanging off
a toolbar button.

## Decisions

Confirmed with the user:

1. **Drive, propose-times and layout become modals**, centred over the whole app window
   with a dark backdrop — not over the compose panel, which is the cramped thing.
2. **Labels stays inside the more-options menu**, but stops being a flyout.
3. **Layout previews render the real template HTML**, scaled down — not hand-drawn
   skeletons, which would drift from the templates they depict.

## Scope

### 1. Shared `ComposeModal` shell

New `src/renderer/src/components/compose/ComposeModal.tsx`. Reuses the modal convention
already established by `ShortcutCheatSheet`, `ShortcutSettingsModal`, `MoveToMenu` and
`LabelManager`:

- Backdrop `fixed inset-0 grid place-items-center bg-black/40`, click closes.
- Card `w-[640px] max-w-[90vw] max-h-[80vh]`, header with title + close button, scrollable
  body, `onClick` stopped on the card so a click inside never reaches the backdrop.
- **Escape via a capture-phase listener with `stopPropagation`**, matching
  `ShortcutCheatSheet`. This is not decoration: `App` runs a bubble-phase shortcut router,
  and the composer has its own key handling. Without capture + stop, one Escape would both
  close the modal and trigger whatever else is listening.
- Renders `null` when closed.

All three modals mount through it, so their behaviour cannot drift apart.

**z-index:** the compose panel's own popovers use `z-40`/`z-50`, and `QuickSettings` uses
`z-[60]`. The modal sits at `z-[55]` — above anything the composer draws, below the
quick-settings drawer.

### 2. Drive picker → modal

Same data flow (`api.driveListRecent` / `api.driveSearch`), same debounce, same
forward-only sequence guard, same scope-error and load-failure states. Only the container
and row layout change: full-width rows with the type icon, file name and a locale-formatted
modified date, with room to actually read them.

The sequence ref must still be bumped on close, as it is today.

### 3. Propose-times picker → modal

Same `api.calendarOpenSlots` flow and states. Day columns get real width; slots render as a
grid rather than a cramped column. Footer keeps the interpolated `{count} geselecteerd`
count and the Insert button, disabled at zero.

### 4. Layout picker → modal with real previews

Each template renders as a card: its actual HTML inside a fixed ~160×200 box, scaled with
`transform: scale()` + `transform-origin: top left`, wrapped in `overflow: hidden` and
`pointer-events: none` so the preview is inert. Because the preview *is* the template, it
cannot drift from what applying it produces.

Saved templates get previews too.

**Preview HTML is sanitized.** A preview injects HTML into app chrome via
`dangerouslySetInnerHTML`. Built-in templates are our own strings, but a saved template is
whatever was in the user's compose body — possibly a Drive chip or a remote image. This
codebase already has a boundary for exactly this: `src/shared/html.ts`, used by both the
message reader and the signature editor precisely because they inject via `innerHTML`.
Previews go through the same sanitizer. This is the one part of this change with a pure,
testable core.

Tabs (built-in / saved), rename, delete-with-confirm and save-current all keep their
current behaviour.

### 5. Labels submenu → inline expansion

`LabelMenu` currently renders `absolute right-full top-0`, a flyout beside the
more-options menu, which is what runs off-screen. It becomes a section that expands
**inside** the more-options menu, below the Labels row, with its own `max-h` and scroll.

This is chosen over computing a safe position: the overflow becomes structurally
impossible rather than arithmetically avoided, and it needs no measurement, no resize
listener and no positioning library.

### 6. Link and image popovers — unchanged

Their buttons sit at the left of the toolbar and their 280 px panels fit. Changing them
would be churn.

## Out of scope

- A general anchored-positioning engine. One menu needed fixing and it was fixed by
  removing the flyout, not by measuring.
- Making link/image modals.
- Any change to the underlying data flows, IPC, or scopes.

## Testing

Honest accounting: most of this is untestable under this project's conventions, which
have no React component tests. Typecheck, build, and the user's native smoke are the real
verification.

What *is* testable and will get tests:

- Preview sanitization: a saved template containing a script tag, an inline event handler
  and a `javascript:` href renders inert.

Everything else — modal centring, Escape handling, preview scaling, the inline labels
section — is verified by typecheck, build and manual smoke. Saying so up front is better
than implying a green suite covers it.

## Risks

- **Escape handling.** Getting the capture/stopPropagation wrong closes the compose window
  along with the modal. Follow `ShortcutCheatSheet` exactly.
- **Preview cost.** Five built-in previews plus N saved ones render real HTML on every
  open. The templates are small and static; if this ever bites, the fix is to render
  previews lazily per tab, not to abandon them.
