# Right-click context menus — design

**Date:** 2026-07-16
**Branch:** `worktree-context-menus`
**Status:** approved (scope), pending spec review

## Goal

Add right-click (context) menus to the app, matching Gmail's behaviour:

1. **Label context menu** (right-click a label in the sidebar) — colour, list-visibility
   toggles, edit, delete, add sublabel, and **share a label to another connected account
   without dragging**.
2. **Message context menu** (right-click a thread row in the list) — the actions that
   already have backends, plus "search emails from sender".

Reference screenshots: Gmail's label menu (afbeelding 1) and message menu (afbeelding 2).

## Scope decisions (confirmed with user)

- **"Share label with someone else"** = copy the label **and its messages** to one of the
  user's **other connected accounts** (company accounts), triggered from a menu item
  instead of drag-and-drop. Not true multi-user Gmail sharing (Gmail has no such API).
- **Message menu = existing-backend actions only**, plus search-from-sender. **Excluded:**
  "Add to Tasks" (no backend), "Move to tab/category", "Forward as attachment",
  "Open in new window".
- **Label menu includes show/hide visibility**, so `labelListVisibility` and
  `messageListVisibility` must be wired through the backend (new work).
- **One feature branch, one draft PR.**

## Prerequisite status (resolved)

The cross-account label-copy backend (`src/main/sync/label-copy.ts`,
`previewLabelCopy`/`startLabelCopy` in `api.ts`, `labelDrag.ts`) is **already present** on
this branch's base (origin/main includes the PR #8 merge `fa9583c`). No separate merge is
needed — the share menu item reuses these functions directly.

## Architecture

### A. Reusable `ContextMenu` primitive

New component `src/renderer/src/components/ContextMenu.tsx` plus a `useContextMenu` hook.

- Rendered in a fixed-position layer at the cursor `{x, y}` taken from the
  `onContextMenu` event (`e.preventDefault()` to suppress the OS menu).
- **Viewport flipping:** if the menu (or a submenu) would overflow the right/bottom edge,
  flip it to open leftwards/upwards.
- **Dismissal:** outside-click (`mousedown` listener) and capture-phase `Escape` that
  `stopPropagation()`s — mirrors `AccountSwitcher.tsx:59-81` so the global shortcut
  router never sees the key.
- **Item model** (data-driven, so both call sites just pass an array):
  ```ts
  type MenuItem =
    | { kind: 'action'; id: string; label: string; icon?: ReactNode;
        disabled?: boolean; danger?: boolean; onSelect: () => void }
    | { kind: 'check'; id: string; label: string; checked: boolean; onSelect: () => void }
    | { kind: 'submenu'; id: string; label: string; icon?: ReactNode; items: MenuItem[] }
    | { kind: 'separator' }
  ```
- **Keyboard nav:** Up/Down to move, Right/Enter to open submenu or activate,
  Left/Escape to close submenu/menu. Focus stays within the menu.
- **Styling:** reuse the existing `menu-in`/`scale-in` classes and Tailwind tokens used by
  `AccountSwitcher`/`MoveToMenu` so it matches the house style. Icons come from
  `icons.tsx` (add any missing ones as hand-rolled SVGs).
- Only **one** context menu is open at a time (opening a new one closes the previous).

### B. Label context menu

Attach `onContextMenu` to the label row in `Sidebar.tsx` (`labelRow`, ~176-201). Build the
item array from the label + the list of other accounts. Items, in order:

1. **Labelkleur** → submenu: the 8 `GMAIL_LABEL_COLORS` swatches + a "Geen" (clear) entry;
   current colour shown as checked. `onSelect` → `updateLabel(id, { color })`.
2. *(separator)*
3. **In labellijst** header + radio group: Tonen / Tonen wanneer ongelezen / Verbergen →
   sets `labelListVisibility` = `labelShow` / `labelShowIfUnread` / `labelHide`.
4. **In berichtenlijst** header + radio group: Tonen / Verbergen →
   sets `messageListVisibility` = `show` / `hide`.
5. *(separator)*
6. **Bewerken** → rename flow (reuse the `LabelManager` rename, or inline prompt as today).
7. **Label verwijderen** (danger) → confirm, then `deleteLabel(id)`.
8. **Sublabel toevoegen** → create a label named `<thisLabel>/<newName>`.
9. *(separator)*
10. **Delen met account** → submenu listing the user's **other** connected accounts (from
    the existing account list); each entry → `previewLabelCopy(...)` then a confirm toast
    (`labelCopy.confirm`/`confirmSkipped`) then `startLabelCopy(...)`. Reuses the exact flow
    `copyLabelToAccount` in `App.tsx` uses for drag, minus the drag. Hidden/disabled when
    there is only one account.

System labels (`type === 'system'`) get a reduced menu (no delete/sublabel/visibility that
Gmail forbids) or no menu — matched to what Gmail allows; details in the plan.

### B-backend. Label visibility wiring

- **Types:** extend `GmailApiLabel`/`GmailLabelBody` (`api-types.ts`) with
  `labelListVisibility?: 'labelShow' | 'labelShowIfUnread' | 'labelHide'` and
  `messageListVisibility?: 'show' | 'hide'`.
- **Gmail client** (`client.ts`): include these fields in `listLabels` mapping and in the
  `updateLabel` PATCH body.
- **DB** (`store/labels.ts`): persist both fields; add to `LabelRow` in `shared/types.ts`.
- **IPC** (`ipc.ts` `label:update`) + **api.ts** `updateLabel`: accept the new fields.
- **Sidebar rendering** honours them: `labelHide` → not rendered in the sidebar;
  `messageListVisibility = hide` → the label's chip is not shown on message rows.
- **`labelShowIfUnread` caveat:** this must show the label only when it has *unread*
  messages, but the current `LabelRow.count` (`store/labels.ts`) is *total non-trash
  threads carrying the label*, not unread. The plan must resolve this by adding an
  `unreadCount` to `LabelRow` (Gmail label resource exposes `messagesUnread`/
  `threadsUnread`) and gating on that. Approximating with total count is explicitly
  rejected because it would leave read labels permanently visible.

### C. Message context menu

Attach `onContextMenu` to the thread row in `ThreadList.tsx`. If the right-clicked thread is
not in the current selection, the menu acts on that single thread; if it is part of a
multi-selection, actions apply to the selection (bulk variants already exist). Items:

- **Beantwoorden** / **Allen beantwoorden** / **Doorsturen** → open the composer for that
  thread (wire `onReply`/`onForward` to accept a `threadId`, currently reader-only).
- *(separator)*
- **Archiveren** (`thread:archive`) · **Verwijderen** (`thread:trash`, danger).
- **Markeren als (on)gelezen** (`thread:setRead`, label reflects current state).
- **Snoozen** → submenu with the same presets as the inline snooze menu (`ThreadList` snooze).
- *(separator)*
- **Verplaatsen naar** → submenu reusing `MoveToMenu`'s targets → `thread:move`.
- **Labelen als** → submenu reusing the reader's `LabelsMenu` add/remove → `thread:setLabels`.
- **Negeren** (mute) → `thread:mute` (backend exists, no UI today).
- *(separator)*
- **Zoek e-mails van afzender** → run a search for `from:<sender>` using the existing
  search flow.

## Data flow

`onContextMenu(e)` on a row → build `MenuItem[]` → `openContextMenu(e.clientX, e.clientY, items)`
→ user selects → `onSelect` calls the existing renderer `api.*` function → IPC → gmail client
→ optimistic UI update (existing `optimistic-mail-actions` machinery for thread actions).

## Error handling

- Menu actions surface failures through the existing toast system; no bespoke error UI.
- Share-to-account uses the existing preview/confirm/transfer-queue path, including its
  "already copied" dedupe and confirm toasts — no new error paths.
- Visibility PATCH failures roll back the optimistic sidebar change and toast.

## Testing

- **Unit (vitest):** visibility field mapping (client ↔ DB ↔ LabelRow); the menu item-array
  builders for label and message menus (given a label/thread + accounts, assert the expected
  items, disabled states, and checked states); `ContextMenu` viewport-flip math and keyboard
  navigation reducer.
- Follow TDD (write the failing test first) per repo convention. Existing suite must stay green.
- Manual smoke (user): right-click a label → each item; right-click a thread → each item;
  share a label to a second account end-to-end.

## Out of scope

Add to Tasks; move-to-category/tab; forward-as-attachment; open-in-new-window; true
multi-user label sharing; drag-and-drop changes (existing drag paths untouched).

## Delivery

One feature branch `worktree-context-menus`, one draft PR superseding nothing (PR #8 already
merged). Strings localized in `en.ts` + `nl.ts`.
