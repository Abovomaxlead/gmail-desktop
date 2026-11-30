# Forget label-copy dedupe on label delete

**Date:** 2026-07-16
**Status:** Approved design, ready for implementation plan

## Summary

The cross-account label copy feature
([[2026-07-15-cross-account-label-copy-design]]) treats the `transfers` table
as a ledger: a message with a `pending`/`copying`/`done` transfer row for a
given `(source_account_id, message_id, target_account_id)` tuple is considered
"already copied" and is skipped on a re-drag.

That ledger is never cleared. So after a user deletes a copied label in the
target account, the copied messages linger (Gmail keeps messages when a label
is deleted) **and** the ledger still marks them copied — a re-drag reports
"nothing to copy" even though the label is visibly gone.

This feature makes a copy stop counting as "already done" once its label is
gone from the target account, so the copy can be redone. **No mail is
deleted** — only the app's copy bookkeeping is affected. It works on two
levels:

1. **Label-aware dedupe (primary, self-healing).** The dedupe check
   (`filterUncopiedMessageIds`) only treats a message as already-copied if the
   label it was copied under *still exists* in the target account. If that
   label was deleted — in the app, in Gmail's web UI, or before this feature
   tracked deletions at all — the copy is effectively gone and the message
   becomes copyable again on the next drag. This requires no delete event and
   retroactively fixes orphaned ledger rows.
2. **Purge on delete (complementary housekeeping).** When a label is deleted
   through the app, its ledger rows are removed outright so the table does not
   accumulate orphans. This is an optimization, not the correctness guarantee —
   level 1 already covers deletions this never sees.

## Goals

- When a user deletes a label in an account, forget every transfer-ledger row
  that recorded a copy **into that label in that account**, so a later re-drag
  of the same label copies afresh (and recreates the label).
- Scope the purge precisely to the deleted label — other labels' copy history in
  the same account is untouched.
- Full reset: remove **all** ledger rows for that `(account, label)` regardless
  of state (`pending`, `copying`, `done`, `failed`, `discarded`).

## Non-goals (YAGNI)

- **Deleting or trashing any mail.** Previously copied messages remain in the
  target account (unlabeled, as Gmail leaves them). Explicit user decision:
  re-dragging after a delete may therefore create duplicate copies — accepted.
- Reacting to label **rename** (the label id is unchanged, so the ledger stays
  valid — no action needed).
- Any new confirmation dialog or toast — `label:delete` is silent today and
  stays silent.
- Storing the target-side message ids to enable precise per-message undo (would
  require a schema change and cannot cover already-copied rows). Out of scope.

## Existing building blocks

| Concern | Location |
|---|---|
| Label delete IPC handler | `src/main/ipc.ts` (`label:delete`, ~line 542) |
| Gmail label delete | `src/main/gmail/client.ts` (`deleteLabel`) |
| Transfer ledger table | `transfers` (has `target_account_id`, `target_label_id`, `state`) |
| Dedupe filter | `src/main/store/transfers.ts` (`filterUncopiedMessageIds`) |

The `transfers` table already stores the resolved **target** label id per row
(`target_label_id` = the label id in the target account, set at enqueue time by
the label-copy `start` handler). That is exactly the key needed to scope the
purge to a single deleted label.

## Data flow

1. User deletes label **L** in account **B** (label manager → `label:delete`).
2. The handler calls Gmail `labels.delete` (unchanged) and re-syncs labels
   (`relabel`, unchanged).
3. **New:** the handler calls `forgetTransfersForLabel(db, B, L)`, which deletes
   every `transfers` row where `target_account_id = B AND target_label_id = L`.
4. `ctx.broadcast({ scope: 'transfers' })` so the transfer strip reflects any
   removed in-flight rows.
5. A later re-drag of L (from its source account onto B): `previewLabelCopy`'s
   `filterUncopiedMessageIds` finds no ledger rows → all messages are `toCopy`;
   `resolveTargetLabelId` finds no same-named label in B → recreates it.

## Label-aware dedupe (primary mechanism)

`filterUncopiedMessageIds` gains a guard: a candidate message is excluded
("already copied") only when its blocking transfer row's `target_label_id`
still exists in the `labels` table for `target_account_id`. In SQL, an
`AND EXISTS (SELECT 1 FROM labels l WHERE l.account_id = t.target_account_id
AND l.id = t.target_label_id)` clause on the existing dedupe query. This
function is used only by `previewLabelCopy`, so the change is scoped to the
label-copy path (thread transfers do not call it). Consequence: a message
whose copied-under label was deleted is offered for copy again — the exact
symptom users hit after deleting a copied label.

## Purge on delete (housekeeping)

`forgetTransfersForLabel(db: DB, targetAccountId: number, targetLabelId: string): number`
in `src/main/store/transfers.ts` — deletes all `transfers` rows for that
`(target_account_id, target_label_id)` tuple; returns the number of rows
deleted. No state filter (full reset).

```sql
DELETE FROM transfers
 WHERE target_account_id = ? AND target_label_id = ?
```

## Edge cases

- **Label was never a copy target** → 0 rows deleted, silent no-op.
- **Deleting a label in a source account** → only purges rows where that account
  happened to be a *target* with that label id; otherwise no-op. Harmless.
- **In-flight copy to the deleted label** → its `copying`/`pending` row is
  removed; if a worker later tries to finalize it, the state update matches 0
  rows (harmless). The in-flight insert would fail anyway (label gone).
- **System labels** (INBOX etc.) are not user-deletable, so never trigger this.

## Testing

- **Unit — `forgetTransfersForLabel`:** seed rows for `(B, L)` in several states
  plus rows for a different label and a different account; assert only the
  `(B, L)` rows are deleted and the count is returned. Extend
  `tests/transfers-dedupe.test.ts` or a sibling store test.
- **Unit — re-copy after forget:** after `forgetTransfersForLabel`,
  `filterUncopiedMessageIds` returns the previously-copied ids as copyable again.
- **Manual smoke:** copy a small label A→B; delete it in B; re-drag A→B and
  confirm the dialog now offers the full count again (and a new label is created
  in B).
