# Carry a message's own user labels when moving mail to another account

**Date:** 2026-07-17
**Status:** Approved (design)

## Problem

When a mail is moved to another account by dragging the thread onto that account
(`thread:transfer`), the transferred copy is filed into the target `INBOX` and
only carries Gmail's `CATEGORY_*` system labels (plus `UNREAD`). Any **user
labels** the mail was tagged with — for example a label applied to a single mail
that still lives in the inbox, without moving it "into" that label — are dropped.

Expected: those user labels should travel with the mail and appear on the target
account, being created there (by name + color) when they don't yet exist.

## Scope (decided)

- Carry **user-defined labels only** (Gmail ids beginning with `Label_`).
- Create missing labels on the target account by **name + color**.
- Leave Gmail's star (`STARRED`) and importance (`IMPORTANT`) markers behind.
- Applies to the **move** path only (`thread:transfer`, which always enqueues
  `copy` rows with `targetLabelId === 'INBOX'`). It must **not** change the
  cross-account *label-copy* feature (dragging one label), which enqueues `copy`
  rows under a concrete `Label_…` id — dragging one label must not drag along
  every other label a message happens to carry.

## Design

Single change point: the `copy` branch of `processTransfers`
(`src/main/sync/transfer.ts`).

1. Keep the existing behaviour (`targetLabelId`/`INBOX`, `UNREAD`, `CATEGORY_*`).
2. **Only when `item.targetLabelId === 'INBOX'`** (a move, not a label-copy):
   - Read the source message's label ids via `getMessageLabelIds`.
   - Keep the user labels (`id.startsWith('Label_')`); look each up in the
     source account's local labels store (`listLabelRows`) to get its name +
     background color. Labels whose metadata isn't in the local store are
     skipped (can't recreate without a name).
   - For each, resolve-or-create the matching label on the target account via
     `resolveTargetLabelId` (reused from `label-copy.ts`), converting the stored
     background color to a valid Gmail color pair with `gmailLabelColorPair`.
   - Append the resulting target label ids to the `insertMessage` label list.
3. **In-run cache** keyed by `targetAccountId + name` so a thread's messages that
   share a label create it at most once per run.
4. **Persist created labels:** after the queue drains, for each target account
   where a label was created, refresh that account's labels (optional
   `onLabelsChanged` callback, wired in the IPC layer to `syncLabels` +
   broadcast). This makes the new label show in the sidebar and prevents a later
   quick move from creating a duplicate before the next background label sync.

### Interfaces touched

- `TransferClient` gains an optional `createLabel` method (the real Gmail client
  already has it; copy-only fakes needn't stub it — label carry is skipped if
  absent).
- `resolveTargetLabelId`'s client parameter is narrowed to the shape it actually
  uses (`{ createLabel }`) so a `TransferClient` can be passed without pulling in
  the whole `LabelCopyClient` (which also requires `listMessageStubs`).
- `processTransfers` gains an optional trailing `onLabelsChanged?(accountId)`
  callback — non-breaking for existing callers.

## Testing (TDD)

`tests/transfers.test.ts`:

- A `copy` row with `targetLabelId: 'INBOX'` whose source message carries a user
  label results in an `insertMessage` call whose label list includes the
  resolved/created target label id; a missing target label triggers `createLabel`.
- A shared label across two messages in the same run is created only once.
- A `copy` row with a concrete `Label_…` target id (the label-copy path) does
  **not** carry the message's other user labels.
- Star/importance system ids on the source are not carried.

## Out of scope

- Carrying `STARRED` / `IMPORTANT`.
- Changing the label-copy feature's behaviour.
- Any schema change to the `transfers` table.
