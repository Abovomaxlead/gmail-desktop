# Cross-account label copy (drag a label to another account)

**Date:** 2026-07-15
**Status:** Approved design, ready for implementation plan

## Summary

Today a user can drag a single thread onto another account and the app copies
that thread into the target account's inbox. This feature extends that gesture
to **labels**: drag a user label (e.g. "Klanten", containing 85 mails) from the
sidebar onto another account, and every message carrying that label is copied
into the target account under a label of the same name.

The heavy machinery already exists — a durable transfer queue, raw-MIME copy,
retry/backoff, and a progress UI. This feature reuses all of it. The new work is:
make labels draggable, enumerate every message under a label, ensure a
same-named label exists in the target account, dedupe against previously copied
messages, and enqueue one transfer job per message with the correct target label.

## Goals

- Drag a **user label** from the sidebar onto another account to copy its full
  contents (a copy, not a move — the source is untouched).
- Copy **all** messages that carry the label, including archived ones not
  currently in the local cache.
- Recreate/reuse a label of the **same name** in the target account and apply it
  to every copied message.
- **Confirm** before starting, showing the exact number of messages to copy.
- **Skip** messages already copied to that target (idempotent re-drag).
- Reuse the existing transfer queue, worker, retry, and progress strip.

## Non-goals (YAGNI)

- Copying label *visibility* settings (labelListVisibility / messageListVisibility).
  (Label **color** IS carried to a newly created target label — see Copy semantics.)
- Mirroring per-message INBOX membership into the target (copies land
  archived-under-label, not in the inbox).
- Moving instead of copying (source label and messages stay intact).
- Copying system folders (Inbox, Sent, Trash, …) — only user labels are draggable.
- A single aggregate progress bar — the existing per-message transfer strip is reused.

## Existing building blocks (reused)

| Concern | Location |
|---|---|
| Thread drag source | `src/renderer/src/components/ThreadList.tsx` |
| Drop UI (per-account cards) | `src/renderer/src/components/DropBar.tsx` |
| Account menu drop target | `src/renderer/src/components/AccountSwitcher.tsx` |
| Label sidebar (system + user) | `src/renderer/src/components/Sidebar.tsx` |
| Transfer IPC handlers | `src/main/ipc.ts` (`thread:transfer`, `transfers:*`) |
| Transfer worker (raw copy + insert) | `src/main/sync/transfer.ts` (`processTransfers`) |
| Durable transfer queue | `src/main/store/transfers.ts` |
| Gmail client | `src/main/gmail/client.ts` (`getMessageRaw`, `insertMessage`) |
| Label store | `src/main/store/labels.ts` |
| Transfer progress strip | `src/renderer/src/App.tsx` |

The transfer queue already stores `source_account_id`, `message_id`,
`target_account_id`, and a per-job `target_label_id`; `processTransfers` already
applies `item.targetLabelId`. Cross-account thread transfer hardcodes it to
`'INBOX'` at `src/main/ipc.ts:557`; the label copy path supplies a real label id.

## Interaction & data flow

1. **Label becomes draggable.** In `Sidebar.tsx`, each user-label row becomes
   `draggable`, writing a new payload on drag start:
   - MIME type: `application/x-gmail-label`
   - payload: `{ accountId, labelId, labelName }`
   - System folders (inbox, sent, trash, etc.) are **not** draggable.

2. **Drop targets accept the label type.** `DropBar.tsx` and the
   `AccountSwitcher.tsx` account rows accept both the existing thread MIME type
   and the new label MIME type. The DropBar already appears mid-drag; it also
   appears while dragging a label. Dropping a label onto account B triggers a new
   renderer handler `copyLabelToAccount(targetAccountId, payload)`.

3. **Enumerate + count (main process).** A new IPC call
   (`label:copyToAccount:preview`) enumerates every message id carrying the label
   in the source account via the Gmail API (`messages.list?labelIds=<id>`,
   paginated 500/page). It then subtracts message ids that already have a
   non-terminal/succeeded transfer row for the same `(source, message, target)`
   tuple (see Dedupe). Returns `{ total, alreadyCopied, toCopy }`.

4. **Confirm (renderer).** A `window.confirm` dialog (the existing confirmation
   pattern, cf. `deleteForever`) shows e.g. "85 mails kopiëren naar B?" — or "12
   mails kopiëren naar B? (73 al gekopieerd)". Empty label or nothing left to
   copy → an informational toast, no queue, no dialog. A disconnected target is
   not blocked here; its jobs sit `held` in the transfer strip until reconnect.

5. **Enqueue (main process).** On confirm, a second IPC call
   (`label:copyToAccount:start`):
   - resolves the **target label**: look up a label with the same name in the
     target account's synced labels; if absent, create it via the Gmail API
     (`labels.create`) — carrying the source label's color when it is one of
     Gmail's palette values — and insert it into the local label store; use its
     id. An existing same-named label is reused as-is; its color is left
     untouched.
   - enqueues one transfer row per (deduped) message id with
     `targetLabelId = <resolved label id>`.
   - The existing worker + progress strip take over (download raw, insert into B,
     retry/backoff, completion toast).

## Copy semantics per message

Reuse `processTransfers`' existing label computation. Each enqueued transfer
row carries `targetLabelId = <resolved user label>` and `unread = false`:

- Applied labels = `[targetLabelId]` + preserved `CATEGORY_*` (default
  `CATEGORY_PERSONAL`, computed from the local cache by the existing worker).
- Not applied: `INBOX` — copies are archived-under-label in the target, keeping
  the target inbox clean.
- **Unread state is not preserved per message.** Enumeration returns only
  `{id, threadId}` stubs; fetching per-message unread would cost one extra
  metadata call per message. Label copies land as **read** in the target. (The
  single-thread transfer path keeps its existing unread handling; only the label
  path defaults to read.)
- Original received date preserved via `internalDateSource=receivedTime`
  (already the case in `insertMessage`).

## Dedupe

Treat the `transfers` table as the ledger of what has been copied where.

- Before enqueue, exclude message ids that already have a transfer row in state
  `pending`, `copying`, or `done` for the same `(source_account_id, message_id,
  target_account_id)`.
- `failed` and `discarded` rows do **not** count as copied — those messages may
  be re-dragged.
- Requires that `done` rows are retained (not pruned). Add a composite index on
  `(source_account_id, message_id, target_account_id)` for fast lookups.

This is best-effort by design: a message that reached B by other means (a manual
forward, an earlier thread transfer) is not detected. That trade-off is accepted.

## Edge cases

- **Empty label / everything already copied** → info toast, no dialog, no jobs.
- **Same account as target** → blocked (as with account thread drops).
- **Only user labels draggable** — system folders cannot be dragged.
- **Target account disconnected** → jobs sit in the queue as `held` until
  reconnect (existing behavior); the confirm dialog mentions this.
- **Large label (thousands)** → enumeration paginates; the confirm dialog shows
  the exact count, so there are no surprises.
- **Nested labels** (`Klanten/2026`) → created verbatim; Gmail nests on `/`.
- **Label deleted in source mid-copy** → individual jobs fail and surface in the
  existing failed/retry UI.
- **Message-level precision** → enumeration is per message, so within a thread
  only messages that actually carry the label are copied.

## Testing

- **Unit — dedupe filter:** given existing transfer rows in various states,
  the enumerate step returns the correct `toCopy` set (done/pending/copying
  excluded; failed/discarded included). Extend `tests/` alongside existing
  transfer-queue tests.
- **Unit — target label resolution:** existing same-name label is reused;
  missing label triggers create and is stored locally; nested names preserved.
- **Unit — drop routing:** dropping a label payload calls the label handler, not
  the thread handler; dropping onto the source account is a no-op. Extend
  `tests/account-switcher-drag.test.ts` / `tests/drop-targets.test.ts`.
- **Unit — enqueue:** confirming enqueues one row per deduped message with the
  resolved `targetLabelId`; empty/all-copied enqueues nothing.
- **Manual smoke:** drag a small label between two connected test accounts;
  verify count, confirmation, label creation in B, copies appear under the label
  (not in inbox), and re-dragging copies nothing.

## Open risks

- Gmail API quota / rate on very large labels — mitigated by the existing
  per-message retry/backoff in the transfer worker; no new throttling added.
- `messages.list` enumeration for huge labels is multiple round-trips before the
  dialog appears; acceptable for expected label sizes.
- The transfer strip renders **one entry per in-flight message** (existing
  behavior). A large label briefly stacks many entries; they drain as jobs
  complete. An aggregate "X of Y copied" strip is a possible future follow-up,
  out of scope here.
