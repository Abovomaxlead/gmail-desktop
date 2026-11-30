# Optimistic mail actions + delete animation

**Date:** 2026-07-15
**Branch:** `worktree-optimistic-actions`

## Problem

Every mail action in the renderer is *server-first*: the handler `await`s the
Gmail API round-trip, the main process updates SQLite and broadcasts
`storeChanged`, and only then does the renderer reload the list from the DB and
re-render. The acted-on row therefore lingers for the duration of the network
call before it disappears (or updates). Deleting feels laggy, and ~13 other
actions share the same delay. Row removal is also abrupt — there is no exit
animation.

## Goals

1. Make all ~13 mail actions **optimistic**: update the UI immediately, run the
   Gmail call in the background.
2. On background failure, **roll back** the optimistic change and show a
   non-blocking toast (no more blocking `alert()` for these actions).
3. Give row removal a **fade + collapse** animation (~140ms) so the list closes
   the gap smoothly. Respect `prefers-reduced-motion`.

## Non-goals

- No undo affordance (rejected in brainstorming — rollback-on-error only).
- No new state library. Keep plain `useState` + `threadsRef`.
- No change to the main process / IPC / SQLite layer. The server-first
  reconciliation broadcast stays exactly as-is.

## Design

### Two optimistic helpers in `App.tsx`

**`optimisticRemove(threadId, call, errorMsg)`** — for actions that take a row
out of the current list (trash, archive, spam, mute, snooze, unsnooze,
drop-on-label, move-to):

1. Close the reader if this thread is open.
2. Add the id to a new `removingIds: Set<string>` state → the row renders with a
   `.thread-removing` class and animates out.
3. Fire the Gmail call in the background (not awaited by the UI).
4. After the animation window (`removeAnimMs()` = 140ms, or 0 under reduced
   motion), commit the removal from the `threads` array and drop the id from
   `removingIds`.
5. On call failure: `clearTimeout` the pending commit, drop the id from
   `removingIds`, re-insert the row at its original index if already committed,
   and `setToast(errorMsg)`.

**`optimisticRemoveMany(ids, call, onSuccess, errorMsg)`** — bulk variant for
`runBulk('archive' | 'trash')`. Same shape over a set of ids; a single
`api.bulkModify` call. On success it runs `onSuccess` (selection clear + success
toast); partial failures are reconciled by the existing success broadcast reload
(failed rows are still in the DB, so the reload re-adds them). A total throw
rolls the whole set back to the pre-action snapshot + toast.

**`optimisticPatch(threadId, patch, call, errorMsg)`** — for in-place toggles
(read/unread, star, labels): snapshot the row, apply `patch` to the matching
`threads` row and to `openedThread` if it is that thread, fire the call, and on
failure restore the snapshot + toast. `runBulk('markRead')` patches all selected
rows to read the same way.

`setImportant` has no visible row state (nothing renders IMPORTANT), so it stays
a plain background call: optimistic success toast immediately, error toast on
failure — no rollback needed.

### Animation

New `threadout` keyframe in `index.css`: `opacity 1→0` with `max-height`,
padding and a small `translateX` collapsing to 0 (overflow hidden), `0.14s ease
forwards`. Applied via a `.thread-removing` class that `ThreadList` puts on rows
whose id is in the new `removingIds` prop. Added to the existing
`prefers-reduced-motion` block so the duration collapses to ~0; the JS commit
timer matches (0ms) so removal stays correct with motion off.

### Reconciliation

The existing `storeChanged` → `loadView` reload is untouched. On success it is a
visual no-op (optimistic state already matches the DB) and it self-corrects any
drift — paging/`total` counts, or an action that legitimately leaves a row in
the current view (e.g. unstarring inside a non-STARRED view). Only failures need
explicit rollback, because no compensating broadcast fires on error today.

### Concurrency

All list writes use functional `setThreads` updaters and read current order via
the existing `threadsRef`, so overlapping actions don't clobber each other.
Keyboard shortcuts already route through the same handlers, so they inherit the
new behavior for free.

## New i18n keys (en + nl)

Failure toasts: `toast.trashFailed`, `archiveFailed`, `spamFailed`,
`muteFailed`, `moveFailed`, `snoozeFailed`, `unsnoozeFailed`, `readFailed`,
`starFailed`, `labelFailed`, `importantFailed`, `bulkFailed`.

## Testing / verification

- Typecheck + existing suite must stay green.
- Manual: delete a thread → row fades+collapses instantly, no wait for the API.
- Simulate an API error → row returns to place + failure toast.
- Reduced-motion → removal is instant, no animation.
