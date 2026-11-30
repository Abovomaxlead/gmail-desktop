# Forget label-copy dedupe on label delete — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When a user deletes a label, clear every cross-account copy-ledger row recorded for that label in that account, so re-dragging the label copies afresh — without deleting any mail.

**Architecture:** Additive. Add one store function `forgetTransfersForLabel` that deletes `transfers` rows for a `(target_account_id, target_label_id)` tuple, and call it from the existing `label:delete` IPC handler after the Gmail delete. The `transfers` row already carries the resolved target label id, so no schema change is needed.

**Tech Stack:** Electron (main), better-sqlite3, TypeScript, Vitest.

## Global Constraints

- **Never delete mail** — this feature only removes rows from the `transfers` ledger. It must not call any Gmail message trash/delete or touch the `messages`/`threads` tables.
- **Full reset** — remove **all** matching rows regardless of `state` (`pending`/`copying`/`done`/`failed`/`discarded`); no state filter.
- **Scope to the exact label** — match on both `target_account_id` AND `target_label_id`; never purge by account alone.
- **Reuse existing patterns** — `label:delete` stays silent (no toast/dialog); use `ctx.broadcast({ scope: 'transfers' })` after the purge (the existing store-change event pattern).
- **Test runner:** `npx vitest run tests/<file>` for a single file; `npm test` runs all.
- Spec: `docs/superpowers/specs/2026-07-16-forget-label-copy-on-delete-design.md`.

---

## File Structure

**Backend (main):**
- Modify `src/main/store/transfers.ts` — add `forgetTransfersForLabel(...)`.
- Modify `src/main/ipc.ts` — call it from the `label:delete` handler.

**Tests:**
- Modify `tests/transfers-dedupe.test.ts` — add a `forgetTransfersForLabel` suite.

---

## Task 1: `forgetTransfersForLabel` store function

**Files:**
- Modify: `src/main/store/transfers.ts`
- Test: `tests/transfers-dedupe.test.ts`

**Interfaces:**
- Consumes: `enqueueTransfers`, `filterUncopiedMessageIds` (existing, already exported from `src/main/store/transfers.ts`); `openDb`, `type DB` (existing).
- Produces: `forgetTransfersForLabel(db: DB, targetAccountId: number, targetLabelId: string): number` — deletes every `transfers` row where `target_account_id = targetAccountId AND target_label_id = targetLabelId`, regardless of state; returns the number of rows deleted.

- [ ] **Step 1: Write the failing test**

In `tests/transfers-dedupe.test.ts`, add `forgetTransfersForLabel` to the existing import from `../src/main/store/transfers` (it currently imports `enqueueTransfers, markTransferDone, markTransferFailed, claimNextTransfer, filterUncopiedMessageIds`). Then append this suite to the end of the file:

```typescript
describe('forgetTransfersForLabel', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })

  it('deletes only rows for the given target account + label, across all states, and re-enables copying', () => {
    // Two messages copied into account 2 under label 'L' (one done, one pending)
    enqueueTransfers(db, [
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'L', unread: false },
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm2', threadSubject: 's', targetLabelId: 'L', unread: false },
    ])
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m1'`).run()
    // A different label in the same target account — must survive
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm3', threadSubject: 's', targetLabelId: 'OTHER', unread: false }])
    // Same label id but a different target account — must survive
    db.prepare(`INSERT INTO accounts (id, email) VALUES (3, 'c@x.com')`).run()
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 3, messageId: 'm4', threadSubject: 's', targetLabelId: 'L', unread: false }])

    const deleted = forgetTransfersForLabel(db, 2, 'L')
    expect(deleted).toBe(2)

    // The other label + other account rows are untouched
    const remaining = db.prepare(`SELECT message_id FROM transfers ORDER BY message_id`).all() as { message_id: string }[]
    expect(remaining.map((r) => r.message_id)).toEqual(['m3', 'm4'])

    // m1/m2 are copyable again; m3 (other label, still pending) stays excluded
    expect(filterUncopiedMessageIds(db, 1, 2, ['m1', 'm2', 'm3']).sort()).toEqual(['m1', 'm2'])
  })

  it('returns 0 when the label was never a copy target', () => {
    expect(forgetTransfersForLabel(db, 2, 'NOPE')).toBe(0)
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/transfers-dedupe.test.ts`
Expected: FAIL — `forgetTransfersForLabel is not a function` (not yet exported).

- [ ] **Step 3: Add the function**

In `src/main/store/transfers.ts`, add this function (place it right after `filterUncopiedMessageIds`):

```typescript
export function forgetTransfersForLabel(
  db: DB,
  targetAccountId: number,
  targetLabelId: string,
): number {
  return db
    .prepare(`DELETE FROM transfers WHERE target_account_id = ? AND target_label_id = ?`)
    .run(targetAccountId, targetLabelId).changes
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/transfers-dedupe.test.ts`
Expected: PASS (all `filterUncopiedMessageIds` tests plus the 2 new `forgetTransfersForLabel` tests).

- [ ] **Step 5: Commit**

```bash
git add src/main/store/transfers.ts tests/transfers-dedupe.test.ts
git commit -m "feat: add forgetTransfersForLabel to clear copy ledger for a label"
```

---

## Task 2: Wire the purge into the `label:delete` handler

**Files:**
- Modify: `src/main/ipc.ts` (the `label:delete` handler, ~line 542)

**Interfaces:**
- Consumes: `forgetTransfersForLabel` (Task 1); `clientFor`, `relabel`, `ctx.broadcast` (existing in `ipc.ts`); `discardTransfer, enqueueTransfers, listActiveTransfers, retryTransfer` are the current transfers imports on `src/main/ipc.ts:38` — extend that line.

> This is IPC wiring, which the node-env test runner cannot exercise (the same reason the other `ipcMain.handle` calls have no unit tests). Verification is `npm run typecheck` plus the spec's manual smoke. Do not invent a brittle IPC mock.

- [ ] **Step 1: Extend the transfers import**

In `src/main/ipc.ts`, change the existing import on line 38 from:

```typescript
import { discardTransfer, enqueueTransfers, listActiveTransfers, retryTransfer } from './store/transfers'
```

to:

```typescript
import { discardTransfer, enqueueTransfers, forgetTransfersForLabel, listActiveTransfers, retryTransfer } from './store/transfers'
```

- [ ] **Step 2: Call the purge in the handler**

In `src/main/ipc.ts`, the current handler reads:

```typescript
  ipcMain.handle('label:delete', async (_e, accountId: number, labelId: string) => {
    await clientFor(ctx, accountId).deleteLabel(labelId)
    await relabel(accountId)
    ctx.broadcast({ scope: 'threads', accountId }) // threads lose the label remotely; deltas will reconcile rows
  })
```

Replace it with:

```typescript
  ipcMain.handle('label:delete', async (_e, accountId: number, labelId: string) => {
    await clientFor(ctx, accountId).deleteLabel(labelId)
    await relabel(accountId)
    // Forget any cross-account copy history recorded under this label so a
    // future re-drag of the same label copies afresh (no mail is deleted).
    forgetTransfersForLabel(ctx.db, accountId, labelId)
    ctx.broadcast({ scope: 'threads', accountId }) // threads lose the label remotely; deltas will reconcile rows
    ctx.broadcast({ scope: 'transfers' }) // any removed in-flight rows leave the strip
  })
```

- [ ] **Step 3: Verify it typechecks**

Run: `npm run typecheck`
Expected: PASS (no errors).

- [ ] **Step 4: Commit**

```bash
git add src/main/ipc.ts
git commit -m "feat: forget label-copy ledger when a label is deleted"
```

---

## Task 3: Full verification

**Files:** none (verification only)

- [ ] **Step 1: Run the full test suite**

Run: `npm test`
Expected: all tests pass (the extended dedupe test + existing suite). If `better-sqlite3` throws an ABI/version error, run `npm rebuild better-sqlite3` first (the `pretest` hook normally does this).

- [ ] **Step 2: Typecheck + build**

Run: `npm run typecheck && npm run build`
Expected: both succeed.

- [ ] **Step 3: Manual smoke (two connected test accounts)**

Run the app (Windows-native recipe from project memory). Then:
1. Copy a small user label from account A onto account B (drag → confirm). Verify the copies land in B under a same-named label.
2. In account B, delete that label (label manager → delete).
3. Re-drag the same label from A onto B. Confirm the dialog now offers the **full** count again (not "nothing to copy"), and confirming recreates the label in B and copies the mail.

- [ ] **Step 4: Finish the branch**

Use superpowers:finishing-a-development-branch to push and update the PR.

---

## Self-Review (author)

- **Spec coverage:** forget ledger on label delete scoped to `(account, label)` (T1 function + T2 wiring); full reset across all states (T1 SQL has no state filter); no mail deleted (T1 only DELETEs from `transfers`; T2 adds no message ops); re-drag re-copies (T1 test asserts `filterUncopiedMessageIds` re-includes the ids; T3 manual smoke); silent, no dialog (T2 keeps handler silent); broadcast transfers (T2). Edge cases: never-a-target → returns 0 (T1 second test); rename not handled (no code path, out of scope by design). All covered.
- **Placeholder scan:** none — every code step shows real code and exact commands.
- **Type consistency:** `forgetTransfersForLabel(db, targetAccountId, targetLabelId): number` identical in the function (T1), its export/import (T2 Step 1), and the call site (T2 Step 2). Uses `.run(...).changes` (better-sqlite3), matching the existing `recoverInterruptedTransfers` pattern in the same file.
