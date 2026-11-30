# Offline action queue — design

Tier 1 #8 of [`docs/GMAIL-PARITY.md`](../../GMAIL-PARITY.md).

## Problem

Reading works offline (SQLite is the source of truth) and *sending* queues in the
outbox — but every other action is server-first (`sync/actions.ts`). Offline, an
archive, star, label or read-state change throws, the renderer rolls the row back,
and a failure toast appears. The half of the app that already works offline made
the other half's failure more surprising, not less.

## Approach

Three options were considered:

1. **Queue transport failures, keep real rejections fatal** (chosen). The action
   still goes to Gmail first. When the call fails for a reason that is plainly
   transport — no network, DNS failure, 429, 5xx — the change is applied locally
   anyway and written to a `pending_actions` table for the sync loop to replay.
   Anything else (400, 403, 404) still throws, because pretending it worked would
   leave the local store permanently ahead of Gmail with no way back.
2. Apply everything locally first and reconcile later (local-first). Rejected:
   it would need a real conflict model for a client whose server is authoritative,
   and every action would lose the immediate error it currently gets right.
3. Detect connectivity up front and switch modes. Rejected: connectivity checks
   lie (captive portals, half-open sockets). Failing the call *is* the check.

Trash is the only action that is not a label write; it keeps its own kind, so a
queued trash replays through Gmail's trash endpoint rather than a label patch.

## Components

**`store/action-queue.ts` (new).** The `pending_actions` table and its queue
operations, mirroring the outbox: `enqueueAction`, `claimDueActions` (oldest
first), `failAction` with exponential backoff capped at five minutes,
`deleteAction`, `countPendingActions`, `clearActionsForAccount`. Ordering by `id`
is load-bearing: two mutations on one thread must replay in the order the user
made them, or "archive then star" replays as "star then archive".

**`sync/offline-actions.ts` (new).** `isTransientFailure` (the classifier),
`runOrQueue` (server-first, apply-and-queue on transport failure, returning
`{ queued }`), and `processActionQueue` (replay oldest-first, stop at the first
transient failure so one offline pass does not burn every row's retry budget,
drop what Gmail permanently rejects).

**`store/db.ts`.** The table ships as both a migration and an entry in
`ADDITIVE_TABLES`, matching the existing pattern that survives `user_version`
drift between feature branches.

**`ipc.ts`.** One `mutate` helper replaces eight near-identical handlers; every
single-thread mutation (archive, trash, read, labels, star, spam, mute, important,
move) now routes through `runOrQueue`. The label deltas are the same ones
`sync/actions.ts` used, so online behavior is byte-for-byte what it was.

**`sync/loop.ts`.** The queue is drained **before** the delta pull. The other
order would be wrong: the pull would return the pre-action labels and the local
store would appear to undo the user's change.

**Renderer.** Mutations now resolve to `{ queued }`; `optimisticRemove` and
`optimisticPatch` raise a "saved here, will reach Gmail when you are back online"
toast when it is true, and `sync:status` reports `pendingActions` so a future
indicator can show the backlog.

## Error handling

- **Permanently rejected while queued** (label deleted server-side, thread gone):
  the row is dropped with a log line. The local store may now disagree with Gmail;
  the next delta sync reconciles it. That is the same recovery path a missed push
  notification takes.
- **App quits with a full queue**: the table is on disk, so the next launch's
  first sync pass drains it.
- **Account removed**: its queued actions are dropped with the account, so a
  re-added address never replays the old one's mutations.

## Testing

`isTransientFailure` across fetch/DNS errors, 429, 5xx, and the 4xx cases that
must stay fatal; `runOrQueue` applying-and-queueing offline, keeping the local
change, deleting rows for a queued trash, and rethrowing a real rejection without
touching local state; `processActionQueue` replaying in order, stopping at the
first transient failure, dropping an unreplayable action, no-oping on an empty
queue, and staying per-account; and the backoff schedule.

## Out of scope

Bulk actions (`sync/bulk.ts` still uses the direct path), snooze/unsnooze,
label create/rename/delete, and a persistent UI indicator for the backlog —
`sync:status` now carries the count, but nothing renders it yet.
