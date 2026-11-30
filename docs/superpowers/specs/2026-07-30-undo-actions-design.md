# Undo for ordinary actions — design

Tier 1 #2 of [`docs/GMAIL-PARITY.md`](../../GMAIL-PARITY.md).

## Problem

Only *sending* is undoable (`lib/undoSend.ts`). Archive, delete, spam, mute,
move, label, star and read-state changes are one-way: the toast that appears
afterwards reports a **failure** (`toast.archiveFailed`, …) or a bare
confirmation, never an undo. Gmail offers an undo affordance after every one of
these, and it is the reason people archive confidently.

## Approach

Every one of these actions is a label mutation, so the inverse is another label
mutation — no new server concepts, no local bookkeeping beyond the row we already
snapshot for the optimistic rollback.

Three options were considered:

1. **Invert the label delta at action time** (chosen). The action already knows
   what it added and removed; combined with the row's pre-action `labelIds` we can
   compute an exact inverse and hand it to the existing `thread:setLabels`
   endpoint. Nothing new is persisted, and undo is a normal server action that
   flows back through the store broadcast like any other.
2. Snapshot the whole thread row and restore it. Rejected: it would let a stale
   snapshot overwrite changes that arrived from another device in the meantime.
3. Keep an undo journal in SQLite. Rejected as YAGNI for a toast-lifetime undo;
   it only earns its keep for cross-session undo, which Gmail does not offer
   either.

**Trash is the one exception.** `trashThreadAction` calls Gmail's
`threads.trash` endpoint and then *deletes the local rows*, so there is no label
delta to invert and no row to patch. Undoing it needs Gmail's `threads.untrash`
plus a re-fetch of the thread into the store — a new IPC handler.

## Components

**`shared/undo.ts` (new, pure).** The `LabelDelta { add, remove }` shape and
`inverseDelta(before, applied)`: the delta that returns a thread to `before`
after `applied` was committed. It re-adds only labels the thread actually carried
and removes only labels it actually lacked, so undoing an archive on a thread
that was never in the inbox does not put it there, and undoing "add SPAM" on an
already-spam thread is a no-op. Also `isEmptyDelta`, so the UI never offers an
undo that would do nothing.

**`main/gmail/client.ts`.** `untrashThread(id)` → `POST /threads/{id}/untrash`.

**`main/sync/actions.ts`.** `untrashThreadAction`, mirroring the shape of the
other actions: untrash server-first, then re-fetch the thread into the local
store (the rows were deleted, so a label patch cannot bring them back), then
notify.

**IPC.** `thread:untrash`, wired like `thread:trash`.

**`App.tsx`.** The toast becomes undo-capable: alongside the existing
`toast: string | null` there is `toastUndo: (() => void) | null`, cleared by the
same timer, and the toast renders an **Undo** button when it is set. A single
`offerUndo(message, undo)` helper replaces the ad-hoc `setToast` calls in the
eight actions. Undo lifetime is deliberately the existing toast lifetime (3.5s)
rather than a new setting — one timer, one disappearance, nothing to configure.

## Data flow

action → optimistic local change + server call → `offerUndo(message, inverse)` →
user clicks Undo → inverse server call → store broadcast → list reload restores
the row. The undo path needs no optimistic handling of its own: the reload is what
puts the thread back, exactly as the sync engine would.

## Error handling

- **Undo fails** (offline, thread deleted server-side): the existing per-action
  failure toast is shown. The row stays as the original action left it; nothing is
  half-applied because each undo is a single API call.
- **Undo pressed twice**: the toast (and with it the undo) is cleared on the first
  press, so the second press cannot fire.
- **Account switched** while a toast is up: the undo closes over the account id it
  was created with, so it still targets the right mailbox.

## Testing

`inverseDelta` is the unit worth testing hard: re-adding a removed label,
dropping an added one, ignoring a removal of a label that was not there, ignoring
an addition of a label already present, both directions at once, and the empty
case. `untrashThreadAction` gets an actions test asserting server-first ordering
(untrash before the re-fetch) and that the thread is re-inserted.

## Out of scope

Undo for bulk actions (the toolbar's multi-select archive/delete — the same
mechanism generalizes, but the per-thread pre-action labels must be collected
first), undo across an app restart, and undo for label create/rename/delete.
