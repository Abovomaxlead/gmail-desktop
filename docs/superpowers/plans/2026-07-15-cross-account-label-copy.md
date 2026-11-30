# Cross-account label copy — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a user drag a user label from the sidebar onto another account and copy every message carrying that label into a same-named label in the target account.

**Architecture:** Reuse the existing durable transfer queue end-to-end (raw-MIME download + `insertMessage`, retry/backoff, progress strip). New work is additive: a Gmail message-list method, a label-copy orchestration module (enumerate → dedupe → resolve target label), two IPC channels, and renderer drag-source/drop-target wiring. The transfer worker (`processTransfers`) already applies each row's `targetLabelId`, so no worker change is needed.

**Tech Stack:** Electron (main), React + TypeScript (renderer), better-sqlite3, Gmail REST API, Vitest.

## Global Constraints

- **Copy, never move** — the source account and its labels stay intact.
- **Only user labels** are draggable; system folders (Inbox, Sent, Trash, `CATEGORY_*`, etc.) are not.
- **Copies land archived-under-label** — apply the resolved label only, never `INBOX`.
- **Unread is not preserved** for label copies — enqueue rows with `unread = false` (copies land read).
- **Idempotent re-drag** — skip messages already copied to the same target (a transfer row in state `pending`/`copying`/`done` for the same `(source_account_id, message_id, target_account_id)`).
- **All user-visible strings go through i18n** — add every new key to BOTH `src/renderer/src/i18n/en.ts` and `src/renderer/src/i18n/nl.ts` (localizing-ui-strings). Placeholders use `{name}` syntax.
- **Reuse existing patterns** — `window.confirm` for confirmation (cf. `deleteForever`), the generic preload forwarder (no channel allow-list to update), `ctx.broadcast(...)` for store-change events.
- **Test runner:** `npx vitest run tests/<file>` for a single file; `npm test` runs all.
- Spec: `docs/superpowers/specs/2026-07-15-cross-account-label-copy-design.md`.

---

## File Structure

**Backend (main):**
- Modify `src/main/store/db.ts` — append a migration adding a dedupe index on `transfers`.
- Modify `src/main/store/transfers.ts` — add `filterUncopiedMessageIds(...)`.
- Modify `src/main/gmail/client.ts` — add `listMessageStubs(...)`.
- Modify `src/main/gmail/api-types.ts` — add `GmailMessageStub`.
- Create `src/main/sync/label-copy.ts` — `enumerateLabelMessageIds`, `previewLabelCopy`, `resolveTargetLabelId`.
- Modify `src/main/ipc.ts` — add `label:copyToAccount:preview` and `label:copyToAccount:start` handlers.

**Renderer:**
- Create `src/renderer/src/lib/labelDrag.ts` — `LABEL_TRANSFER_TYPE`, `labelDragData(...)`, `parseLabelDrag(...)`.
- Modify `src/renderer/src/api.ts` — add `previewLabelCopy`, `startLabelCopy`.
- Modify `src/renderer/src/components/Sidebar.tsx` — make user-label rows draggable.
- Modify `src/renderer/src/components/DropBar.tsx` — accept label drops.
- Modify `src/renderer/src/components/AccountSwitcher.tsx` — accept label drops + open menu for label drags.
- Modify `src/renderer/src/App.tsx` — `copyLabelToAccount` handler + wiring.
- Modify `src/renderer/src/i18n/en.ts` and `nl.ts` — new strings.

**Tests:**
- Create `tests/transfers-dedupe.test.ts`, `tests/gmail-list-messages.test.ts`, `tests/label-copy.test.ts`, `tests/label-drag.test.ts`.
- Modify `tests/account-switcher-drag.test.ts`.

---

## Task 1: Transfer dedupe filter + index

**Files:**
- Modify: `src/main/store/db.ts` (append to `MIGRATIONS`)
- Modify: `src/main/store/transfers.ts`
- Test: `tests/transfers-dedupe.test.ts`

**Interfaces:**
- Produces: `filterUncopiedMessageIds(db: DB, sourceAccountId: number, targetAccountId: number, messageIds: string[]): string[]` — returns the subset of `messageIds` with no `pending`/`copying`/`done` transfer row for that `(source, message, target)` tuple. `failed`/absent rows are treated as not-yet-copied.

- [ ] **Step 1: Write the failing test**

Create `tests/transfers-dedupe.test.ts`. Mirror the existing store tests' DB bootstrap (in-memory DB via `openDb(':memory:')` and two accounts).

```typescript
import { describe, it, expect, beforeEach } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { enqueueTransfers, markTransferDone, markTransferFailed, claimNextTransfer, filterUncopiedMessageIds } from '../src/main/store/transfers'

function seedAccounts(db: DB): void {
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'a@x.com'), (2, 'b@x.com')`).run()
}

describe('filterUncopiedMessageIds', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })

  it('keeps ids with no transfer row', () => {
    expect(filterUncopiedMessageIds(db, 1, 2, ['m1', 'm2'])).toEqual(['m1', 'm2'])
  })

  it('drops ids already pending or done, keeps failed and fresh', () => {
    // pending (just enqueued)
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'L', unread: false }])
    // done
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm2', threadSubject: 's', targetLabelId: 'L', unread: false }])
    const claimed = claimNextTransfer(db, 0) // claims m1 -> copying; keep m2 pending? claim order is by id
    // Mark whatever got claimed done so m2 stays pending and m1 is done — but we
    // actually want one done and one pending; simplest: mark all rows for m2 done directly.
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m2'`).run()
    // failed row for m3
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm3', threadSubject: 's', targetLabelId: 'L', unread: false }])
    db.prepare(`UPDATE transfers SET state='failed' WHERE message_id='m3'`).run()

    const result = filterUncopiedMessageIds(db, 1, 2, ['m1', 'm2', 'm3', 'm4'])
    // m1 pending/copying -> excluded, m2 done -> excluded, m3 failed -> kept, m4 fresh -> kept
    expect(result.sort()).toEqual(['m3', 'm4'])
    expect(claimed).not.toBeNull()
  })

  it('scopes by source/target tuple', () => {
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'L', unread: false }])
    // different target -> not a match
    expect(filterUncopiedMessageIds(db, 1, 99, ['m1'])).toEqual(['m1'])
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/transfers-dedupe.test.ts`
Expected: FAIL — `filterUncopiedMessageIds is not a function` (not yet exported).

- [ ] **Step 3: Append the migration** (index only — `done` rows are already retained; `discardTransfer` deletes only `failed` rows)

In `src/main/store/db.ts`, append a new entry to the end of the `MIGRATIONS` array (append-only — never edit a shipped migration):

```typescript
  `
  CREATE INDEX IF NOT EXISTS transfers_dedupe
    ON transfers (source_account_id, message_id, target_account_id);
  `,
```

- [ ] **Step 4: Add the filter function**

In `src/main/store/transfers.ts`, add:

```typescript
export function filterUncopiedMessageIds(
  db: DB,
  sourceAccountId: number,
  targetAccountId: number,
  messageIds: string[],
): string[] {
  if (messageIds.length === 0) return []
  const rows = db
    .prepare(
      `SELECT message_id FROM transfers
       WHERE source_account_id = ? AND target_account_id = ?
         AND state IN ('pending', 'copying', 'done')
         AND message_id IN (SELECT value FROM json_each(?))`,
    )
    .all(sourceAccountId, targetAccountId, JSON.stringify(messageIds)) as { message_id: string }[]
  const copied = new Set(rows.map((r) => r.message_id))
  return messageIds.filter((id) => !copied.has(id))
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run tests/transfers-dedupe.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 6: Commit**

```bash
git add src/main/store/db.ts src/main/store/transfers.ts tests/transfers-dedupe.test.ts
git commit -m "feat: add transfer dedupe filter and index"
```

---

## Task 2: Gmail `listMessageStubs`

**Files:**
- Modify: `src/main/gmail/api-types.ts`
- Modify: `src/main/gmail/client.ts`
- Test: `tests/gmail-list-messages.test.ts`

**Interfaces:**
- Produces: `GmailMessageStub = { id: string; threadId: string }`
- Produces: `GmailClient.listMessageStubs(opts: { labelIds?: string[]; maxResults?: number; pageToken?: string }): Promise<{ messages: GmailMessageStub[]; nextPageToken?: string }>`

- [ ] **Step 1: Write the failing test**

Create `tests/gmail-list-messages.test.ts`. `GmailClient`'s constructor is `(tokens, fetchFn?, sleep?)`; inject a fake `fetchFn` and token source.

```typescript
import { describe, it, expect } from 'vitest'
import { GmailClient } from '../src/main/gmail/client'

const tokens = { getAccessToken: async () => 'tok' }
function jsonRes(body: unknown) {
  return { ok: true, status: 200, text: async () => JSON.stringify(body) } as unknown as Response
}

describe('listMessageStubs', () => {
  it('sends labelIds + maxResults and returns messages + nextPageToken', async () => {
    let seenUrl = ''
    const fetchFn = (async (url: string) => {
      seenUrl = url
      return jsonRes({ messages: [{ id: 'm1', threadId: 't1' }], nextPageToken: 'PAGE2' })
    }) as unknown as typeof fetch
    const client = new GmailClient(tokens, fetchFn)
    const r = await client.listMessageStubs({ labelIds: ['Label_7'], maxResults: 500 })
    expect(r.messages).toEqual([{ id: 'm1', threadId: 't1' }])
    expect(r.nextPageToken).toBe('PAGE2')
    expect(seenUrl).toContain('/messages?')
    expect(seenUrl).toContain('labelIds=Label_7')
    expect(seenUrl).toContain('maxResults=500')
  })

  it('defaults to empty list when Gmail omits messages', async () => {
    const fetchFn = (async () => jsonRes({})) as unknown as typeof fetch
    const client = new GmailClient(tokens, fetchFn)
    const r = await client.listMessageStubs({ labelIds: ['L'] })
    expect(r.messages).toEqual([])
    expect(r.nextPageToken).toBeUndefined()
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/gmail-list-messages.test.ts`
Expected: FAIL — `listMessageStubs is not a function`.

- [ ] **Step 3: Add the type**

In `src/main/gmail/api-types.ts`, add near the other stub types:

```typescript
export interface GmailMessageStub {
  id: string
  threadId: string
}
```

- [ ] **Step 4: Add the method**

In `src/main/gmail/client.ts`, import `GmailMessageStub` in the top type-import block, and add this method (place it right after `listThreadStubs`):

```typescript
  async listMessageStubs(opts: {
    labelIds?: string[]
    maxResults?: number
    pageToken?: string
  }): Promise<{ messages: GmailMessageStub[]; nextPageToken?: string }> {
    const params = new URLSearchParams()
    for (const l of opts.labelIds ?? []) params.append('labelIds', l)
    params.set('maxResults', String(opts.maxResults ?? 500))
    if (opts.pageToken) params.set('pageToken', opts.pageToken)
    const r = await this.request<{ messages?: GmailMessageStub[]; nextPageToken?: string }>(
      'GET',
      `/messages?${params.toString()}`,
    )
    return { messages: r.messages ?? [], nextPageToken: r.nextPageToken }
  }
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run tests/gmail-list-messages.test.ts`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add src/main/gmail/api-types.ts src/main/gmail/client.ts tests/gmail-list-messages.test.ts
git commit -m "feat: add Gmail listMessageStubs for label enumeration"
```

---

## Task 3: Label-copy orchestration module

**Files:**
- Create: `src/main/sync/label-copy.ts`
- Test: `tests/label-copy.test.ts`

**Interfaces:**
- Consumes: `filterUncopiedMessageIds` (Task 1), `GmailMessageStub` (Task 2), `listLabelRows` (`src/main/store/labels.ts`).
- Produces:
  - `LabelCopyClient` interface: `{ listMessageStubs(opts): Promise<{ messages: GmailMessageStub[]; nextPageToken?: string }>; createLabel(body: { name: string }): Promise<{ id: string }> }`
  - `enumerateLabelMessageIds(client: LabelCopyClient, labelId: string): Promise<string[]>`
  - `previewLabelCopy(db, client, sourceAccountId, targetAccountId, labelId): Promise<{ total: number; alreadyCopied: number; toCopyIds: string[] }>`
  - `resolveTargetLabelId(db, client, targetAccountId, labelName): Promise<string>`

- [ ] **Step 1: Write the failing test**

Create `tests/label-copy.test.ts`.

```typescript
import { describe, it, expect, beforeEach } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { enqueueTransfers } from '../src/main/store/transfers'
import { enumerateLabelMessageIds, previewLabelCopy, resolveTargetLabelId } from '../src/main/sync/label-copy'

function seedAccounts(db: DB): void {
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'a@x.com'), (2, 'b@x.com')`).run()
}

function fakeClient(pages: { messages: { id: string; threadId: string }[]; nextPageToken?: string }[]) {
  let call = 0
  const created: { name: string }[] = []
  return {
    created,
    listMessageStubs: async () => pages[call++] ?? { messages: [] },
    createLabel: async (body: { name: string }) => {
      created.push(body)
      return { id: 'NEW_LABEL_ID' }
    },
  }
}

describe('enumerateLabelMessageIds', () => {
  it('follows nextPageToken across pages', async () => {
    const client = fakeClient([
      { messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't1' }], nextPageToken: 'P2' },
      { messages: [{ id: 'm3', threadId: 't2' }] },
    ])
    expect(await enumerateLabelMessageIds(client, 'L')).toEqual(['m1', 'm2', 'm3'])
  })
})

describe('previewLabelCopy', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })
  it('counts total, alreadyCopied, and toCopy after dedupe', async () => {
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'L', unread: false }])
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m1'`).run()
    const client = fakeClient([{ messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't2' }] }])
    const r = await previewLabelCopy(db, client, 1, 2, 'L')
    expect(r.total).toBe(2)
    expect(r.alreadyCopied).toBe(1)
    expect(r.toCopyIds).toEqual(['m2'])
  })
})

describe('resolveTargetLabelId', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })
  it('reuses an existing same-named user label', async () => {
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'Label_9', 'Klanten', 'user')`).run()
    const client = fakeClient([])
    const id = await resolveTargetLabelId(db, client, 2, 'Klanten')
    expect(id).toBe('Label_9')
    expect(client.created).toEqual([])
  })
  it('creates the label when absent', async () => {
    const client = fakeClient([])
    const id = await resolveTargetLabelId(db, client, 2, 'Klanten')
    expect(id).toBe('NEW_LABEL_ID')
    expect(client.created).toEqual([{ name: 'Klanten' }])
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/label-copy.test.ts`
Expected: FAIL — cannot resolve `../src/main/sync/label-copy`.

- [ ] **Step 3: Create the module**

Create `src/main/sync/label-copy.ts`:

```typescript
import type { DB } from '../store/db'
import type { GmailMessageStub } from '../gmail/api-types'
import { filterUncopiedMessageIds } from '../store/transfers'
import { listLabelRows } from '../store/labels'

export interface LabelCopyClient {
  listMessageStubs(opts: {
    labelIds?: string[]
    maxResults?: number
    pageToken?: string
  }): Promise<{ messages: GmailMessageStub[]; nextPageToken?: string }>
  createLabel(body: { name: string }): Promise<{ id: string }>
}

export async function enumerateLabelMessageIds(client: LabelCopyClient, labelId: string): Promise<string[]> {
  const ids: string[] = []
  let pageToken: string | undefined
  do {
    const { messages, nextPageToken } = await client.listMessageStubs({
      labelIds: [labelId],
      maxResults: 500,
      pageToken,
    })
    for (const m of messages) ids.push(m.id)
    pageToken = nextPageToken
  } while (pageToken)
  return ids
}

export async function previewLabelCopy(
  db: DB,
  client: LabelCopyClient,
  sourceAccountId: number,
  targetAccountId: number,
  labelId: string,
): Promise<{ total: number; alreadyCopied: number; toCopyIds: string[] }> {
  const all = await enumerateLabelMessageIds(client, labelId)
  const toCopyIds = filterUncopiedMessageIds(db, sourceAccountId, targetAccountId, all)
  return { total: all.length, alreadyCopied: all.length - toCopyIds.length, toCopyIds }
}

export async function resolveTargetLabelId(
  db: DB,
  client: LabelCopyClient,
  targetAccountId: number,
  labelName: string,
): Promise<string> {
  const existing = listLabelRows(db, targetAccountId).find((l) => l.type === 'user' && l.name === labelName)
  if (existing) return existing.id
  const created = await client.createLabel({ name: labelName })
  return created.id
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/label-copy.test.ts`
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add src/main/sync/label-copy.ts tests/label-copy.test.ts
git commit -m "feat: add label-copy enumeration and target-label resolution"
```

---

## Task 4: IPC channels + renderer API

**Files:**
- Modify: `src/main/ipc.ts` (add two handlers next to `thread:transfer`)
- Modify: `src/renderer/src/api.ts`

**Interfaces:**
- Consumes: `previewLabelCopy`, `resolveTargetLabelId` (Task 3); `enqueueTransfers`, `processTransfers`, `syncLabels`, `clientFor`, `notifyTransferDone` (existing, already imported in `ipc.ts`).
- Produces (preload is a generic forwarder — no allow-list change):
  - `api.previewLabelCopy(sourceAccountId, labelId, targetAccountId): Promise<{ total: number; alreadyCopied: number; toCopy: number }>`
  - `api.startLabelCopy(sourceAccountId, labelId, labelName, targetAccountId): Promise<{ enqueued: number }>`

> This task is wiring across the IPC boundary (`ipcMain.handle` / preload / renderer `invoke`), which the node-env test runner cannot exercise — the same reason existing IPC handlers have no unit tests. Verification is `npm run typecheck` plus the Task 8 manual smoke. Do not invent a brittle IPC mock.

- [ ] **Step 1: Add the imports in `ipc.ts`**

At the top of `src/main/ipc.ts`, add:

```typescript
import { previewLabelCopy, resolveTargetLabelId } from './sync/label-copy'
```

(`syncLabels` is already imported — it is used by `relabel`. Confirm it is in scope; if not, add `import { syncLabels } from './sync/labels'`.)

- [ ] **Step 2: Add the two handlers**

In `src/main/ipc.ts`, immediately after the `thread:transfer` handler (ends ~line 563), add:

```typescript
  ipcMain.handle('label:copyToAccount:preview', async (_e, sourceAccountId: number, labelId: string, targetAccountId: number) => {
    const { total, alreadyCopied, toCopyIds } = await previewLabelCopy(
      ctx.db, clientFor(ctx, sourceAccountId), sourceAccountId, targetAccountId, labelId,
    )
    return { total, alreadyCopied, toCopy: toCopyIds.length }
  })
  ipcMain.handle('label:copyToAccount:start', async (_e, sourceAccountId: number, labelId: string, labelName: string, targetAccountId: number) => {
    const { toCopyIds } = await previewLabelCopy(
      ctx.db, clientFor(ctx, sourceAccountId), sourceAccountId, targetAccountId, labelId,
    )
    if (toCopyIds.length === 0) return { enqueued: 0 }
    const targetLabelId = await resolveTargetLabelId(ctx.db, clientFor(ctx, targetAccountId), targetAccountId, labelName)
    // Refresh the target's label list so a freshly created label shows in the sidebar.
    await syncLabels(ctx.db, targetAccountId, clientFor(ctx, targetAccountId), () => ctx.broadcast({ scope: 'labels', accountId: targetAccountId }))
    enqueueTransfers(
      ctx.db,
      toCopyIds.map((messageId) => ({
        sourceAccountId, targetAccountId, messageId,
        threadSubject: labelName, targetLabelId, unread: false,
      })),
    )
    ctx.broadcast({ scope: 'transfers' })
    void processTransfers(ctx.db, (id) => clientFor(ctx, id), () => ctx.broadcast({ scope: 'transfers' }), Date.now(), (done) => notifyTransferDone(ctx, done))
      .catch((e) => console.warn('[label-copy] immediate:', e))
    return { enqueued: toCopyIds.length }
  })
```

- [ ] **Step 3: Add the renderer API methods**

In `src/renderer/src/api.ts`, right after the `discardTransfer` line (~line 144), add:

```typescript
  previewLabelCopy: (sourceAccountId: number, labelId: string, targetAccountId: number) =>
    invoke<{ total: number; alreadyCopied: number; toCopy: number }>('label:copyToAccount:preview', sourceAccountId, labelId, targetAccountId),
  startLabelCopy: (sourceAccountId: number, labelId: string, labelName: string, targetAccountId: number) =>
    invoke<{ enqueued: number }>('label:copyToAccount:start', sourceAccountId, labelId, labelName, targetAccountId),
```

- [ ] **Step 4: Verify it typechecks**

Run: `npm run typecheck`
Expected: PASS (no errors). If `syncLabels` is reported undefined, add the import from Step 1.

- [ ] **Step 5: Commit**

```bash
git add src/main/ipc.ts src/renderer/src/api.ts
git commit -m "feat: add label-copy IPC channels and renderer API"
```

---

## Task 5: Label drag payload helper + Sidebar drag source

**Files:**
- Create: `src/renderer/src/lib/labelDrag.ts`
- Modify: `src/renderer/src/components/Sidebar.tsx`
- Modify: `src/renderer/src/App.tsx`
- Test: `tests/label-drag.test.ts`

**Interfaces:**
- Produces:
  - `LABEL_TRANSFER_TYPE = 'application/x-gmail-label'`
  - `LabelDragPayload = { accountId: number; labelId: string; labelName: string }`
  - `labelDragData(accountId: number, labelId: string, labelName: string): string`
  - `parseLabelDrag(data: string): LabelDragPayload | null`
- Consumes (Sidebar): new optional props `accountId?: number | null` and `onLabelDragChange?: (dragging: boolean) => void`.

The DOM drag wiring itself is not exercisable under the node-env runner (see the note in `DropBar.tsx`), so the branching logic lives in tested pure helpers; the component wiring stays thin.

- [ ] **Step 1: Write the failing test**

Create `tests/label-drag.test.ts`:

```typescript
import { describe, it, expect } from 'vitest'
import { LABEL_TRANSFER_TYPE, labelDragData, parseLabelDrag } from '../src/renderer/src/lib/labelDrag'

describe('labelDrag helpers', () => {
  it('has the stable MIME type', () => {
    expect(LABEL_TRANSFER_TYPE).toBe('application/x-gmail-label')
  })
  it('round-trips a payload', () => {
    const data = labelDragData(1, 'Label_7', 'Klanten')
    expect(parseLabelDrag(data)).toEqual({ accountId: 1, labelId: 'Label_7', labelName: 'Klanten' })
  })
  it('returns null on malformed data', () => {
    expect(parseLabelDrag('')).toBeNull()
    expect(parseLabelDrag('not json')).toBeNull()
    expect(parseLabelDrag('{"accountId":1}')).toBeNull()
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/label-drag.test.ts`
Expected: FAIL — cannot resolve `../src/renderer/src/lib/labelDrag`.

- [ ] **Step 3: Create the helper**

Create `src/renderer/src/lib/labelDrag.ts`:

```typescript
export const LABEL_TRANSFER_TYPE = 'application/x-gmail-label'

export interface LabelDragPayload {
  accountId: number
  labelId: string
  labelName: string
}

export function labelDragData(accountId: number, labelId: string, labelName: string): string {
  return JSON.stringify({ accountId, labelId, labelName } satisfies LabelDragPayload)
}

export function parseLabelDrag(data: string): LabelDragPayload | null {
  if (!data) return null
  try {
    const p = JSON.parse(data) as Partial<LabelDragPayload>
    if (typeof p.accountId !== 'number' || typeof p.labelId !== 'string' || typeof p.labelName !== 'string') {
      return null
    }
    return { accountId: p.accountId, labelId: p.labelId, labelName: p.labelName }
  } catch {
    return null
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/label-drag.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 5: Make Sidebar label rows draggable**

In `src/renderer/src/components/Sidebar.tsx`:

Add the import near the top:

```typescript
import { LABEL_TRANSFER_TYPE, labelDragData } from '../lib/labelDrag'
```

Extend the props destructuring and type to add `accountId` and `onLabelDragChange`:

```typescript
export function Sidebar({
  labels,
  view,
  counts,
  onSelect,
  onCompose,
  onManageLabels,
  onDropThread,
  accountId,
  onLabelDragChange,
}: {
  labels: LabelRow[]
  view: View
  counts: ViewCounts
  onSelect: (v: View) => void
  onCompose: () => void
  onManageLabels: () => void
  onDropThread?: (labelId: string, threadId: string) => void
  accountId?: number | null
  onLabelDragChange?: (dragging: boolean) => void
}) {
```

In `labelRow`, add drag attributes to the row `<div>` (the one with `key={l.id}`), only when `accountId` is set. Add these props alongside the existing `onClick` / `{...dropProps(...)}`:

```typescript
        draggable={accountId != null}
        onDragStart={(e) => {
          if (accountId == null) return
          e.dataTransfer.setData(LABEL_TRANSFER_TYPE, labelDragData(accountId, l.id, l.name))
          e.dataTransfer.effectAllowed = 'copy'
          onLabelDragChange?.(true)
        }}
        onDragEnd={() => onLabelDragChange?.(false)}
```

- [ ] **Step 6: Wire Sidebar in App**

In `src/renderer/src/App.tsx`, at the `<Sidebar ... />` render (~line 1412), add the two new props:

```typescript
        <Sidebar
          labels={labels}
          view={view}
          counts={viewCounts}
          onSelect={selectView}
          onCompose={() => openComposer(newComposeSeed())}
          onManageLabels={() => setManagingLabels(true)}
          onDropThread={dropOnLabel}
          accountId={selectedAccountId}
          onLabelDragChange={setDraggingThread}
        />
```

- [ ] **Step 7: Verify build + tests**

Run: `npm run typecheck && npx vitest run tests/label-drag.test.ts`
Expected: typecheck PASS; 3 tests PASS.

- [ ] **Step 8: Commit**

```bash
git add src/renderer/src/lib/labelDrag.ts src/renderer/src/components/Sidebar.tsx src/renderer/src/App.tsx tests/label-drag.test.ts
git commit -m "feat: make sidebar labels draggable"
```

---

## Task 6: Drop targets accept labels + App handler + i18n

**Files:**
- Modify: `src/renderer/src/components/DropBar.tsx`
- Modify: `src/renderer/src/components/AccountSwitcher.tsx`
- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`
- Test: `tests/account-switcher-drag.test.ts`

**Interfaces:**
- Consumes: `LABEL_TRANSFER_TYPE`, `parseLabelDrag`, `LabelDragPayload` (Task 5); `api.previewLabelCopy`, `api.startLabelCopy` (Task 4).
- Produces: `DropBar` and `AccountSwitcher` gain an optional `onDropLabel?: (targetAccountId: number, payload: LabelDragPayload) => void`; `shouldOpenMenuForDragTypes` returns true for label drags too.

- [ ] **Step 1: Extend the failing test**

In `tests/account-switcher-drag.test.ts`, add a case asserting `shouldOpenMenuForDragTypes` recognizes the label type:

```typescript
import { LABEL_TRANSFER_TYPE } from '../src/renderer/src/lib/labelDrag'
// ...
it('opens the menu for a dragged label too', () => {
  expect(shouldOpenMenuForDragTypes([LABEL_TRANSFER_TYPE])).toBe(true)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/account-switcher-drag.test.ts`
Expected: FAIL — `shouldOpenMenuForDragTypes([LABEL_TRANSFER_TYPE])` returns false.

- [ ] **Step 3: Update `AccountSwitcher.tsx`**

Add the import:

```typescript
import { LABEL_TRANSFER_TYPE, parseLabelDrag, type LabelDragPayload } from '../lib/labelDrag'
```

Extend `shouldOpenMenuForDragTypes`:

```typescript
export function shouldOpenMenuForDragTypes(types: ArrayLike<string>): boolean {
  const list = Array.from(types)
  return list.includes(THREAD_TRANSFER_TYPE) || list.includes(LABEL_TRANSFER_TYPE)
}
```

Add `onDropLabel` to the props (type + destructuring):

```typescript
  onDropLabel?: (targetAccountId: number, payload: LabelDragPayload) => void
```

Extend `dropHandlers` to route a label drop before the thread drop:

```typescript
  const dropHandlers = (accountId: number) => ({
    onDragOver: (e: React.DragEvent) => e.preventDefault(),
    onDrop: (e: React.DragEvent) => {
      const labelData = e.dataTransfer.getData(LABEL_TRANSFER_TYPE)
      if (labelData) {
        const p = parseLabelDrag(labelData)
        if (p && p.accountId !== accountId && onDropLabel) onDropLabel(accountId, p)
        setMenuOpen(false)
        setOpenedForDrag(false)
        return
      }
      const data = e.dataTransfer.getData(THREAD_TRANSFER_TYPE)
      if (!data || !onDropThread) return
      const p = JSON.parse(data) as { accountId: number; threadId: string }
      if (p.accountId !== accountId) onDropThread(accountId, p)
      setMenuOpen(false)
      setOpenedForDrag(false)
    },
  })
```

- [ ] **Step 4: Update `DropBar.tsx`**

Add the import:

```typescript
import { LABEL_TRANSFER_TYPE, parseLabelDrag, type LabelDragPayload } from '../lib/labelDrag'
```

Add `onDropLabel` to props (type + destructuring):

```typescript
  onDropLabel?: (targetAccountId: number, payload: LabelDragPayload) => void
```

Route labels first in `handleDrop`:

```typescript
  const handleDrop = (targetAccountId: number) => (e: React.DragEvent) => {
    e.preventDefault()
    setHotId(null)
    const labelData = e.dataTransfer.getData(LABEL_TRANSFER_TYPE)
    if (labelData) {
      const p = parseLabelDrag(labelData)
      if (p && p.accountId !== targetAccountId) onDropLabel?.(targetAccountId, p)
      return
    }
    const data = e.dataTransfer.getData(THREAD_TRANSFER_TYPE)
    if (!data) return
    const payload = JSON.parse(data) as { accountId: number; threadId: string }
    if (payload.accountId === targetAccountId) return
    onDropThread(targetAccountId, payload)
  }
```

- [ ] **Step 5: Add i18n strings**

In `src/renderer/src/i18n/en.ts` add:

```typescript
  'labelCopy.confirm': 'Copy {count} emails to {email}?',
  'labelCopy.confirmSkipped': 'Copy {count} emails to {email}? ({skipped} already copied)',
  'labelCopy.nothing': 'Nothing to copy — every email is already in that account.',
```

In `src/renderer/src/i18n/nl.ts` add the matching keys:

```typescript
  'labelCopy.confirm': '{count} e-mails kopiëren naar {email}?',
  'labelCopy.confirmSkipped': '{count} e-mails kopiëren naar {email}? ({skipped} al gekopieerd)',
  'labelCopy.nothing': 'Niets te kopiëren — alles staat al in dat account.',
```

- [ ] **Step 6: Add the `copyLabelToAccount` handler in App**

In `src/renderer/src/App.tsx`, add near `copyThread` (~line 904):

```typescript
  const copyLabelToAccount = async (targetAccountId: number, payload: { accountId: number; labelId: string; labelName: string }) => {
    if (payload.accountId === targetAccountId) return
    const target = accounts.find((a) => a.id === targetAccountId)
    const email = target?.email ?? ''
    const { toCopy, alreadyCopied } = await api.previewLabelCopy(payload.accountId, payload.labelId, targetAccountId)
    if (toCopy === 0) {
      setToast(t('labelCopy.nothing'))
      return
    }
    const message = alreadyCopied > 0
      ? t('labelCopy.confirmSkipped', { count: toCopy, email, skipped: alreadyCopied })
      : t('labelCopy.confirm', { count: toCopy, email })
    if (!confirm(message)) return
    await api.startLabelCopy(payload.accountId, payload.labelId, payload.labelName, targetAccountId)
    setToast(t('transfer.copying', { email }))
  }
```

- [ ] **Step 7: Pass `onDropLabel` to both drop targets in App**

At the `<AccountSwitcher ... >` render (~line 1390), add `onDropLabel={copyLabelToAccount}`. At the `<DropBar ... />` render (~line 1404), add `onDropLabel={copyLabelToAccount}`:

```typescript
        <DropBar accounts={accounts} activeAccountId={selectedAccountId} onDropThread={copyThread} onDropLabel={copyLabelToAccount} />
```

- [ ] **Step 8: Run tests + typecheck**

Run: `npm run typecheck && npx vitest run tests/account-switcher-drag.test.ts`
Expected: typecheck PASS; drag test PASS including the new label case.

- [ ] **Step 9: Commit**

```bash
git add src/renderer/src/components/DropBar.tsx src/renderer/src/components/AccountSwitcher.tsx src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/account-switcher-drag.test.ts
git commit -m "feat: accept label drops on accounts and wire label copy"
```

---

## Task 7: Full suite + manual smoke

**Files:** none (verification only)

- [ ] **Step 1: Run the full test suite**

Run: `npm test`
Expected: all tests pass (the four new files + the modified drag test + existing suite). If `better-sqlite3` throws an ABI/version error, run `npm rebuild better-sqlite3` first (the `pretest` hook normally does this).

- [ ] **Step 2: Typecheck + build**

Run: `npm run typecheck && npm run build`
Expected: both succeed.

- [ ] **Step 3: Manual smoke (two connected test accounts)**

Run the app (`npm run dev`, or the Windows-native recipe from project memory). Then:
1. In account A, pick a small user label (a handful of mails).
2. Drag the label from the sidebar. Confirm the DropBar appears at top-center and the account menu opens on hover.
3. Drop it on account B. Confirm the dialog shows the correct count.
4. Confirm → the transfer strip shows progress; when done, switch to B.
5. Verify: a label of the same name exists in B, the mails are under it, and they are **not** in B's inbox.
6. Re-drag the same label onto B → the dialog reports nothing to copy (or only new mails), and no duplicates appear in B.

- [ ] **Step 4: Commit any fixes, then finish the branch**

If smoke testing surfaced fixes, commit them. Then use superpowers:finishing-a-development-branch to open the PR.

---

## Self-Review (author)

- **Spec coverage:** draggable labels (T5), drop onto account (T6), enumerate all label mail via `messages.list` (T2/T3), same-named target label create/reuse (T3), confirmation with count (T6), dedupe skip (T1/T3), reuse transfer queue/worker/strip (T4, no worker change), label-only/no-INBOX + read state (T4 enqueue), edge cases empty/same-account/disconnected (T3 returns 0 → toast; T6 guards `accountId !== targetAccountId`; held handled by existing strip). All covered.
- **Placeholder scan:** no TBD/TODO; every code step shows real code.
- **Type consistency:** `previewLabelCopy` returns `toCopyIds` (module) → IPC maps to `toCopy` number → renderer reads `{ total, alreadyCopied, toCopy }`. `LabelDragPayload` shape identical across `labelDrag.ts`, DropBar, AccountSwitcher, App handler. `enqueueTransfers` row shape matches `Omit<TransferRow,'id'|'state'|'attempts'|'lastError'>`.
