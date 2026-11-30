# Gmail Native v2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace v1's fetch-on-demand polling with a history-API sync engine (delta loop + 90-day backfill) and build the Gmail features it unlocks: desktop notifications, hybrid search, full label management, stars, drag & drop (move-to-label and cross-account copy), drafts sync, forward, undo send, and app-local snooze.

**Architecture:** All Google traffic stays in the Electron main process; the renderer reads SQLite via IPC and issues commands (v1's hard rule, unchanged). The delta loop (`history.list`) replaces the top-50 poll; a resumable throttled backfill fills 90 days behind it. An FTS5 index over messages powers local search; remote search hydrates into the same store. New queues (transfers) copy the outbox's claim/retry state machine.

**Tech Stack:** Electron ^42 + React + electron-vite, TypeScript strict, better-sqlite3 (FTS5), Vitest 4 (`vitest.config.mts`).

**Spec:** `docs/superpowers/specs/2026-07-10-gmail-native-v2-design.md`

## Global Constraints

- Commits: type-only Conventional Commits (`feat:`, `fix:`, `test:`, `docs:`, `chore:`), imperative, ≤72 chars, **NO Co-Authored-By trailer ever** (house rule).
- Never remove the `predev`/`pretest` npm hooks (they rebuild better-sqlite3 between Electron/Node ABIs).
- `electron` stays pinned `^42`; `@vitejs/plugin-react` stays `^5`. Do not upgrade.
- Vitest config is `vitest.config.mts` and aliases `electron` → `tests/electron-stub.ts`. Pure-logic tests only; never call live Google.
- The renderer NEVER talks to Google. New features = store reads + IPC commands only.
- Mutations are server-first: call the Gmail API, then update SQLite, then `notify()` (see `src/main/sync/actions.ts`).
- `MIGRATIONS` in `src/main/store/db.ts` is append-only. Never edit migration 1.
- Verify with `npm test` and `npm run typecheck` (UI-only steps: typecheck; there is no React test rig).
- OAuth scope stays `gmail.modify` (it covers history, labels CRUD, drafts, insert — everything v2 needs).
- Deviation from spec noted: undo-send reuses the existing `outbox.next_attempt_at` column instead of adding `send_after` — same semantics, no schema change.

## File Map (created / modified)

| Area | Files |
|---|---|
| Schema | M `src/main/store/db.ts` (migration 2: sync_state cols, snoozes, drafts, transfers, labels.color, accounts.notifications_muted, `messages_fts` + triggers) |
| Auth | M `src/main/auth/token-provider.ts` (in-flight dedup) |
| API client | M `src/main/gmail/client.ts`, M `src/main/gmail/api-types.ts` (history, generic thread list, raw get, insert, labels/drafts CRUD, attachments) |
| Sync | C `src/main/store/sync-state.ts`, C `src/main/sync/delta.ts`, C `src/main/sync/backfill.ts`, C `src/main/sync/loop.ts` (replaces `poller.ts`), M `src/main/sync/inbox.ts` (refreshLabelView), M `src/main/sync/actions.ts` (labels/star/move), C `src/main/sync/transfer.ts`, C `src/main/sync/snooze.ts`, C `src/main/sync/drafts.ts`, C `src/main/sync/search-remote.ts` |
| Store | C `src/main/store/labels.ts`, C `src/main/store/search.ts`, C `src/main/store/transfers.ts`, C `src/main/store/drafts.ts`, C `src/main/store/snoozes.ts`, M `src/main/store/threads.ts` (listThreadsByLabel, unreadCountByLabel), M `src/main/store/accounts.ts` (muted), M `src/main/store/outbox.ts` (delay/cancel/discard) |
| Main | M `src/main/index.ts` (loop wiring, will-frame-navigate deny), C `src/main/notify.ts`, M `src/main/ipc.ts` |
| Shared | M `src/shared/types.ts` (ComposeSeed, LabelRow, DraftRow, TransferRow, scopes), C `src/shared/search.ts` (query parser), C `src/shared/forward.ts` |
| Renderer | M `src/renderer/src/App.tsx` (View state), M `api.ts`, M `preload/index.ts` (onOpenThread), C `components/Sidebar.tsx`, C `components/SearchBar.tsx`, C `components/LabelManager.tsx`, M `components/ThreadList.tsx` (star, snooze, drag), M `components/ThreadReader.tsx` (labels menu, forward), M `components/Composer.tsx` (ComposeSeed, autosave), M `components/AccountSwitcher.tsx` (mute, drop target) |

Milestones: Tasks 1–6 **Sync** · 7 **Notify** · 8–11 **Search** · 12–16 **Organize** · 17–19 **Write+** · 20 **Snooze**.

---

### Task 1: Migration 2 — v2 schema + FTS5 index

**Files:**
- Modify: `src/main/store/db.ts`
- Test: `tests/db.test.ts` (append)

**Interfaces:**
- Consumes: existing `MIGRATIONS` array, `openDb`.
- Produces: tables `snoozes`, `drafts`, `transfers`, `messages_fts` (+ triggers `messages_fts_ai/ad/au`); columns `sync_state.backfill_cursor TEXT`, `sync_state.backfill_done INTEGER DEFAULT 0`, `labels.color TEXT`, `accounts.notifications_muted INTEGER DEFAULT 0`. Later tasks rely on these exact names.

- [ ] **Step 1: Write the failing tests** — append to `tests/db.test.ts`:

```ts
test('migration 2 creates v2 tables and columns', () => {
  const db = openDb(':memory:')
  const tables = db.prepare(`SELECT name FROM sqlite_master WHERE type IN ('table','trigger')`).all() as { name: string }[]
  const names = tables.map((t) => t.name)
  for (const t of ['snoozes', 'drafts', 'transfers', 'messages_fts', 'messages_fts_ai', 'messages_fts_ad', 'messages_fts_au']) {
    expect(names).toContain(t)
  }
  expect(() => db.prepare(`SELECT backfill_cursor, backfill_done FROM sync_state`).all()).not.toThrow()
  expect(() => db.prepare(`SELECT color FROM labels`).all()).not.toThrow()
  expect(() => db.prepare(`SELECT notifications_muted FROM accounts`).all()).not.toThrow()
})

test('fts index follows message insert, update, delete', () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (email) VALUES ('a@example.com')`).run()
  db.prepare(
    `INSERT INTO messages (account_id, id, thread_id, from_addr, subject, body_text) VALUES (1, 'm1', 't1', 'Bob <bob@x.com>', 'Quarterly numbers', 'the spreadsheet is attached')`,
  ).run()
  const hit = () => db.prepare(`SELECT rowid FROM messages_fts WHERE messages_fts MATCH 'spreadsheet'`).all()
  expect(hit()).toHaveLength(1)
  db.prepare(`UPDATE messages SET body_text = 'totally different' WHERE id = 'm1'`).run()
  expect(hit()).toHaveLength(0)
  db.prepare(`DELETE FROM messages WHERE id = 'm1'`).run()
  expect(db.prepare(`SELECT rowid FROM messages_fts`).all()).toHaveLength(0)
})
```

- [ ] **Step 2: Run to verify failure**

Run: `npm test -- db` — Expected: FAIL (`messages_fts` missing).

- [ ] **Step 3: Append migration 2 to `MIGRATIONS` in `src/main/store/db.ts`** (new array element after migration 1; do not touch migration 1):

```ts
  `
  ALTER TABLE sync_state ADD COLUMN backfill_cursor TEXT;
  ALTER TABLE sync_state ADD COLUMN backfill_done INTEGER NOT NULL DEFAULT 0;
  ALTER TABLE labels ADD COLUMN color TEXT;
  ALTER TABLE accounts ADD COLUMN notifications_muted INTEGER NOT NULL DEFAULT 0;
  CREATE TABLE snoozes (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    thread_id TEXT NOT NULL,
    wake_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, thread_id)
  );
  CREATE TABLE drafts (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    draft_id TEXT NOT NULL,
    payload TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, draft_id)
  );
  CREATE TABLE transfers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    target_account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    thread_subject TEXT NOT NULL DEFAULT '',
    target_label_id TEXT NOT NULL DEFAULT 'INBOX',
    unread INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  CREATE VIRTUAL TABLE messages_fts USING fts5(subject, from_addr, to_addrs, body);
  CREATE TRIGGER messages_fts_ai AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, subject, from_addr, to_addrs, body)
    VALUES (new.rowid, new.subject, new.from_addr, new.to_addrs, coalesce(new.body_text, ''));
  END;
  CREATE TRIGGER messages_fts_ad AFTER DELETE ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid = old.rowid;
  END;
  CREATE TRIGGER messages_fts_au AFTER UPDATE ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid = old.rowid;
    INSERT INTO messages_fts (rowid, subject, from_addr, to_addrs, body)
    VALUES (new.rowid, new.subject, new.from_addr, new.to_addrs, coalesce(new.body_text, ''));
  END;
  INSERT INTO messages_fts (rowid, subject, from_addr, to_addrs, body)
  SELECT rowid, subject, from_addr, to_addrs, coalesce(body_text, '') FROM messages;
  `,
```

Note: `body_text` only — HTML-only messages are findable by subject/sender. The final `INSERT … SELECT` indexes any pre-existing v1 rows.

- [ ] **Step 4: Run to verify pass** — `npm test -- db` PASS, then full `npm test` (77+ green) and `npm run typecheck`.

- [ ] **Step 5: Commit** — `git add src/main/store/db.ts tests/db.test.ts && git commit -m "feat: add v2 schema and message full-text index"`

---

### Task 2: Token-refresh in-flight dedup

**Files:**
- Modify: `src/main/auth/token-provider.ts`
- Test: `tests/token-provider.test.ts` (append)

**Interfaces:**
- Consumes: `AccountTokenProvider.getAccessToken(force?)`.
- Produces: same signature; concurrent callers now share one refresh HTTP call.

- [ ] **Step 1: Write the failing test** — append to `tests/token-provider.test.ts` (follow the file's existing fake-fetch pattern; it stubs `refreshAccessToken` via a `fetchFn` that returns a token JSON):

```ts
test('concurrent getAccessToken calls share one refresh request', async () => {
  let calls = 0
  const fetchFn = (async () => {
    calls++
    await new Promise((r) => setTimeout(r, 10))
    return new Response(JSON.stringify({ access_token: 'tok', expires_in: 3600 }), { status: 200 })
  }) as typeof fetch
  const db = openDb(':memory:')
  const account = upsertAccount(db, 'a@example.com', cipher.encrypt('refresh'))
  const p = new AccountTokenProvider(db, account.id, cfg, cipher, () => {}, fetchFn)
  const [t1, t2, t3] = await Promise.all([p.getAccessToken(), p.getAccessToken(), p.getAccessToken()])
  expect([t1, t2, t3]).toEqual(['tok', 'tok', 'tok'])
  expect(calls).toBe(1)
})
```

(Reuse the test file's existing `cfg`/`cipher` fixtures; if named differently, match the file.)

- [ ] **Step 2: Run to verify failure** — `npm test -- token-provider` — Expected: FAIL (`calls` is 3).

- [ ] **Step 3: Implement** — in `AccountTokenProvider`, add a private in-flight promise; concurrent callers await it:

```ts
  private inFlight: Promise<string> | null = null

  async getAccessToken(force = false): Promise<string> {
    if (!force && this.cached && Date.now() < this.cached.expiresAt - EXPIRY_MARGIN_MS) {
      return this.cached.token
    }
    if (!this.inFlight) {
      this.inFlight = this.refresh().finally(() => {
        this.inFlight = null
      })
    }
    return this.inFlight
  }

  private async refresh(): Promise<string> {
    const enc = getRefreshTokenEnc(this.db, this.accountId)
    if (!enc) throw new AuthNeededError(`account ${this.accountId} has no refresh token`)
    try {
      const t = await refreshAccessToken(this.cfg, this.cipher.decrypt(enc), this.fetchFn)
      this.seed(t.access_token, t.expires_in)
      return t.access_token
    } catch (e) {
      if (e instanceof InvalidGrantError) {
        setConnectionState(this.db, this.accountId, 'reconnect_needed')
        this.notify()
        throw new AuthNeededError(`account ${this.accountId} needs reconnect`)
      }
      throw e
    }
  }
```

- [ ] **Step 4: Run to verify pass** — `npm test -- token-provider` PASS; full `npm test` green.

- [ ] **Step 5: Commit** — `git commit -m "fix: dedupe concurrent token refreshes"` (with both files staged).

---

### Task 3: GmailClient v2 endpoints

**Files:**
- Modify: `src/main/gmail/client.ts`, `src/main/gmail/api-types.ts`
- Test: `tests/gmail-client.test.ts` (append)

**Interfaces:**
- Consumes: existing `request()` retry core, `TokenSource`.
- Produces (later tasks call these exact signatures):
  - `class GmailApiError extends Error { status: number }` — thrown by all requests.
  - `listHistory(startHistoryId: string, pageToken?: string): Promise<GmailHistoryResponse>`
  - `listThreadStubs(opts: { labelIds?: string[]; q?: string; maxResults?: number; pageToken?: string }): Promise<{ threads: GmailThreadStub[]; nextPageToken?: string }>`
  - `getMessageRaw(id: string): Promise<{ raw: string }>` · `getAttachment(messageId: string, attachmentId: string): Promise<{ data: string }>`
  - `insertMessage(raw: string, labelIds: string[]): Promise<{ id: string }>` (uses `internalDateSource=dateHeader`)
  - `listLabels(): Promise<GmailApiLabel[]>` · `createLabel(body: GmailLabelBody): Promise<GmailApiLabel>` · `updateLabel(id: string, body: GmailLabelBody): Promise<GmailApiLabel>` · `deleteLabel(id: string): Promise<unknown>`
  - `listDrafts(): Promise<GmailDraftStub[]>` · `getDraft(id: string): Promise<GmailApiDraft>` · `createDraft(raw: string, threadId?: string): Promise<{ id: string }>` · `updateDraft(id: string, raw: string, threadId?: string): Promise<{ id: string }>` · `deleteDraft(id: string): Promise<unknown>`

- [ ] **Step 1: Add types to `src/main/gmail/api-types.ts`:**

```ts
export interface GmailHistoryMessageStub {
  id: string
  threadId: string
  labelIds?: string[]
}

export interface GmailHistoryRecord {
  id: string
  messagesAdded?: { message: GmailHistoryMessageStub }[]
  messagesDeleted?: { message: GmailHistoryMessageStub }[]
  labelsAdded?: { message: GmailHistoryMessageStub; labelIds: string[] }[]
  labelsRemoved?: { message: GmailHistoryMessageStub; labelIds: string[] }[]
}

export interface GmailHistoryResponse {
  history?: GmailHistoryRecord[]
  nextPageToken?: string
  historyId: string
}

export interface GmailApiLabel {
  id: string
  name: string
  type: 'system' | 'user'
  color?: { backgroundColor: string; textColor: string }
}

export interface GmailLabelBody {
  name: string
  color?: { backgroundColor: string; textColor: string }
}

export interface GmailDraftStub {
  id: string
  message: { id: string; threadId: string }
}

export interface GmailApiDraft {
  id: string
  message: GmailApiMessage
}
```

- [ ] **Step 2: Write the failing tests** — append to `tests/gmail-client.test.ts` (follow the file's existing fake-fetch style: a `fetchFn` that records URL/method/body and returns canned JSON):

```ts
test('listHistory hits the history endpoint with startHistoryId and pageToken', async () => {
  const { client, calls } = fakeClient({ history: [], historyId: '99' })
  await client.listHistory('42', 'PT')
  expect(calls[0].url).toContain('/history?startHistoryId=42&pageToken=PT')
})

test('listThreadStubs builds labelIds, q, and pageToken params', async () => {
  const { client, calls } = fakeClient({ threads: [{ id: 't1' }], nextPageToken: 'N' })
  const r = await client.listThreadStubs({ labelIds: ['SPAM'], q: 'newer_than:90d', maxResults: 25, pageToken: 'P' })
  expect(calls[0].url).toContain('labelIds=SPAM')
  expect(calls[0].url).toContain(`q=${encodeURIComponent('newer_than:90d')}`)
  expect(r.threads).toHaveLength(1)
  expect(r.nextPageToken).toBe('N')
})

test('insertMessage posts raw with dateHeader source and labels', async () => {
  const { client, calls } = fakeClient({ id: 'new' })
  await client.insertMessage('RAW64', ['INBOX', 'UNREAD'])
  expect(calls[0].url).toContain('/messages?internalDateSource=dateHeader')
  expect(JSON.parse(calls[0].body!)).toEqual({ raw: 'RAW64', labelIds: ['INBOX', 'UNREAD'] })
})

test('errors carry the http status', async () => {
  const { client } = fakeClient(null, 404)
  await expect(client.listHistory('42')).rejects.toMatchObject({ status: 404 })
})
```

Add a small `fakeClient(json: unknown, status = 200)` helper in the test file if one doesn't exist, returning `{ client, calls }` where `calls` records `{ url, method, body }`.

- [ ] **Step 3: Run to verify failure** — `npm test -- gmail-client` FAIL (methods missing).

- [ ] **Step 4: Implement in `src/main/gmail/client.ts`:**

```ts
export class GmailApiError extends Error {
  constructor(message: string, public status: number) {
    super(message)
  }
}
```

Change the terminal `throw` in `request()` to:

```ts
      throw new GmailApiError(`Gmail API ${method} ${path} failed: ${res.status} ${await res.text()}`, res.status)
```

Add methods (keep `listInboxThreads` delegating so v1 callers/tests stay green):

```ts
  listHistory(startHistoryId: string, pageToken?: string): Promise<GmailHistoryResponse> {
    const pt = pageToken ? `&pageToken=${pageToken}` : ''
    return this.request('GET', `/history?startHistoryId=${startHistoryId}${pt}`)
  }

  async listThreadStubs(opts: {
    labelIds?: string[]
    q?: string
    maxResults?: number
    pageToken?: string
  }): Promise<{ threads: GmailThreadStub[]; nextPageToken?: string }> {
    const params = new URLSearchParams()
    for (const l of opts.labelIds ?? []) params.append('labelIds', l)
    if (opts.q) params.set('q', opts.q)
    params.set('maxResults', String(opts.maxResults ?? 50))
    if (opts.pageToken) params.set('pageToken', opts.pageToken)
    const r = await this.request<{ threads?: GmailThreadStub[]; nextPageToken?: string }>(
      'GET',
      `/threads?${params.toString()}`,
    )
    return { threads: r.threads ?? [], nextPageToken: r.nextPageToken }
  }

  async listInboxThreads(maxResults = 50): Promise<GmailThreadStub[]> {
    return (await this.listThreadStubs({ labelIds: ['INBOX'], maxResults })).threads
  }

  getMessageRaw(id: string): Promise<{ raw: string }> {
    return this.request('GET', `/messages/${id}?format=raw`)
  }

  getAttachment(messageId: string, attachmentId: string): Promise<{ data: string }> {
    return this.request('GET', `/messages/${messageId}/attachments/${attachmentId}`)
  }

  insertMessage(raw: string, labelIds: string[]): Promise<{ id: string }> {
    return this.request('POST', '/messages?internalDateSource=dateHeader', { raw, labelIds })
  }

  async listLabels(): Promise<GmailApiLabel[]> {
    const r = await this.request<{ labels?: GmailApiLabel[] }>('GET', '/labels')
    return r.labels ?? []
  }

  createLabel(body: GmailLabelBody): Promise<GmailApiLabel> {
    return this.request('POST', '/labels', body)
  }

  updateLabel(id: string, body: GmailLabelBody): Promise<GmailApiLabel> {
    return this.request('PATCH', `/labels/${id}`, body)
  }

  deleteLabel(id: string): Promise<unknown> {
    return this.request('DELETE', `/labels/${id}`)
  }

  async listDrafts(): Promise<GmailDraftStub[]> {
    const r = await this.request<{ drafts?: GmailDraftStub[] }>('GET', '/drafts?maxResults=100')
    return r.drafts ?? []
  }

  getDraft(id: string): Promise<GmailApiDraft> {
    return this.request('GET', `/drafts/${id}?format=full`)
  }

  createDraft(raw: string, threadId?: string): Promise<{ id: string }> {
    return this.request('POST', '/drafts', { message: threadId ? { raw, threadId } : { raw } })
  }

  updateDraft(id: string, raw: string, threadId?: string): Promise<{ id: string }> {
    return this.request('PUT', `/drafts/${id}`, { message: threadId ? { raw, threadId } : { raw } })
  }

  deleteDraft(id: string): Promise<unknown> {
    return this.request('DELETE', `/drafts/${id}`)
  }
```

Import the new types at the top. Also extend `getProfile` typing: `getProfile(): Promise<{ emailAddress: string; historyId?: string }>`.

- [ ] **Step 5: Run to verify pass** — `npm test -- gmail-client` PASS; `npm run typecheck` clean.

- [ ] **Step 6: Commit** — `git commit -m "feat: extend gmail client with history, labels, drafts, insert"`

---

### Task 4: Sync-state store + delta sync

**Files:**
- Create: `src/main/store/sync-state.ts`, `src/main/sync/delta.ts`
- Test: `tests/delta-sync.test.ts` (new), reuse `tests/fixtures/thread-metadata.ts`

**Interfaces:**
- Consumes: `mapThread`, `upsertThread`, `setThreadLabels`, `deleteThreadRows`, `getThread` from stores; `refreshInbox` + `ThreadFetcher` from `sync/inbox.ts`; `GmailApiError`.
- Produces:
  - `getSyncState(db, accountId): { historyId: string | null; backfillCursor: string | null; backfillDone: boolean }`
  - `setHistoryId(db, accountId, historyId: string): void` · `setBackfillCursor(db, accountId, cursor: string | null): void` · `markBackfillDone(db, accountId): void` (all upsert the row)
  - `interface NewInboxMessage { threadId: string; messageId: string; from: string; subject: string; snippet: string }`
  - `interface DeltaClient extends ThreadFetcher { getProfile(): Promise<{ emailAddress: string; historyId?: string }>; listHistory(startHistoryId: string, pageToken?: string): Promise<GmailHistoryResponse> }`
  - `runDelta(db, accountId, client: DeltaClient, notify: () => void): Promise<NewInboxMessage[]>`

- [ ] **Step 1: Write `src/main/store/sync-state.ts`** (no test of its own; covered via delta tests):

```ts
import type { DB } from './db'

export interface SyncStateRow {
  historyId: string | null
  backfillCursor: string | null
  backfillDone: boolean
}

export function getSyncState(db: DB, accountId: number): SyncStateRow {
  const r = db
    .prepare(`SELECT history_id, backfill_cursor, backfill_done FROM sync_state WHERE account_id = ?`)
    .get(accountId) as { history_id: string | null; backfill_cursor: string | null; backfill_done: number } | undefined
  return {
    historyId: r?.history_id ?? null,
    backfillCursor: r?.backfill_cursor ?? null,
    backfillDone: r?.backfill_done === 1,
  }
}

function upsert(db: DB, accountId: number, col: string, value: string | number | null): void {
  db.prepare(
    `INSERT INTO sync_state (account_id, ${col}) VALUES (?, ?)
     ON CONFLICT(account_id) DO UPDATE SET ${col} = excluded.${col}`,
  ).run(accountId, value)
}

export function setHistoryId(db: DB, accountId: number, historyId: string): void {
  upsert(db, accountId, 'history_id', historyId)
}

export function setBackfillCursor(db: DB, accountId: number, cursor: string | null): void {
  upsert(db, accountId, 'backfill_cursor', cursor)
}

export function markBackfillDone(db: DB, accountId: number): void {
  upsert(db, accountId, 'backfill_done', 1)
}
```

- [ ] **Step 2: Write the failing tests** — `tests/delta-sync.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, listThreads, upsertThread } from '../src/main/store/threads'
import { getSyncState, setHistoryId } from '../src/main/store/sync-state'
import { runDelta, type DeltaClient } from '../src/main/sync/delta'
import { GmailApiError } from '../src/main/gmail/client'
import type { GmailHistoryResponse } from '../src/main/gmail/api-types'
import { threadMetadata } from './fixtures/thread-metadata'

function fakeClient(pages: GmailHistoryResponse[] | 'expired'): DeltaClient {
  let call = 0
  return {
    getProfile: async () => ({ emailAddress: 'me@example.com', historyId: '500' }),
    listHistory: async () => {
      if (pages === 'expired') throw new GmailApiError('expired', 404)
      return pages[call++]
    },
    listInboxThreads: async () => [],
    getThreadMetadata: async () => threadMetadata,
    getThreadFull: async () => threadMetadata,
  }
}

function seedAccount(db: ReturnType<typeof openDb>) {
  return upsertAccount(db, 'me@example.com', Buffer.from('rt')).id
}

test('first run baselines from profile historyId and does a full refresh', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  const news = await runDelta(db, accountId, fakeClient([]), () => {})
  expect(getSyncState(db, accountId).historyId).toBe('500')
  expect(news).toEqual([])
})

test('messagesAdded upserts the thread and reports new inbox mail', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  const page: GmailHistoryResponse = {
    historyId: '200',
    history: [
      {
        id: '150',
        messagesAdded: [{ message: { id: 'm-new', threadId: threadMetadata.id, labelIds: ['INBOX', 'UNREAD'] } }],
      },
    ],
  }
  const news = await runDelta(db, accountId, fakeClient([page]), () => {})
  expect(getThread(db, accountId, threadMetadata.id)).not.toBeNull()
  expect(getSyncState(db, accountId).historyId).toBe('200')
  expect(news).toHaveLength(1)
  expect(news[0].threadId).toBe(threadMetadata.id)
})

test('labelsRemoved INBOX drops the thread from the inbox without a fetch', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  upsertThread(db, accountId, {
    id: 't9', snippet: '', subject: 'x', participants: '', lastMessageAt: 5, unread: false, labelIds: ['INBOX'],
  })
  const page: GmailHistoryResponse = {
    historyId: '200',
    history: [{ id: '150', labelsRemoved: [{ message: { id: 'm9', threadId: 't9' }, labelIds: ['INBOX'] }] }],
  }
  await runDelta(db, accountId, fakeClient([page]), () => {})
  expect(listThreads(db, accountId).map((t) => t.id)).not.toContain('t9')
})

test('expired history (404) re-baselines instead of throwing', async () => {
  const db = openDb(':memory:')
  const accountId = seedAccount(db)
  setHistoryId(db, accountId, '100')
  const news = await runDelta(db, accountId, fakeClient('expired'), () => {})
  expect(news).toEqual([])
  expect(getSyncState(db, accountId).historyId).toBe('500')
})
```

- [ ] **Step 3: Run to verify failure** — `npm test -- delta-sync` FAIL (module missing).

- [ ] **Step 4: Implement `src/main/sync/delta.ts`:**

```ts
import type { DB } from '../store/db'
import type { GmailHistoryRecord, GmailHistoryResponse } from '../gmail/api-types'
import { GmailApiError } from '../gmail/client'
import { mapThread } from '../gmail/mapping'
import { deleteThreadRows, setThreadLabels, upsertThread } from '../store/threads'
import { getSyncState, setHistoryId } from '../store/sync-state'
import { refreshInbox, type ThreadFetcher } from './inbox'

export interface NewInboxMessage {
  threadId: string
  messageId: string
  from: string
  subject: string
  snippet: string
}

export interface DeltaClient extends ThreadFetcher {
  getProfile(): Promise<{ emailAddress: string; historyId?: string }>
  listHistory(startHistoryId: string, pageToken?: string): Promise<GmailHistoryResponse>
}

async function baseline(db: DB, accountId: number, client: DeltaClient, notify: () => void): Promise<void> {
  const profile = await client.getProfile()
  if (profile.historyId) setHistoryId(db, accountId, profile.historyId)
  await refreshInbox(db, accountId, client, notify)
}

export async function runDelta(
  db: DB,
  accountId: number,
  client: DeltaClient,
  notify: () => void,
): Promise<NewInboxMessage[]> {
  const state = getSyncState(db, accountId)
  if (!state.historyId) {
    await baseline(db, accountId, client, notify)
    return []
  }

  const records: GmailHistoryRecord[] = []
  let latestHistoryId = state.historyId
  let pageToken: string | undefined
  try {
    do {
      const page = await client.listHistory(state.historyId, pageToken)
      records.push(...(page.history ?? []))
      latestHistoryId = page.historyId
      pageToken = page.nextPageToken
    } while (pageToken)
  } catch (e) {
    if (e instanceof GmailApiError && e.status === 404) {
      await baseline(db, accountId, client, notify)
      return []
    }
    throw e
  }

  const toRefetch = new Set<string>()
  const addedInbox: { threadId: string; messageId: string }[] = []
  for (const rec of records) {
    for (const { message, labelIds } of rec.labelsAdded ?? []) {
      setThreadLabels(db, accountId, message.threadId, labelIds, [])
    }
    for (const { message, labelIds } of rec.labelsRemoved ?? []) {
      setThreadLabels(db, accountId, message.threadId, [], labelIds)
    }
    for (const { message } of rec.messagesAdded ?? []) {
      toRefetch.add(message.threadId)
      const labels = message.labelIds ?? []
      if (labels.includes('INBOX') && !labels.includes('DRAFT')) {
        addedInbox.push({ threadId: message.threadId, messageId: message.id })
      }
    }
    for (const { message } of rec.messagesDeleted ?? []) {
      toRefetch.add(message.threadId)
    }
  }

  const news: NewInboxMessage[] = []
  for (const threadId of toRefetch) {
    try {
      const { thread, messages } = mapThread(await client.getThreadMetadata(threadId))
      upsertThread(db, accountId, thread)
      for (const a of addedInbox.filter((x) => x.threadId === threadId)) {
        const m = messages.find((msg) => msg.id === a.messageId)
        news.push({
          threadId,
          messageId: a.messageId,
          from: m?.from ?? thread.participants,
          subject: m?.subject ?? thread.subject,
          snippet: thread.snippet,
        })
      }
    } catch (e) {
      if (e instanceof GmailApiError && e.status === 404) {
        deleteThreadRows(db, accountId, threadId)
      } else {
        throw e
      }
    }
  }

  setHistoryId(db, accountId, latestHistoryId)
  if (records.length > 0) notify()
  return news
}
```

- [ ] **Step 5: Run to verify pass** — `npm test -- delta-sync` PASS; full suite green; typecheck clean.

- [ ] **Step 6: Commit** — `git commit -m "feat: add history delta sync with expired-history rebaseline"`

---

### Task 5: Backfill engine

**Files:**
- Create: `src/main/sync/backfill.ts`
- Test: `tests/backfill.test.ts` (new), reuse `tests/fixtures/thread-full.ts`

**Interfaces:**
- Consumes: `listThreadStubs`, `getThreadFull` (client); `upsertThread`, `upsertMessages` (store); `getSyncState`, `setBackfillCursor`, `markBackfillDone` (sync-state).
- Produces:
  - `const BACKFILL_QUERY = 'newer_than:90d -in:spam -in:trash'`
  - `const BACKFILL_PAGE_SIZE = 25`
  - `interface BackfillClient { listThreadStubs(opts: { q?: string; maxResults?: number; pageToken?: string }): Promise<{ threads: GmailThreadStub[]; nextPageToken?: string }>; getThreadFull(id: string): Promise<GmailApiThread> }`
  - `backfillStep(db, accountId, client: BackfillClient, notify: () => void): Promise<'done' | 'more'>` — processes exactly one page per call, persists the cursor, sets `backfill_done` when the last page is consumed.

- [ ] **Step 1: Write the failing tests** — `tests/backfill.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getMessages, getThread } from '../src/main/store/threads'
import { getSyncState, setBackfillCursor } from '../src/main/store/sync-state'
import { backfillStep, type BackfillClient } from '../src/main/sync/backfill'
import { threadFull } from './fixtures/thread-full'

function twoPageClient(log: string[]): BackfillClient {
  return {
    listThreadStubs: async (opts) => {
      log.push(`list:${opts.pageToken ?? 'first'}`)
      return opts.pageToken
        ? { threads: [{ id: threadFull.id }] } // page 2: no nextPageToken → done
        : { threads: [{ id: 'seen-before' }], nextPageToken: 'P2' }
    },
    getThreadFull: async (id) => {
      log.push(`get:${id}`)
      return threadFull
    },
  }
}

test('backfillStep processes one page, saves cursor, resumes, then finishes', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const log: string[] = []
  const client = twoPageClient(log)

  expect(await backfillStep(db, accountId, client, () => {})).toBe('more')
  expect(getSyncState(db, accountId).backfillCursor).toBe('P2')

  expect(await backfillStep(db, accountId, client, () => {})).toBe('done')
  expect(getSyncState(db, accountId).backfillDone).toBe(true)
  expect(getThread(db, accountId, threadFull.id)).not.toBeNull()
  expect(getMessages(db, accountId, threadFull.id).length).toBeGreaterThan(0)
  expect(log).toContain('list:P2')

  // done state short-circuits — no further API calls
  const before = log.length
  expect(await backfillStep(db, accountId, client, () => {})).toBe('done')
  expect(log.length).toBe(before)
})

test('backfillStep skips threads whose messages are already stored', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const log: string[] = []
  const client = twoPageClient(log)
  setBackfillCursor(db, accountId, 'P2')
  await backfillStep(db, accountId, client, () => {}) // stores threadFull
  db.prepare(`UPDATE sync_state SET backfill_done = 0, backfill_cursor = 'P2' WHERE account_id = ?`).run(accountId)
  const before = log.filter((l) => l.startsWith('get:')).length
  await backfillStep(db, accountId, client, () => {})
  expect(log.filter((l) => l.startsWith('get:')).length).toBe(before) // no refetch
})
```

- [ ] **Step 2: Run to verify failure** — `npm test -- backfill` FAIL.

- [ ] **Step 3: Implement `src/main/sync/backfill.ts`:**

```ts
import type { DB } from '../store/db'
import type { GmailApiThread, GmailThreadStub } from '../gmail/api-types'
import { mapThread } from '../gmail/mapping'
import { upsertMessages, upsertThread } from '../store/threads'
import { getSyncState, markBackfillDone, setBackfillCursor } from '../store/sync-state'

export const BACKFILL_QUERY = 'newer_than:90d -in:spam -in:trash'
export const BACKFILL_PAGE_SIZE = 25

export interface BackfillClient {
  listThreadStubs(opts: { q?: string; maxResults?: number; pageToken?: string }): Promise<{
    threads: GmailThreadStub[]
    nextPageToken?: string
  }>
  getThreadFull(id: string): Promise<GmailApiThread>
}

export async function backfillStep(
  db: DB,
  accountId: number,
  client: BackfillClient,
  notify: () => void,
): Promise<'done' | 'more'> {
  const state = getSyncState(db, accountId)
  if (state.backfillDone) return 'done'

  const page = await client.listThreadStubs({
    q: BACKFILL_QUERY,
    maxResults: BACKFILL_PAGE_SIZE,
    pageToken: state.backfillCursor ?? undefined,
  })

  const hasMessages = db.prepare(`SELECT COUNT(*) AS n FROM messages WHERE account_id = ? AND thread_id = ?`)
  for (const stub of page.threads) {
    if ((hasMessages.get(accountId, stub.id) as { n: number }).n > 0) continue
    const { thread, messages } = mapThread(await client.getThreadFull(stub.id))
    upsertThread(db, accountId, thread)
    upsertMessages(db, accountId, messages)
  }
  notify()

  if (page.nextPageToken) {
    setBackfillCursor(db, accountId, page.nextPageToken)
    return 'more'
  }
  markBackfillDone(db, accountId)
  return 'done'
}
```

- [ ] **Step 4: Run to verify pass** — `npm test -- backfill` PASS; full suite; typecheck.

- [ ] **Step 5: Commit** — `git commit -m "feat: add resumable 90-day backfill"`

---

### Task 6: Sync loop replaces poller; frame-navigation deny

**Files:**
- Create: `src/main/sync/loop.ts`
- Delete: `src/main/sync/poller.ts`, `tests/poller.test.ts`
- Modify: `src/main/index.ts`, `src/main/ipc.ts`, `src/shared/types.ts`, `src/renderer/src/api.ts`, `src/renderer/src/components/ThreadList.tsx`
- Test: `tests/sync-loop.test.ts` (new)

**Interfaces:**
- Consumes: `runDelta`, `backfillStep`, `listAccounts`, `NewInboxMessage`.
- Produces:
  - `interface SyncLoopClient extends DeltaClient, BackfillClient {}`
  - `syncTick(db, clientForAccount: (id: number) => SyncLoopClient, notify: (accountId: number) => void, onNewMail: (accountId: number, news: NewInboxMessage[]) => void): Promise<void>` — one delta pass over all connected accounts (exported for tests).
  - `startSyncLoop(ctx: AppContext, clientForAccount, hooks: { onNewMail }, deltaMs = 45_000, backfillGapMs = 2_000): NodeJS.Timeout` — immediate tick + interval; also pumps backfill (one page per `backfillGapMs`) until done, per account.
  - IPC `sync:status(accountId) → { backfillDone: boolean }`; `StoreChangedEvent` scope union gains `'sync'`.

- [ ] **Step 1: Write the failing test** — `tests/sync-loop.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount, setConnectionState } from '../src/main/store/accounts'
import { setHistoryId } from '../src/main/store/sync-state'
import { syncTick, type SyncLoopClient } from '../src/main/sync/loop'

function stubClient(overrides: Partial<SyncLoopClient> = {}): SyncLoopClient {
  return {
    getProfile: async () => ({ emailAddress: 'me@x.com', historyId: '1' }),
    listHistory: async () => ({ historyId: '2', history: [] }),
    listInboxThreads: async () => [],
    listThreadStubs: async () => ({ threads: [] }),
    getThreadMetadata: async () => ({ id: 't', messages: [] }),
    getThreadFull: async () => ({ id: 't', messages: [] }),
    ...overrides,
  }
}

test('syncTick runs deltas for connected accounts and skips disconnected ones', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
  setConnectionState(db, b, 'reconnect_needed')
  setHistoryId(db, a, '1')
  setHistoryId(db, b, '1')
  const hit: number[] = []
  await syncTick(db, (id) => stubClient({ listHistory: async () => (hit.push(id), { historyId: '2', history: [] }) }), () => {}, () => {})
  expect(hit).toEqual([a])
})

test('a failing account does not block the others', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
  setHistoryId(db, a, '1')
  setHistoryId(db, b, '1')
  const ok: number[] = []
  await syncTick(
    db,
    (id) =>
      stubClient({
        listHistory: async () => {
          if (id === a) throw new Error('boom')
          ok.push(id)
          return { historyId: '2', history: [] }
        },
      }),
    () => {},
    () => {},
  )
  expect(ok).toEqual([b])
})
```

- [ ] **Step 2: Run to verify failure** — `npm test -- sync-loop` FAIL.

- [ ] **Step 3: Implement `src/main/sync/loop.ts`:**

```ts
import type { DB } from '../store/db'
import type { AppContext } from '../context'
import { listAccounts } from '../store/accounts'
import { getSyncState } from '../store/sync-state'
import { runDelta, type DeltaClient, type NewInboxMessage } from './delta'
import { backfillStep, type BackfillClient } from './backfill'

export interface SyncLoopClient extends DeltaClient, BackfillClient {}

export async function syncTick(
  db: DB,
  clientForAccount: (accountId: number) => SyncLoopClient,
  notify: (accountId: number) => void,
  onNewMail: (accountId: number, news: NewInboxMessage[]) => void,
): Promise<void> {
  for (const a of listAccounts(db).filter((a) => a.connectionState === 'connected')) {
    try {
      const news = await runDelta(db, a.id, clientForAccount(a.id), () => notify(a.id))
      if (news.length > 0) onNewMail(a.id, news)
    } catch (e) {
      console.warn(`[sync] delta failed for ${a.email}:`, e)
    }
  }
}

async function pumpBackfill(
  db: DB,
  accountId: number,
  client: SyncLoopClient,
  notify: () => void,
  gapMs: number,
): Promise<void> {
  for (;;) {
    const r = await backfillStep(db, accountId, client, notify)
    if (r === 'done') return
    await new Promise((res) => setTimeout(res, gapMs))
  }
}

const backfilling = new Set<number>()

export function startSyncLoop(
  ctx: AppContext,
  clientForAccount: (accountId: number) => SyncLoopClient,
  hooks: { onNewMail: (accountId: number, news: NewInboxMessage[]) => void },
  deltaMs = 45_000,
  backfillGapMs = 2_000,
): NodeJS.Timeout {
  const tick = (): void => {
    void syncTick(ctx.db, clientForAccount, (accountId) => ctx.broadcast({ scope: 'threads', accountId }), hooks.onNewMail)
    for (const a of listAccounts(ctx.db).filter((a) => a.connectionState === 'connected')) {
      if (getSyncState(ctx.db, a.id).backfillDone || backfilling.has(a.id)) continue
      backfilling.add(a.id)
      pumpBackfill(ctx.db, a.id, clientForAccount(a.id), () => ctx.broadcast({ scope: 'threads', accountId: a.id }), backfillGapMs)
        .then(() => ctx.broadcast({ scope: 'sync', accountId: a.id }))
        .catch((e) => console.warn(`[sync] backfill paused for ${a.email}:`, e))
        .finally(() => backfilling.delete(a.id))
    }
  }
  tick()
  return setInterval(tick, deltaMs)
}
```

- [ ] **Step 4: Wire it up.**

`src/shared/types.ts` — extend the scope union:

```ts
export interface StoreChangedEvent {
  scope: 'accounts' | 'threads' | 'outbox' | 'sync'
  accountId?: number
}
```

`src/main/index.ts` — replace `startPolling(ctx, …)` with:

```ts
import { startSyncLoop } from './sync/loop'
// in app.whenReady():
startSyncLoop(ctx, (accountId) => clientFor(ctx, accountId), {
  onNewMail: () => {}, // replaced by the notifier in the Notify milestone
})
```

and in `createWindow()`, after the window-open handler, deny in-page navigation of the mail iframe (deferred v1 security fix):

```ts
  win.webContents.on('will-frame-navigate', (event) => {
    if (event.frame !== win.webContents.mainFrame) event.preventDefault()
  })
```

`src/main/ipc.ts` — add:

```ts
import { getSyncState } from './store/sync-state'
// in registerIpc():
ipcMain.handle('sync:status', (_e, accountId: number) => ({
  backfillDone: getSyncState(ctx.db, accountId).backfillDone,
}))
```

`src/renderer/src/api.ts` — add `syncStatus: (accountId: number) => invoke<{ backfillDone: boolean }>('sync:status', accountId),`

`src/renderer/src/components/ThreadList.tsx` — add prop `syncing?: boolean`; render next to the Refresh button: `{syncing && <span style={{ color: '#888', fontSize: 12 }}> syncing your last 90 days…</span>}`. In `App.tsx`, load `api.syncStatus(selectedAccountId)` in the account-switch effect and on `scope === 'sync'` events into a `backfillDone` state; pass `syncing={!backfillDone}`.

Delete `src/main/sync/poller.ts` and `tests/poller.test.ts` (`git rm`).

- [ ] **Step 5: Verify** — `npm test` all green (poller tests gone, sync-loop green); `npm run typecheck`; `npm run build`.

- [ ] **Step 6: Commit** — `git commit -m "feat: replace polling with history sync loop and backfill pump"`

---

### Task 7: Desktop notifications (Milestone: Notify)

**Files:**
- Create: `src/main/notify.ts`
- Modify: `src/main/store/accounts.ts`, `src/shared/types.ts`, `src/main/index.ts`, `src/main/ipc.ts`, `src/preload/index.ts`, `src/renderer/src/api.ts`, `src/renderer/src/App.tsx`, `src/renderer/src/components/AccountSwitcher.tsx`
- Test: `tests/notify.test.ts` (new)

**Interfaces:**
- Consumes: `NewInboxMessage` (Task 4), `startSyncLoop` hooks (Task 6).
- Produces:
  - `AccountRow` gains `notificationsMuted: boolean`; store fn `setNotificationsMuted(db, accountId, muted: boolean): void`; `listAccounts` returns the flag.
  - `selectNotifications(account: AccountRow, news: NewInboxMessage[], recentlyNotified: Set<string>): NewInboxMessage[]` — pure filter (muted, self-sent, thread-dedup); exported from `notify.ts` for tests.
  - `createNotifier(getWindow: () => BrowserWindow | undefined): (account: AccountRow, news: NewInboxMessage[]) => void` — shows Electron `Notification`s; click focuses the window and sends `open-thread` `{ accountId, threadId }` on its webContents.
  - Preload gains `onOpenThread(cb: (p: { accountId: number; threadId: string }) => void): () => void`.
  - IPC `accounts:setMuted(accountId, muted)`.

- [ ] **Step 1: Write the failing tests** — `tests/notify.test.ts`:

```ts
import { expect, test } from 'vitest'
import { selectNotifications } from '../src/main/notify'
import type { AccountRow } from '../src/shared/types'

const account: AccountRow = { id: 1, email: 'me@x.com', connectionState: 'connected', notificationsMuted: false }
const mail = (over: object) => ({
  threadId: 't1', messageId: 'm1', from: 'Bob <bob@y.com>', subject: 'Hi', snippet: 'hello', ...over,
})

test('passes fresh mail from others', () => {
  expect(selectNotifications(account, [mail({})], new Set())).toHaveLength(1)
})

test('drops self-sent, muted, and already-notified threads', () => {
  expect(selectNotifications(account, [mail({ from: 'Me <me@x.com>' })], new Set())).toHaveLength(0)
  expect(selectNotifications({ ...account, notificationsMuted: true }, [mail({})], new Set())).toHaveLength(0)
  const seen = new Set<string>()
  expect(selectNotifications(account, [mail({})], seen)).toHaveLength(1)
  expect(selectNotifications(account, [mail({ messageId: 'm2' })], seen)).toHaveLength(0) // same thread
})
```

- [ ] **Step 2: Run to verify failure** — `npm test -- notify` FAIL.

- [ ] **Step 3: Implement.**

`src/shared/types.ts`:

```ts
export interface AccountRow {
  id: number
  email: string
  connectionState: 'connected' | 'reconnect_needed'
  notificationsMuted: boolean
}
```

`src/main/store/accounts.ts` — include the column in the row mapping used by `upsertAccount`/`listAccounts`/`getAccountByEmail` (`notifications_muted` → `notificationsMuted: r.notifications_muted === 1`) and add:

```ts
export function setNotificationsMuted(db: DB, accountId: number, muted: boolean): void {
  db.prepare(`UPDATE accounts SET notifications_muted = ? WHERE id = ?`).run(muted ? 1 : 0, accountId)
}
```

`src/main/notify.ts`:

```ts
import { BrowserWindow, Notification } from 'electron'
import type { AccountRow } from '../shared/types'
import type { NewInboxMessage } from './sync/delta'
import { emailOf } from '../shared/address'

export function selectNotifications(
  account: AccountRow,
  news: NewInboxMessage[],
  recentlyNotified: Set<string>,
): NewInboxMessage[] {
  if (account.notificationsMuted) return []
  const out: NewInboxMessage[] = []
  for (const n of news) {
    if (emailOf(n.from) === account.email.toLowerCase()) continue
    const key = `${account.id}:${n.threadId}`
    if (recentlyNotified.has(key)) continue
    recentlyNotified.add(key)
    setTimeout(() => recentlyNotified.delete(key), 60_000)
    out.push(n)
  }
  return out
}

export function createNotifier(
  getWindow: () => BrowserWindow | undefined = () => BrowserWindow.getAllWindows()[0],
): (account: AccountRow, news: NewInboxMessage[]) => void {
  const recent = new Set<string>()
  return (account, news) => {
    for (const n of selectNotifications(account, news, recent)) {
      const notification = new Notification({
        title: `${n.from} — ${account.email}`,
        body: `${n.subject}\n${n.snippet}`,
      })
      notification.on('click', () => {
        const win = getWindow()
        if (!win) return
        win.show()
        win.focus()
        win.webContents.send('open-thread', { accountId: account.id, threadId: n.threadId })
      })
      notification.show()
    }
  }
}
```

(If `emailOf` is not exported from `src/shared/address.ts`, export it — it exists; `reply.ts` imports it.)

`src/main/index.ts` — wire the hook:

```ts
import { createNotifier } from './notify'
import { listAccounts } from './store/accounts'
// in app.whenReady():
const notifier = createNotifier()
startSyncLoop(ctx, (accountId) => clientFor(ctx, accountId), {
  onNewMail: (accountId, news) => {
    const account = listAccounts(ctx.db).find((a) => a.id === accountId)
    if (account) notifier(account, news)
  },
})
```

`src/main/ipc.ts`:

```ts
import { setNotificationsMuted } from './store/accounts'
ipcMain.handle('accounts:setMuted', (_e, accountId: number, muted: boolean) => {
  setNotificationsMuted(ctx.db, accountId, muted)
  ctx.broadcast({ scope: 'accounts' })
})
```

`src/preload/index.ts` — add beside `onStoreChanged`:

```ts
  onOpenThread: (cb: (p: { accountId: number; threadId: string }) => void): (() => void) => {
    const listener = (_: unknown, p: { accountId: number; threadId: string }) => cb(p)
    ipcRenderer.on('open-thread', listener)
    return () => {
      ipcRenderer.removeListener('open-thread', listener)
    }
  },
```

`src/renderer/src/api.ts` — add `setMuted: (accountId: number, muted: boolean) => invoke<void>('accounts:setMuted', accountId, muted),` and export `onOpenThread` mirroring `onStoreChanged` (extend the `Window` declaration).

`src/renderer/src/App.tsx` — in the mount effect, also subscribe:

```ts
    const offOpen = onOpenThread(({ accountId, threadId }) => {
      setSelectedAccountId(accountId)
      // open after the account's threads load; openThread guards account itself
      setTimeout(() => openThreadById(accountId, threadId), 300)
    })
```

(Refactor `openThread` to `openThreadById(accountId, threadId)` taking the account explicitly; the click path passes `selectedAccountId`.) Return both unsubscribes from the effect.

`AccountSwitcher.tsx` — add `onToggleMute: (a: AccountRow) => void` prop; next to the selected account render `<button title="notifications" onClick={() => onToggleMute(a)}>{a.notificationsMuted ? '🔕' : '🔔'}</button>`. Wire in App: `onToggleMute={(a) => void api.setMuted(a.id, !a.notificationsMuted)}`.

- [ ] **Step 4: Verify** — `npm test` green; `npm run typecheck`; `npm run build`.

- [ ] **Step 5: Commit** — `git commit -m "feat: add inbox desktop notifications with per-account mute"`

---

### Task 8: Search query parser (Milestone: Search)

**Files:**
- Create: `src/shared/search.ts`
- Test: `tests/search-parser.test.ts` (new)

**Interfaces:**
- Produces:
  - `interface ParsedQuery { text: string[]; from?: string; to?: string; subject?: string; label?: string; unread?: boolean; starred?: boolean; hasAttachment?: boolean; after?: number; before?: number }` (dates = epoch **ms**)
  - `parseQuery(q: string): ParsedQuery`
  - `hasLocalTerms(pq: ParsedQuery): boolean` — true if anything at all was parsed.

- [ ] **Step 1: Write the failing tests** — `tests/search-parser.test.ts`:

```ts
import { expect, test } from 'vitest'
import { parseQuery } from '../src/shared/search'

test('plain words become text terms', () => {
  expect(parseQuery('quarterly numbers')).toEqual({ text: ['quarterly', 'numbers'] })
})

test('operators are extracted; quoted values keep spaces', () => {
  const pq = parseQuery('from:bob@x.com subject:"q3 report" is:unread is:starred has:attachment label:Clients rest')
  expect(pq.from).toBe('bob@x.com')
  expect(pq.subject).toBe('q3 report')
  expect(pq.unread).toBe(true)
  expect(pq.starred).toBe(true)
  expect(pq.hasAttachment).toBe(true)
  expect(pq.label).toBe('Clients')
  expect(pq.text).toEqual(['rest'])
})

test('before/after parse yyyy/mm/dd to epoch ms', () => {
  const pq = parseQuery('after:2026/01/15 before:2026/02/01')
  expect(pq.after).toBe(Date.UTC(2026, 0, 15))
  expect(pq.before).toBe(Date.UTC(2026, 1, 1))
})

test('unknown operators and malformed dates fall through as text', () => {
  expect(parseQuery('weird:thing after:soon').text).toEqual(['weird:thing', 'after:soon'])
})
```

- [ ] **Step 2: Run to verify failure** — `npm test -- search-parser` FAIL.

- [ ] **Step 3: Implement `src/shared/search.ts`:**

```ts
export interface ParsedQuery {
  text: string[]
  from?: string
  to?: string
  subject?: string
  label?: string
  unread?: boolean
  starred?: boolean
  hasAttachment?: boolean
  after?: number
  before?: number
}

const DATE = /^(\d{4})\/(\d{1,2})\/(\d{1,2})$/

function parseDate(v: string): number | null {
  const m = DATE.exec(v)
  return m ? Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : null
}

// Tokenize on spaces, but keep op:"quoted value" together.
function tokens(q: string): string[] {
  return q.match(/(?:[^\s"]+"[^"]*"|"[^"]*"|[^\s"]+)+/g) ?? []
}

function unquote(v: string): string {
  return v.startsWith('"') && v.endsWith('"') ? v.slice(1, -1) : v
}

export function parseQuery(q: string): ParsedQuery {
  const pq: ParsedQuery = { text: [] }
  for (const tok of tokens(q.trim())) {
    const i = tok.indexOf(':')
    const op = i > 0 ? tok.slice(0, i).toLowerCase() : ''
    const value = i > 0 ? unquote(tok.slice(i + 1)) : ''
    switch (op) {
      case 'from': pq.from = value; break
      case 'to': pq.to = value; break
      case 'subject': pq.subject = value; break
      case 'label': pq.label = value; break
      case 'is':
        if (value === 'unread') pq.unread = true
        else if (value === 'starred') pq.starred = true
        else pq.text.push(tok)
        break
      case 'has':
        if (value === 'attachment') pq.hasAttachment = true
        else pq.text.push(tok)
        break
      case 'after': {
        const d = parseDate(value)
        if (d !== null) pq.after = d
        else pq.text.push(tok)
        break
      }
      case 'before': {
        const d = parseDate(value)
        if (d !== null) pq.before = d
        else pq.text.push(tok)
        break
      }
      default:
        pq.text.push(unquote(tok))
    }
  }
  return pq
}

export function hasLocalTerms(pq: ParsedQuery): boolean {
  return (
    pq.text.length > 0 || !!pq.from || !!pq.to || !!pq.subject || !!pq.label ||
    pq.unread !== undefined || pq.starred !== undefined || pq.hasAttachment !== undefined ||
    pq.after !== undefined || pq.before !== undefined
  )
}
```

- [ ] **Step 4: Verify pass** — `npm test -- search-parser` PASS.

- [ ] **Step 5: Commit** — `git commit -m "feat: add gmail-style search query parser"`

---

### Task 9: Local FTS search

**Files:**
- Create: `src/main/store/search.ts`
- Modify: `src/main/ipc.ts`, `src/renderer/src/api.ts`
- Test: `tests/search-store.test.ts` (new)

**Interfaces:**
- Consumes: `ParsedQuery` (Task 8), `messages_fts` (Task 1), `ThreadRow`.
- Produces:
  - `searchThreads(db, accountId, pq: ParsedQuery, limit = 50): ThreadRow[]` — FTS + filters, newest first.
  - IPC `search:local(accountId, query: string) → ThreadRow[]` (parses internally); renderer `api.searchLocal(accountId, query)`.

- [ ] **Step 1: Write the failing tests** — `tests/search-store.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { upsertMessages, upsertThread } from '../src/main/store/threads'
import { searchThreads } from '../src/main/store/search'
import { parseQuery } from '../src/shared/search'
import type { DB } from '../src/main/store/db'

function seed(db: DB, accountId: number) {
  upsertThread(db, accountId, {
    id: 't1', snippet: 'about the budget', subject: 'Budget Q3', participants: 'Bob',
    lastMessageAt: 2000, unread: true, labelIds: ['INBOX', 'Label_7'],
  })
  upsertMessages(db, accountId, [{
    id: 'm1', threadId: 't1', from: 'Bob <bob@x.com>', to: 'me@x.com', cc: '', subject: 'Budget Q3',
    date: 2000, messageIdHeader: '', referencesHeader: '', bodyHtml: null,
    bodyText: 'the budget spreadsheet is attached', attachments: [{ filename: 'b.xlsx', mimeType: 'x', sizeBytes: 1, attachmentId: 'a1' }],
  }])
  upsertThread(db, accountId, {
    id: 't2', snippet: 'lunch?', subject: 'Lunch', participants: 'Ann',
    lastMessageAt: 3000, unread: false, labelIds: ['INBOX'],
  })
  upsertMessages(db, accountId, [{
    id: 'm2', threadId: 't2', from: 'Ann <ann@x.com>', to: 'me@x.com', cc: '', subject: 'Lunch',
    date: 3000, messageIdHeader: '', referencesHeader: '', bodyHtml: null, bodyText: 'lunch tomorrow?', attachments: [],
  }])
}

test('body text matches, newest first, scoped to account', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const other = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
  seed(db, a)
  expect(searchThreads(db, a, parseQuery('budget')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, other, parseQuery('budget'))).toEqual([])
})

test('from:, is:unread, has:attachment, label:, and date filters compose', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  seed(db, a)
  expect(searchThreads(db, a, parseQuery('from:bob@x.com')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('is:unread')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('has:attachment')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('label:Label_7')).map((t) => t.id)).toEqual(['t1'])
  expect(searchThreads(db, a, parseQuery('before:1970/01/01'))).toEqual([]) // epoch-ms boundary
  expect(searchThreads(db, a, parseQuery('lunch budget'))).toEqual([]) // AND semantics
})
```

- [ ] **Step 2: Run to verify failure** — `npm test -- search-store` FAIL.

- [ ] **Step 3: Implement `src/main/store/search.ts`:**

```ts
import type { DB } from './db'
import type { ThreadRow } from '../../shared/types'
import type { ParsedQuery } from '../../shared/search'
import { getThread } from './threads'

function ftsExpr(pq: ParsedQuery): string {
  const parts: string[] = []
  const quote = (v: string) => `"${v.replace(/"/g, '')}"`
  for (const t of pq.text) parts.push(quote(t))
  if (pq.from) parts.push(`from_addr:${quote(pq.from)}`)
  if (pq.to) parts.push(`to_addrs:${quote(pq.to)}`)
  if (pq.subject) parts.push(`subject:${quote(pq.subject)}`)
  return parts.join(' ')
}

export function searchThreads(db: DB, accountId: number, pq: ParsedQuery, limit = 50): ThreadRow[] {
  const fts = ftsExpr(pq)
  const needMessages = fts.length > 0 || pq.hasAttachment
  const where: string[] = ['t.account_id = @accountId']
  const params: Record<string, unknown> = { accountId, limit }

  if (fts) {
    where.push('f.messages_fts MATCH @fts')
    params['fts'] = fts
  }
  if (pq.hasAttachment) where.push(`json_array_length(m.attachments) > 0`)
  if (pq.unread) where.push('t.unread = 1')
  if (pq.starred) where.push(`EXISTS (SELECT 1 FROM json_each(t.label_ids) WHERE json_each.value = 'STARRED')`)
  if (pq.label) {
    where.push(`EXISTS (SELECT 1 FROM json_each(t.label_ids) WHERE json_each.value = @label)`)
    params['label'] = pq.label
  }
  if (pq.after !== undefined) {
    where.push('t.last_message_at >= @after')
    params['after'] = pq.after
  }
  if (pq.before !== undefined) {
    where.push('t.last_message_at < @before')
    params['before'] = pq.before
  }

  const source = needMessages
    ? `${fts ? 'messages_fts f JOIN messages m ON m.rowid = f.rowid' : 'messages m'}
       JOIN threads t ON t.account_id = m.account_id AND t.id = m.thread_id`
    : 'threads t'
  const rows = db
    .prepare(
      `SELECT DISTINCT t.id FROM ${source} WHERE ${where.join(' AND ')}
       ORDER BY t.last_message_at DESC LIMIT @limit`,
    )
    .all(params) as { id: string }[]
  return rows.map((r) => getThread(db, accountId, r.id)!).filter(Boolean)
}
```

- [ ] **Step 4: Wire IPC** — `src/main/ipc.ts`:

```ts
import { searchThreads } from './store/search'
import { parseQuery } from '../shared/search'
ipcMain.handle('search:local', (_e, accountId: number, query: string) =>
  searchThreads(ctx.db, accountId, parseQuery(query)),
)
```

`src/renderer/src/api.ts`: `searchLocal: (accountId: number, query: string) => invoke<ThreadRow[]>('search:local', accountId, query),`

- [ ] **Step 5: Verify pass** — `npm test -- search-store` PASS; typecheck.

- [ ] **Step 6: Commit** — `git commit -m "feat: add local full-text thread search"`

---

### Task 10: Remote search hydration

**Files:**
- Create: `src/main/sync/search-remote.ts`
- Modify: `src/main/ipc.ts`, `src/renderer/src/api.ts`
- Test: `tests/search-remote.test.ts` (new)

**Interfaces:**
- Consumes: `listThreadStubs`, `getThreadMetadata` (client); `mapThread`, `upsertThread`, `getThread`.
- Produces:
  - `interface RemoteSearchClient { listThreadStubs(opts: { q?: string; maxResults?: number }): Promise<{ threads: GmailThreadStub[]; nextPageToken?: string }>; getThreadMetadata(id: string): Promise<GmailApiThread> }`
  - `remoteSearch(db, accountId, rawQuery: string, client: RemoteSearchClient, notify: () => void): Promise<ThreadRow[]>` — one page (25), hydrates into the store, returns the hydrated rows in Gmail's ranking order.
  - IPC `search:remote(accountId, query) → ThreadRow[]`; renderer `api.searchRemote`.

- [ ] **Step 1: Write the failing test** — `tests/search-remote.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread } from '../src/main/store/threads'
import { remoteSearch, type RemoteSearchClient } from '../src/main/sync/search-remote'
import { threadMetadata } from './fixtures/thread-metadata'

test('remoteSearch passes the raw query through, hydrates, and returns rows', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  let seenQ = ''
  const client: RemoteSearchClient = {
    listThreadStubs: async (opts) => {
      seenQ = opts.q ?? ''
      return { threads: [{ id: threadMetadata.id }] }
    },
    getThreadMetadata: async () => threadMetadata,
  }
  let notified = 0
  const rows = await remoteSearch(db, accountId, 'from:bob older_than:1y', client, () => notified++)
  expect(seenQ).toBe('from:bob older_than:1y')
  expect(rows.map((r) => r.id)).toEqual([threadMetadata.id])
  expect(getThread(db, accountId, threadMetadata.id)).not.toBeNull()
  expect(notified).toBe(1)
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement `src/main/sync/search-remote.ts`:**

```ts
import type { DB } from '../store/db'
import type { GmailApiThread, GmailThreadStub } from '../gmail/api-types'
import type { ThreadRow } from '../../shared/types'
import { mapThread } from '../gmail/mapping'
import { getThread, upsertThread } from '../store/threads'

export interface RemoteSearchClient {
  listThreadStubs(opts: { q?: string; maxResults?: number }): Promise<{
    threads: GmailThreadStub[]
    nextPageToken?: string
  }>
  getThreadMetadata(id: string): Promise<GmailApiThread>
}

export async function remoteSearch(
  db: DB,
  accountId: number,
  rawQuery: string,
  client: RemoteSearchClient,
  notify: () => void,
): Promise<ThreadRow[]> {
  const page = await client.listThreadStubs({ q: rawQuery, maxResults: 25 })
  const out: ThreadRow[] = []
  for (const stub of page.threads) {
    const { thread } = mapThread(await client.getThreadMetadata(stub.id))
    upsertThread(db, accountId, thread)
    const row = getThread(db, accountId, thread.id)
    if (row) out.push(row)
  }
  if (page.threads.length > 0) notify()
  return out
}
```

- [ ] **Step 4: Wire IPC** — `src/main/ipc.ts`:

```ts
import { remoteSearch } from './sync/search-remote'
ipcMain.handle('search:remote', (_e, accountId: number, query: string) =>
  remoteSearch(ctx.db, accountId, query, clientFor(ctx, accountId), () =>
    ctx.broadcast({ scope: 'threads', accountId }),
  ),
)
```

`api.ts`: `searchRemote: (accountId: number, query: string) => invoke<ThreadRow[]>('search:remote', accountId, query),`

- [ ] **Step 5: Verify pass** — tests + typecheck. **Step 6: Commit** — `git commit -m "feat: hydrate remote gmail search results into the store"`

---

### Task 11: Search UI

**Files:**
- Create: `src/renderer/src/components/SearchBar.tsx`
- Modify: `src/renderer/src/App.tsx`, `src/renderer/src/components/ThreadList.tsx`

**Interfaces:**
- Consumes: `api.searchLocal`, `api.searchRemote`.
- Produces: App-level view state `type View = { kind: 'inbox' } | { kind: 'search'; query: string }` (extended with labels/drafts/snoozed in later tasks). `SearchBar` props: `{ onSearch: (query: string) => void; onSubmit: (query: string) => void; onClear: () => void }`.

- [ ] **Step 1: Implement `SearchBar.tsx`:**

```tsx
import { useRef, useState } from 'react'

export function SearchBar({
  onSearch,
  onSubmit,
  onClear,
}: {
  onSearch: (query: string) => void
  onSubmit: (query: string) => void
  onClear: () => void
}) {
  const [value, setValue] = useState('')
  const timer = useRef<ReturnType<typeof setTimeout>>()

  const change = (v: string): void => {
    setValue(v)
    clearTimeout(timer.current)
    if (!v.trim()) {
      onClear()
      return
    }
    timer.current = setTimeout(() => onSearch(v), 200)
  }

  return (
    <input
      style={{ flex: 1, maxWidth: 420, padding: 6, borderRadius: 6, border: '1px solid #ccc' }}
      placeholder="Search mail  (from: to: subject: label: is:unread is:starred has:attachment before: after:)"
      value={value}
      onChange={(e) => change(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && value.trim()) onSubmit(value)
        if (e.key === 'Escape') {
          setValue('')
          onClear()
        }
      }}
    />
  )
}
```

- [ ] **Step 2: Wire into `App.tsx`.** Add state:

```ts
type View = { kind: 'inbox' } | { kind: 'search'; query: string }
const [view, setView] = useState<View>({ kind: 'inbox' })
const [remoteBusy, setRemoteBusy] = useState(false)
```

Handlers:

```ts
const searchLocal = (query: string) => {
  if (selectedAccountId === null) return
  setView({ kind: 'search', query })
  void api.searchLocal(selectedAccountId, query).then(setThreads)
}
const searchSubmit = (query: string) => {
  if (selectedAccountId === null) return
  const accountId = selectedAccountId
  setView({ kind: 'search', query })
  setRemoteBusy(true)
  void Promise.all([api.searchLocal(accountId, query), api.searchRemote(accountId, query)])
    .then(([local, remote]) => {
      if (accountId !== selectedAccountIdRef.current) return
      const seen = new Set(local.map((t) => t.id))
      setThreads([...local, ...remote.filter((t) => !seen.has(t.id))])
    })
    .catch((e) => console.error('remote search failed', e))
    .finally(() => setRemoteBusy(false))
}
const clearSearch = () => {
  setView({ kind: 'inbox' })
  if (selectedAccountId !== null) reloadThreads(selectedAccountId)
}
```

Render `<SearchBar onSearch={searchLocal} onSubmit={searchSubmit} onClear={clearSearch} />` inside the top bar (place it in `AccountSwitcher`'s row by rendering it between the account buttons and Compose — pass as a child or render a wrapper flex row in App around both). Guard the store-changed thread reload: only `reloadThreads` on `scope === 'threads'` when `view.kind === 'inbox'` (search results must not be clobbered by sync events; re-running the local search is fine too — simplest is: if searching, re-run `api.searchLocal(cur, view.query)`).

In `ThreadList`, when `view.kind === 'search'`, show a header line instead of the Refresh button: pass optional prop `headerNote?: string` and set `headerNote={remoteBusy ? 'Searching Gmail…' : !backfillDone ? 'still indexing recent mail — results may be incomplete' : undefined}`.

Account-switch effect: when `selectedAccountId` changes, reset `setView({ kind: 'inbox' })`.

- [ ] **Step 3: Verify** — `npm run typecheck` and `npm run build` clean; `npm test` untouched-green.

- [ ] **Step 4: Commit** — `git commit -m "feat: add hybrid search bar with local and remote results"`

---

### Task 12: Labels store + label sync + per-label thread queries (Milestone: Organize)

**Files:**
- Create: `src/main/store/labels.ts`, `src/main/sync/labels.ts`
- Modify: `src/main/store/threads.ts`, `src/main/sync/loop.ts`, `src/main/sync/inbox.ts`, `src/main/ipc.ts`, `src/shared/types.ts`, `src/renderer/src/api.ts`
- Test: `tests/labels-store.test.ts` (new)

**Interfaces:**
- Consumes: `GmailApiLabel`, `listLabels` (client, Task 3).
- Produces:
  - `interface LabelRow { id: string; name: string; type: 'system' | 'user'; color: string | null; unread: number }` (in `src/shared/types.ts`; `color` = background hex)
  - `replaceLabels(db, accountId, labels: GmailApiLabel[]): void` — upsert + delete missing.
  - `listLabelRows(db, accountId): LabelRow[]` — user labels sorted by name; system labels in fixed order; unread = unread thread count carrying that label.
  - `syncLabels(db, accountId, client: { listLabels(): Promise<GmailApiLabel[]> }, notify: () => void): Promise<void>`
  - `listThreadsByLabel(db, accountId, labelId: string, limit = 50): ThreadRow[]` — `'ALL'` = every thread except SPAM/TRASH; v1 `listThreads(db, accountId)` now delegates to `listThreadsByLabel(db, accountId, 'INBOX')`.
  - `refreshLabelView(db, accountId, labelId, client: ThreadFetcher & { listThreadStubs }, notify): Promise<void>` in `sync/inbox.ts` — fetch-on-demand for Spam/Trash/any label (upsert-only, no reconciliation).
  - `StoreChangedEvent` scope union gains `'labels'`.
  - IPC: `labels:list(accountId) → LabelRow[]`, `threads:listByLabel(accountId, labelId) → ThreadRow[]`, `label:refresh(accountId, labelId) → void`.

- [ ] **Step 1: Write the failing tests** — `tests/labels-store.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { upsertThread, listThreadsByLabel } from '../src/main/store/threads'
import { listLabelRows, replaceLabels } from '../src/main/store/labels'

test('replaceLabels upserts, updates, and removes labels', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  replaceLabels(db, a, [
    { id: 'Label_1', name: 'Clients', type: 'user', color: { backgroundColor: '#fb4c2f', textColor: '#ffffff' } },
    { id: 'Label_2', name: 'Old', type: 'user' },
  ])
  replaceLabels(db, a, [{ id: 'Label_1', name: 'Clients/Acme', type: 'user' }])
  const rows = listLabelRows(db, a)
  expect(rows.map((l) => l.id)).toEqual(['Label_1'])
  expect(rows[0].name).toBe('Clients/Acme')
  expect(rows[0].color).toBeNull()
})

test('unread counts and per-label thread listing', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  replaceLabels(db, a, [{ id: 'Label_1', name: 'Clients', type: 'user' }])
  upsertThread(db, a, { id: 't1', snippet: '', subject: 's', participants: '', lastMessageAt: 1, unread: true, labelIds: ['INBOX', 'Label_1'] })
  upsertThread(db, a, { id: 't2', snippet: '', subject: 's', participants: '', lastMessageAt: 2, unread: false, labelIds: ['TRASH'] })
  expect(listLabelRows(db, a).find((l) => l.id === 'Label_1')?.unread).toBe(1)
  expect(listThreadsByLabel(db, a, 'Label_1').map((t) => t.id)).toEqual(['t1'])
  expect(listThreadsByLabel(db, a, 'ALL').map((t) => t.id)).toEqual(['t1']) // TRASH excluded
  expect(listThreadsByLabel(db, a, 'TRASH').map((t) => t.id)).toEqual(['t2'])
})
```

- [ ] **Step 2: Run to verify failure** — FAIL (modules missing).

- [ ] **Step 3: Implement.**

`src/shared/types.ts`:

```ts
export interface LabelRow {
  id: string
  name: string
  type: 'system' | 'user'
  color: string | null
  unread: number
}
```

and extend the scope union to `'accounts' | 'threads' | 'outbox' | 'sync' | 'labels'`.

`src/main/store/labels.ts`:

```ts
import type { DB } from './db'
import type { GmailApiLabel } from '../gmail/api-types'
import type { LabelRow } from '../../shared/types'

export function replaceLabels(db: DB, accountId: number, labels: GmailApiLabel[]): void {
  const upsert = db.prepare(
    `INSERT INTO labels (account_id, id, name, type, color) VALUES (?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET name = excluded.name, type = excluded.type, color = excluded.color`,
  )
  db.transaction(() => {
    for (const l of labels) upsert.run(accountId, l.id, l.name, l.type, l.color?.backgroundColor ?? null)
    const keep = JSON.stringify(labels.map((l) => l.id))
    db.prepare(
      `DELETE FROM labels WHERE account_id = ? AND id NOT IN (SELECT value FROM json_each(?))`,
    ).run(accountId, keep)
  })()
}

export function listLabelRows(db: DB, accountId: number): LabelRow[] {
  const rows = db
    .prepare(`SELECT id, name, type, color FROM labels WHERE account_id = ? ORDER BY type DESC, name`)
    .all(accountId) as { id: string; name: string; type: string; color: string | null }[]
  const unreadStmt = db.prepare(
    `SELECT COUNT(*) AS n FROM threads
     WHERE account_id = ? AND unread = 1
       AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = ?)`,
  )
  return rows.map((r) => ({
    id: r.id,
    name: r.name,
    type: r.type === 'system' ? 'system' : 'user',
    color: r.color,
    unread: (unreadStmt.get(accountId, r.id) as { n: number }).n,
  }))
}
```

`src/main/sync/labels.ts`:

```ts
import type { DB } from '../store/db'
import type { GmailApiLabel } from '../gmail/api-types'
import { replaceLabels } from '../store/labels'

export async function syncLabels(
  db: DB,
  accountId: number,
  client: { listLabels(): Promise<GmailApiLabel[]> },
  notify: () => void,
): Promise<void> {
  replaceLabels(db, accountId, await client.listLabels())
  notify()
}
```

`src/main/store/threads.ts` — replace `listThreads` with:

```ts
export function listThreadsByLabel(db: DB, accountId: number, labelId: string, limit = 50): ThreadRow[] {
  const all = labelId === 'ALL'
  const labelFilter = all
    ? `NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value IN ('SPAM','TRASH'))`
    : `EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = @labelId)`
  const params: Record<string, unknown> = all ? { accountId, limit } : { accountId, limit, labelId }
  const rows = db
    .prepare(
      `SELECT ${THREAD_COLS} FROM threads
       WHERE account_id = @accountId AND ${labelFilter}
       ORDER BY last_message_at DESC LIMIT @limit`,
    )
    .all(params) as RawThread[]
  return rows.map(toThread)
}

export function listThreads(db: DB, accountId: number, limit = 50): ThreadRow[] {
  return listThreadsByLabel(db, accountId, 'INBOX', limit)
}
```

(better-sqlite3 rejects unused named parameters, so `labelId` is only included when the SQL references it.)

`src/main/sync/inbox.ts` — add:

```ts
export interface LabelFetcher extends ThreadFetcher {
  listThreadStubs(opts: { labelIds?: string[]; maxResults?: number }): Promise<{ threads: GmailThreadStub[] }>
}

export async function refreshLabelView(
  db: DB,
  accountId: number,
  labelId: string,
  client: LabelFetcher,
  notify: () => void,
): Promise<void> {
  const { threads } = await client.listThreadStubs({ labelIds: [labelId], maxResults: 50 })
  for (const stub of threads) {
    const { thread } = mapThread(await client.getThreadMetadata(stub.id))
    upsertThread(db, accountId, thread)
  }
  notify()
}
```

`src/main/sync/loop.ts` — in `syncTick`'s per-account try block, after `runDelta`, add `await syncLabels(db, a.id, clientForAccount(a.id), () => notifyLabels(a.id))`; extend `syncTick`'s signature with `notifyLabels: (accountId: number) => void` and pass `(accountId) => ctx.broadcast({ scope: 'labels', accountId })` from `startSyncLoop`. Update `tests/sync-loop.test.ts` stubs with `listLabels: async () => []` and the extra arg.

`src/main/ipc.ts`:

```ts
import { listLabelRows } from './store/labels'
import { listThreadsByLabel } from './store/threads'
import { refreshLabelView } from './sync/inbox'
ipcMain.handle('labels:list', (_e, accountId: number) => listLabelRows(ctx.db, accountId))
ipcMain.handle('threads:listByLabel', (_e, accountId: number, labelId: string) =>
  listThreadsByLabel(ctx.db, accountId, labelId),
)
ipcMain.handle('label:refresh', (_e, accountId: number, labelId: string) =>
  refreshLabelView(ctx.db, accountId, labelId, clientFor(ctx, accountId), () =>
    ctx.broadcast({ scope: 'threads', accountId }),
  ),
)
```

`api.ts`: add `listLabels`, `listThreadsByLabel`, `refreshLabel` mirroring the channels above (`LabelRow[]`, `ThreadRow[]`, `void`).

- [ ] **Step 4: Verify** — `npm test` green (including updated sync-loop test); typecheck.

- [ ] **Step 5: Commit** — `git commit -m "feat: sync labels and add per-label thread queries"`

---

### Task 13: Sidebar UI

**Files:**
- Create: `src/renderer/src/components/Sidebar.tsx`
- Modify: `src/renderer/src/App.tsx`

**Interfaces:**
- Consumes: `LabelRow`, `api.listLabels` / `listThreadsByLabel` / `refreshLabel`.
- Produces: `View` union extended: `{ kind: 'inbox' } | { kind: 'label'; labelId: string; labelName: string } | { kind: 'search'; query: string } | { kind: 'drafts' } | { kind: 'snoozed' }` (drafts/snoozed render empty lists until Tasks 18/20). `Sidebar` props: `{ labels: LabelRow[]; view: View; inboxUnread: number; onSelect: (v: View) => void; onManageLabels: () => void; onDropThread?: (labelId: string, threadId: string) => void }` (`onManageLabels` no-op until Task 14; `onDropThread` unused until Task 15).

- [ ] **Step 1: Implement `Sidebar.tsx`:**

```tsx
import type { LabelRow } from '../../../shared/types'
import type { View } from '../App'

const SYSTEM_VIEWS: { key: string; labelId: string; title: string }[] = [
  { key: 'inbox', labelId: 'INBOX', title: 'Inbox' },
  { key: 'starred', labelId: 'STARRED', title: 'Starred' },
  { key: 'snoozed', labelId: '', title: 'Snoozed' },
  { key: 'sent', labelId: 'SENT', title: 'Sent' },
  { key: 'drafts', labelId: '', title: 'Drafts' },
  { key: 'spam', labelId: 'SPAM', title: 'Spam' },
  { key: 'trash', labelId: 'TRASH', title: 'Trash' },
  { key: 'all', labelId: 'ALL', title: 'All Mail' },
]

function viewFor(key: string, labelId: string, title: string): View {
  if (key === 'inbox') return { kind: 'inbox' }
  if (key === 'drafts') return { kind: 'drafts' }
  if (key === 'snoozed') return { kind: 'snoozed' }
  return { kind: 'label', labelId, labelName: title }
}

function isActive(view: View, v: View): boolean {
  if (view.kind !== v.kind) return false
  return view.kind !== 'label' || (v.kind === 'label' && view.labelId === v.labelId)
}

export function Sidebar({
  labels,
  view,
  inboxUnread,
  onSelect,
  onManageLabels,
  onDropThread,
}: {
  labels: LabelRow[]
  view: View
  inboxUnread: number
  onSelect: (v: View) => void
  onManageLabels: () => void
  onDropThread?: (labelId: string, threadId: string) => void
}) {
  const users = labels.filter((l) => l.type === 'user').sort((a, b) => a.name.localeCompare(b.name))

  const dropProps = (labelId: string) =>
    onDropThread && labelId
      ? {
          onDragOver: (e: React.DragEvent) => e.preventDefault(),
          onDrop: (e: React.DragEvent) => {
            const data = e.dataTransfer.getData('application/x-gmail-thread')
            if (data) onDropThread(labelId, (JSON.parse(data) as { threadId: string }).threadId)
          },
        }
      : {}

  const item = (key: string, labelId: string, title: string, unread: number, color?: string | null, depth = 0) => {
    const v = viewFor(key, labelId, title)
    return (
      <div
        key={key + labelId}
        onClick={() => onSelect(v)}
        {...dropProps(labelId)}
        style={{
          padding: '6px 12px',
          paddingLeft: 12 + depth * 14,
          cursor: 'pointer',
          borderRadius: '0 16px 16px 0',
          background: isActive(view, v) ? '#e8f0fe' : undefined,
          fontWeight: unread > 0 ? 'bold' : 'normal',
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          gap: 6,
        }}
      >
        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {color && <span style={{ color, marginRight: 6 }}>●</span>}
          {title}
        </span>
        {unread > 0 && <span style={{ fontSize: 12 }}>{unread}</span>}
      </div>
    )
  }

  return (
    <div style={{ width: 200, borderRight: '1px solid #ddd', overflowY: 'auto', flexShrink: 0, paddingTop: 8 }}>
      {SYSTEM_VIEWS.map((s) =>
        item(s.key, s.labelId, s.title, s.key === 'inbox' ? inboxUnread : 0),
      )}
      <div style={{ display: 'flex', justifyContent: 'space-between', padding: '10px 12px 2px', color: '#666', fontSize: 12 }}>
        LABELS <button onClick={onManageLabels} title="Manage labels">＋</button>
      </div>
      {users.map((l) => {
        const depth = l.name.split('/').length - 1
        const short = l.name.split('/').pop() ?? l.name
        return item('label', l.id, short, l.unread, l.color, depth)
      })}
    </div>
  )
}
```

Export `View` from `App.tsx` (`export type View = …`).

- [ ] **Step 2: Wire into `App.tsx`.**
  - State: `const [labels, setLabels] = useState<LabelRow[]>([])`; load `api.listLabels(accountId)` on account switch and on `scope === 'labels'` (and `'threads'`, for unread counts) store-changed events.
  - Thread loading becomes view-driven. Replace the account-switch thread load with a `loadView` callback:

```ts
const loadView = useCallback((accountId: number, v: View) => {
  if (v.kind === 'inbox') void api.listThreads(accountId).then((t) => accountId === selectedAccountIdRef.current && setThreads(t))
  else if (v.kind === 'label') void api.listThreadsByLabel(accountId, v.labelId).then((t) => accountId === selectedAccountIdRef.current && setThreads(t))
  else if (v.kind === 'search') void api.searchLocal(accountId, v.query).then((t) => accountId === selectedAccountIdRef.current && setThreads(t))
  else setThreads([]) // drafts/snoozed render their own lists later
}, [])
```

  - On sidebar select: `setView(v)`; if `v.kind === 'label'` and the label is SPAM, TRASH, or a user label, also fire `void api.refreshLabel(accountId, v.labelId)` (fetch-on-demand; the store-changed event re-renders).
  - store-changed `threads` handler calls `loadView(cur, view)` instead of `reloadThreads`.
  - Layout: wrap `Sidebar` + `ThreadList` + reader in the existing flex row (sidebar first).
  - `onManageLabels: () => {}` until Task 14.

- [ ] **Step 3: Verify** — `npm run typecheck`, `npm run build`, `npm test`.

- [ ] **Step 4: Commit** — `git commit -m "feat: add label sidebar with system views"`

---

### Task 14: Label management, thread labels, stars

**Files:**
- Create: `src/renderer/src/components/LabelManager.tsx`
- Modify: `src/main/sync/actions.ts`, `src/main/ipc.ts`, `src/renderer/src/api.ts`, `src/renderer/src/App.tsx`, `src/renderer/src/components/ThreadList.tsx`, `src/renderer/src/components/ThreadReader.tsx`
- Test: `tests/actions.test.ts` (append)

**Interfaces:**
- Consumes: client label CRUD (Task 3), `syncLabels` (Task 12), `setThreadLabels`, `ThreadActor`.
- Produces:
  - `setThreadLabelsAction(db, accountId, threadId, add: string[], remove: string[], client: ThreadActor, notify): Promise<void>` — server-first (in `actions.ts`).
  - `setThreadStarred(db, accountId, threadId, starred: boolean, client: ThreadActor, notify): Promise<void>` — sugar over the above with `['STARRED']`.
  - IPC: `thread:setLabels(accountId, threadId, add, remove)`, `thread:setStarred(accountId, threadId, starred)`, `label:create(accountId, name, colorBg?)`, `label:update(accountId, labelId, name, colorBg?)`, `label:delete(accountId, labelId)` — label CRUD calls the client then `syncLabels` then broadcasts `labels`.
  - `GMAIL_LABEL_COLORS: { bg: string; text: string }[]` exported from `LabelManager.tsx` — a subset of Gmail's fixed allowed palette:
    `#fb4c2f #ffad47 #fad165 #16a766 #43d692 #4a86e8 #a479e2 #f691b3` (text `#ffffff` for all but `#fad165`/`#ffad47`, which use `#000000`).

- [ ] **Step 1: Write the failing tests** — append to `tests/actions.test.ts` (match its existing fake `ThreadActor` style):

```ts
test('setThreadLabelsAction is server-first and updates the store', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const calls: unknown[] = []
  const actor = {
    modifyThread: async (...a: unknown[]) => calls.push(a),
    trashThread: async () => {},
  }
  await setThreadLabelsAction(db, accountId, 't1', ['Label_1'], [], actor, () => {})
  expect(calls).toEqual([['t1', ['Label_1'], []]])
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('Label_1')
})

test('setThreadLabelsAction leaves the store untouched when the API fails', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const actor = { modifyThread: async () => { throw new Error('nope') }, trashThread: async () => {} }
  await expect(setThreadLabelsAction(db, accountId, 't1', ['Label_1'], [], actor, () => {})).rejects.toThrow()
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('Label_1')
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement.**

`src/main/sync/actions.ts`:

```ts
export async function setThreadLabelsAction(
  db: DB,
  accountId: number,
  threadId: string,
  add: string[],
  remove: string[],
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await client.modifyThread(threadId, add, remove)
  setThreadLabels(db, accountId, threadId, add, remove)
  notify()
}

export function setThreadStarred(
  db: DB,
  accountId: number,
  threadId: string,
  starred: boolean,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(db, accountId, threadId, starred ? ['STARRED'] : [], starred ? [] : ['STARRED'], client, notify)
}
```

`src/main/ipc.ts`:

```ts
import { setThreadLabelsAction, setThreadStarred } from './sync/actions'
import { syncLabels } from './sync/labels'

ipcMain.handle('thread:setLabels', (_e, accountId: number, threadId: string, add: string[], remove: string[]) =>
  setThreadLabelsAction(ctx.db, accountId, threadId, add, remove, clientFor(ctx, accountId), () =>
    ctx.broadcast({ scope: 'threads', accountId }),
  ),
)
ipcMain.handle('thread:setStarred', (_e, accountId: number, threadId: string, starred: boolean) =>
  setThreadStarred(ctx.db, accountId, threadId, starred, clientFor(ctx, accountId), () =>
    ctx.broadcast({ scope: 'threads', accountId }),
  ),
)

const relabel = async (accountId: number): Promise<void> => {
  await syncLabels(ctx.db, accountId, clientFor(ctx, accountId), () => ctx.broadcast({ scope: 'labels', accountId }))
}
ipcMain.handle('label:create', async (_e, accountId: number, name: string, colorBg?: string, colorText?: string) => {
  await clientFor(ctx, accountId).createLabel(
    colorBg ? { name, color: { backgroundColor: colorBg, textColor: colorText ?? '#ffffff' } } : { name },
  )
  await relabel(accountId)
})
ipcMain.handle('label:update', async (_e, accountId: number, labelId: string, name: string, colorBg?: string, colorText?: string) => {
  await clientFor(ctx, accountId).updateLabel(
    labelId,
    colorBg ? { name, color: { backgroundColor: colorBg, textColor: colorText ?? '#ffffff' } } : { name },
  )
  await relabel(accountId)
})
ipcMain.handle('label:delete', async (_e, accountId: number, labelId: string) => {
  await clientFor(ctx, accountId).deleteLabel(labelId)
  await relabel(accountId)
  ctx.broadcast({ scope: 'threads', accountId }) // threads lose the label remotely; deltas will reconcile rows
})
```

`api.ts` — mirror: `setThreadLabels`, `setThreadStarred`, `createLabel`, `updateLabel`, `deleteLabel`.

`LabelManager.tsx` — modal dialog:

```tsx
import { useState } from 'react'
import type { LabelRow } from '../../../shared/types'

export const GMAIL_LABEL_COLORS: { bg: string; text: string }[] = [
  { bg: '#fb4c2f', text: '#ffffff' }, { bg: '#ffad47', text: '#000000' },
  { bg: '#fad165', text: '#000000' }, { bg: '#16a766', text: '#ffffff' },
  { bg: '#43d692', text: '#ffffff' }, { bg: '#4a86e8', text: '#ffffff' },
  { bg: '#a479e2', text: '#ffffff' }, { bg: '#f691b3', text: '#ffffff' },
]

export function LabelManager({
  labels,
  onCreate,
  onRename,
  onSetColor,
  onDelete,
  onClose,
}: {
  labels: LabelRow[]
  onCreate: (name: string, colorBg?: string, colorText?: string) => void
  onRename: (label: LabelRow, name: string) => void
  onSetColor: (label: LabelRow, colorBg: string, colorText: string) => void
  onDelete: (label: LabelRow) => void
  onClose: () => void
}) {
  const [name, setName] = useState('')
  const [color, setColor] = useState<{ bg: string; text: string } | null>(null)
  const users = labels.filter((l) => l.type === 'user')

  return (
    <div style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,.3)', display: 'grid', placeItems: 'center', zIndex: 20 }}>
      <div style={{ background: 'white', borderRadius: 8, padding: 16, width: 420, maxHeight: '70vh', overflowY: 'auto' }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 12 }}>
          <b>Manage labels</b>
          <button onClick={onClose}>✕</button>
        </div>
        <div style={{ display: 'flex', gap: 6, marginBottom: 6 }}>
          <input style={{ flex: 1 }} placeholder="New label (use / to nest)" value={name} onChange={(e) => setName(e.target.value)} />
          <button
            disabled={!name.trim()}
            onClick={() => {
              onCreate(name.trim(), color?.bg, color?.text)
              setName('')
            }}
          >
            Create
          </button>
        </div>
        <div style={{ display: 'flex', gap: 4, marginBottom: 12 }}>
          {GMAIL_LABEL_COLORS.map((c) => (
            <button
              key={c.bg}
              onClick={() => setColor(c)}
              style={{ width: 20, height: 20, background: c.bg, border: color?.bg === c.bg ? '2px solid black' : '1px solid #ccc' }}
            />
          ))}
          <button onClick={() => setColor(null)}>none</button>
        </div>
        {users.map((l) => (
          <div key={l.id} style={{ display: 'flex', gap: 6, alignItems: 'center', padding: '4px 0' }}>
            <span style={{ color: l.color ?? '#999' }}>●</span>
            <span style={{ flex: 1 }}>{l.name}</span>
            {GMAIL_LABEL_COLORS.map((c) => (
              <button key={c.bg} title="set color" onClick={() => onSetColor(l, c.bg, c.text)}
                style={{ width: 14, height: 14, background: c.bg, border: '1px solid #ccc', padding: 0 }} />
            ))}
            <button onClick={() => { const n = prompt('Rename label', l.name); if (n?.trim()) onRename(l, n.trim()) }}>rename</button>
            <button onClick={() => { if (confirm(`Delete "${l.name}"? It is removed from all mail (mail is kept).`)) onDelete(l) }}>delete</button>
          </div>
        ))}
      </div>
    </div>
  )
}
```

Wire in `App.tsx`: `const [managingLabels, setManagingLabels] = useState(false)`; Sidebar's `onManageLabels={() => setManagingLabels(true)}`; render `<LabelManager labels={labels} … />` when open, handlers calling `api.createLabel(selectedAccountId, name, bg, text)` etc. (rename passes `l.name → name` with existing color: `api.updateLabel(id, name, l.color ?? undefined)`).

`ThreadList.tsx` — star toggle: add prop `onToggleStar?: (t: ThreadRow) => void`; render before participants: `<button onClick={(e) => { e.stopPropagation(); onToggleStar?.(t) }}>{t.labelIds.includes('STARRED') ? '★' : '☆'}</button>` (gold color when starred). Wire in App: `onToggleStar={(t) => withAccount((id) => api.setThreadStarred(id, t.id, !t.labelIds.includes('STARRED')))}`.

`ThreadReader.tsx` — labels menu in the header: prop `labels: LabelRow[]` + `onSetLabels: (add: string[], remove: string[]) => void`; a "Labels ▾" button toggling a checkbox dropdown of user labels (checked = `thread.labelIds.includes(l.id)`); checking calls `onSetLabels([l.id], [])`, unchecking `onSetLabels([], [l.id])`. Wire in App via `api.setThreadLabels`; refresh `openedThread` after (re-call `api.openThread` or patch state locally by adjusting `labelIds`).

- [ ] **Step 4: Verify** — `npm test` green; typecheck; build.

- [ ] **Step 5: Commit** — `git commit -m "feat: add label management, thread labels, and stars"`

---

### Task 15: Drag & drop — move to label

**Files:**
- Modify: `src/main/sync/actions.ts`, `src/main/ipc.ts`, `src/renderer/src/api.ts`, `src/renderer/src/components/ThreadList.tsx`, `src/renderer/src/App.tsx`
- Test: `tests/actions.test.ts` (append)

**Interfaces:**
- Consumes: `setThreadLabelsAction` (Task 14), `trashThreadAction` (v1), Sidebar `onDropThread` (Task 13).
- Produces:
  - `moveThread(db, accountId, threadId, targetLabelId: string, removeLabelId: string | null, client: ThreadActor, notify): Promise<void>` — add target, remove source view label; `TRASH` target delegates to `trashThreadAction`.
  - IPC `thread:move(accountId, threadId, targetLabelId, removeLabelId | null)`; renderer `api.moveThread`.
  - Drag payload convention (used again in Task 16): `e.dataTransfer.setData('application/x-gmail-thread', JSON.stringify({ accountId, threadId }))`.

- [ ] **Step 1: Write the failing tests** — append to `tests/actions.test.ts`:

```ts
test('moveThread adds the target label and removes the source view label', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const calls: unknown[] = []
  const actor = { modifyThread: async (...a: unknown[]) => calls.push(a), trashThread: async () => {} }
  await moveThread(db, accountId, 't1', 'Label_1', 'INBOX', actor, () => {})
  expect(calls).toEqual([['t1', ['Label_1'], ['INBOX']]])
  const t = getThread(db, accountId, 't1')!
  expect(t.labelIds).toContain('Label_1')
  expect(t.labelIds).not.toContain('INBOX')
})

test('moveThread to TRASH trashes the thread', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  let trashed = 0
  const actor = { modifyThread: async () => {}, trashThread: async () => { trashed++ } }
  await moveThread(db, accountId, 't1', 'TRASH', 'INBOX', actor, () => {})
  expect(trashed).toBe(1)
  expect(getThread(db, accountId, 't1')).toBeNull()
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement** in `src/main/sync/actions.ts`:

```ts
export async function moveThread(
  db: DB,
  accountId: number,
  threadId: string,
  targetLabelId: string,
  removeLabelId: string | null,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  if (targetLabelId === 'TRASH') {
    await trashThreadAction(db, accountId, threadId, client, notify)
    return
  }
  const remove = removeLabelId && removeLabelId !== targetLabelId ? [removeLabelId] : []
  await setThreadLabelsAction(db, accountId, threadId, [targetLabelId], remove, client, notify)
}
```

IPC: `ipcMain.handle('thread:move', (_e, accountId: number, threadId: string, target: string, removeLabel: string | null) => moveThread(ctx.db, accountId, threadId, target, removeLabel, clientFor(ctx, accountId), () => ctx.broadcast({ scope: 'threads', accountId })))`. `api.ts`: `moveThread: (accountId, threadId, target, removeLabel) => invoke<void>('thread:move', accountId, threadId, target, removeLabel)` (typed).

- [ ] **Step 4: Renderer drag.**

`ThreadList.tsx` — thread rows get:

```tsx
draggable
onDragStart={(e) =>
  e.dataTransfer.setData('application/x-gmail-thread', JSON.stringify({ accountId, threadId: t.id }))
}
```

(add `accountId: number` prop to `ThreadList`).

`App.tsx` — implement Sidebar's `onDropThread`:

```ts
const dropOnLabel = (labelId: string, threadId: string) =>
  withAccount(async (accountId) => {
    const removeLabel = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
    await api.moveThread(accountId, threadId, labelId, removeLabel && removeLabel !== 'ALL' ? removeLabel : null)
  })
```

Pass `onDropThread={dropOnLabel}` to `Sidebar`.

- [ ] **Step 5: Verify** — tests, typecheck, build. **Step 6: Commit** — `git commit -m "feat: drag threads onto labels to move them"`

---

### Task 16: Cross-account copy (transfer queue)

**Files:**
- Create: `src/main/store/transfers.ts`, `src/main/sync/transfer.ts`
- Modify: `src/main/ipc.ts`, `src/main/index.ts`, `src/shared/types.ts`, `src/renderer/src/api.ts`, `src/renderer/src/components/AccountSwitcher.tsx`, `src/renderer/src/App.tsx`
- Test: `tests/transfers.test.ts` (new)

**Interfaces:**
- Consumes: `getMessageRaw`, `insertMessage` (Task 3); `getMessages`, `getThread`, `openThread`; drag payload (Task 15); outbox state-machine pattern.
- Produces:
  - `interface TransferRow { id: number; sourceAccountId: number; targetAccountId: number; messageId: string; threadSubject: string; targetLabelId: string; unread: boolean; state: 'pending' | 'copying' | 'done' | 'failed'; attempts: number; lastError: string | null }` (in `src/shared/types.ts`)
  - Store: `enqueueTransfers(db, rows: Omit<TransferRow, 'id' | 'state' | 'attempts' | 'lastError'>[]): void` · `claimNextTransfer(db, now: number): TransferRow | null` (any account; `pending → copying`, attempts+1, respects `next_attempt_at`) · `markTransferDone(db, id)` · `markTransferFailed(db, id, error, now)` (backoff ×5 like outbox) · `retryTransfer(db, id)` · `discardTransfer(db, id)` · `recoverInterruptedTransfers(db)` (`copying → failed`, may-have-copied note) · `listActiveTransfers(db): TransferRow[]` (state != 'done')
  - `interface TransferClient { getMessageRaw(id: string): Promise<{ raw: string }>; insertMessage(raw: string, labelIds: string[]): Promise<{ id: string }> }`
  - `processTransfers(db, clientForAccount: (accountId: number) => TransferClient, notify: () => void, now?: number): Promise<void>` — drains the queue; copies land with `[targetLabelId]` + `UNREAD` when `unread`.
  - `StoreChangedEvent` scope union gains `'transfers'`.
  - IPC: `thread:transfer(sourceAccountId, threadId, targetAccountId)` (enqueues every message of the thread; fetches the thread full first if bodies aren't stored — messages may be metadata-absent), `transfers:list`, `transfers:retry(id)`, `transfers:discard(id)`.

- [ ] **Step 1: Write the failing tests** — `tests/transfers.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import {
  claimNextTransfer, enqueueTransfers, listActiveTransfers, markTransferFailed, recoverInterruptedTransfers,
} from '../src/main/store/transfers'
import { processTransfers, type TransferClient } from '../src/main/sync/transfer'
import type { DB } from '../src/main/store/db'

function seed(db: DB) {
  const a = upsertAccount(db, 'personal@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'work@x.com', Buffer.from('rt')).id
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm1', threadSubject: 'Hello', targetLabelId: 'INBOX', unread: true },
  ])
  return { a, b }
}

test('processTransfers fetches raw from source and inserts into target with labels', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`raw:${a}:m1`, `ins:${b}:RAW64:INBOX,UNREAD`])
  expect(listActiveTransfers(db)).toEqual([]) // done rows are not active
})

test('failures back off and eventually stick as failed; interrupted copies recover as failed', async () => {
  const db = openDb(':memory:')
  seed(db)
  const clientFor = (): TransferClient => ({
    getMessageRaw: async () => { throw new Error('boom') },
    insertMessage: async () => ({ id: 'x' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  const row = listActiveTransfers(db)[0]
  expect(row.state).toBe('pending') // first failure → retry scheduled
  expect(row.attempts).toBe(1)
  for (let i = 0; i < 5; i++) {
    db.prepare(`UPDATE transfers SET next_attempt_at = 0`).run()
    await processTransfers(db, clientFor, () => {}, 1000)
  }
  expect(listActiveTransfers(db)[0].state).toBe('failed')

  db.prepare(`UPDATE transfers SET state = 'copying'`).run()
  expect(recoverInterruptedTransfers(db)).toBe(1)
  expect(listActiveTransfers(db)[0].state).toBe('failed')
})

test('claimNextTransfer respects next_attempt_at', () => {
  const db = openDb(':memory:')
  seed(db)
  db.prepare(`UPDATE transfers SET next_attempt_at = 5000`).run()
  expect(claimNextTransfer(db, 1000)).toBeNull()
  expect(claimNextTransfer(db, 6000)).not.toBeNull()
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement.**

`src/shared/types.ts` — add `TransferRow` (shape above) and extend the scope union with `'transfers'`.

`src/main/store/transfers.ts` (mirror `outbox.ts` structure — same MAX_ATTEMPTS/backoff constants semantics):

```ts
import type { DB } from './db'
import type { TransferRow } from '../../shared/types'

export const TRANSFER_MAX_ATTEMPTS = 5
export const TRANSFER_BACKOFF_BASE_MS = 30_000

interface Raw {
  id: number
  source_account_id: number
  target_account_id: number
  message_id: string
  thread_subject: string
  target_label_id: string
  unread: number
  state: string
  attempts: number
  last_error: string | null
}

const COLS = 'id, source_account_id, target_account_id, message_id, thread_subject, target_label_id, unread, state, attempts, last_error'

function toRow(r: Raw): TransferRow {
  return {
    id: r.id,
    sourceAccountId: r.source_account_id,
    targetAccountId: r.target_account_id,
    messageId: r.message_id,
    threadSubject: r.thread_subject,
    targetLabelId: r.target_label_id,
    unread: r.unread === 1,
    state: r.state as TransferRow['state'],
    attempts: r.attempts,
    lastError: r.last_error,
  }
}

export function enqueueTransfers(
  db: DB,
  rows: Omit<TransferRow, 'id' | 'state' | 'attempts' | 'lastError'>[],
): void {
  const stmt = db.prepare(
    `INSERT INTO transfers (source_account_id, target_account_id, message_id, thread_subject, target_label_id, unread)
     VALUES (?, ?, ?, ?, ?, ?)`,
  )
  db.transaction(() => {
    for (const r of rows) {
      stmt.run(r.sourceAccountId, r.targetAccountId, r.messageId, r.threadSubject, r.targetLabelId, r.unread ? 1 : 0)
    }
  })()
}

export function claimNextTransfer(db: DB, now: number): TransferRow | null {
  const r = db
    .prepare(
      `UPDATE transfers SET state = 'copying', attempts = attempts + 1
       WHERE id = (
         SELECT id FROM transfers WHERE state = 'pending' AND next_attempt_at <= ? ORDER BY id LIMIT 1
       )
       RETURNING ${COLS}`,
    )
    .get(now) as Raw | undefined
  return r ? toRow(r) : null
}

export function markTransferDone(db: DB, id: number): void {
  db.prepare(`UPDATE transfers SET state = 'done', last_error = NULL WHERE id = ?`).run(id)
}

export function markTransferFailed(db: DB, id: number, error: string, now: number): void {
  const r = db.prepare(`SELECT attempts FROM transfers WHERE id = ?`).get(id) as { attempts: number } | undefined
  if (!r) return
  if (r.attempts >= TRANSFER_MAX_ATTEMPTS) {
    db.prepare(`UPDATE transfers SET state = 'failed', last_error = ? WHERE id = ?`).run(error, id)
  } else {
    db.prepare(`UPDATE transfers SET state = 'pending', last_error = ?, next_attempt_at = ? WHERE id = ?`).run(
      error, now + TRANSFER_BACKOFF_BASE_MS * 2 ** (r.attempts - 1), id,
    )
  }
}

export function retryTransfer(db: DB, id: number): void {
  db.prepare(`UPDATE transfers SET state = 'pending', attempts = 0, next_attempt_at = 0 WHERE id = ? AND state = 'failed'`).run(id)
}

export function discardTransfer(db: DB, id: number): void {
  db.prepare(`DELETE FROM transfers WHERE id = ? AND state = 'failed'`).run(id)
}

export function recoverInterruptedTransfers(db: DB): number {
  return db
    .prepare(
      `UPDATE transfers SET state = 'failed',
         last_error = 'interrupted — the copy may or may not have completed; retry manually'
       WHERE state = 'copying'`,
    )
    .run().changes
}

export function listActiveTransfers(db: DB): TransferRow[] {
  const rows = db.prepare(`SELECT ${COLS} FROM transfers WHERE state != 'done' ORDER BY id DESC`).all() as Raw[]
  return rows.map(toRow)
}
```

`src/main/sync/transfer.ts`:

```ts
import type { DB } from '../store/db'
import { claimNextTransfer, markTransferDone, markTransferFailed } from '../store/transfers'

export interface TransferClient {
  getMessageRaw(id: string): Promise<{ raw: string }>
  insertMessage(raw: string, labelIds: string[]): Promise<{ id: string }>
}

export async function processTransfers(
  db: DB,
  clientForAccount: (accountId: number) => TransferClient,
  notify: () => void,
  now: number = Date.now(),
): Promise<void> {
  for (;;) {
    const item = claimNextTransfer(db, now)
    if (!item) return
    notify()
    try {
      const { raw } = await clientForAccount(item.sourceAccountId).getMessageRaw(item.messageId)
      const labels = item.unread ? [item.targetLabelId, 'UNREAD'] : [item.targetLabelId]
      await clientForAccount(item.targetAccountId).insertMessage(raw, labels)
      markTransferDone(db, item.id)
    } catch (e) {
      markTransferFailed(db, item.id, String(e), now)
    }
    notify()
  }
}
```

- [ ] **Step 4: Wire main + IPC.**

`src/main/index.ts` — beside `recoverInterrupted(ctx.db)`: `recoverInterruptedTransfers(ctx.db)`; add a 15 s transfer loop next to `startSenderLoop`:

```ts
setInterval(() => {
  void processTransfers(ctx.db, (id) => clientFor(ctx, id), () => ctx.broadcast({ scope: 'transfers' }))
    .catch((e) => console.warn('[transfer]', e))
}, 15_000)
```

`src/main/ipc.ts`:

```ts
import { enqueueTransfers, listActiveTransfers, retryTransfer, discardTransfer } from './store/transfers'
import { processTransfers } from './sync/transfer'

ipcMain.handle('thread:transfer', async (_e, sourceAccountId: number, threadId: string, targetAccountId: number) => {
  let msgs = getMessages(ctx.db, sourceAccountId, threadId)
  if (msgs.length === 0) {
    await openThread(ctx.db, sourceAccountId, threadId, clientFor(ctx, sourceAccountId), () => {})
    msgs = getMessages(ctx.db, sourceAccountId, threadId)
  }
  const thread = getThread(ctx.db, sourceAccountId, threadId)
  enqueueTransfers(
    ctx.db,
    msgs.map((m) => ({
      sourceAccountId, targetAccountId, messageId: m.id,
      threadSubject: thread?.subject ?? m.subject, targetLabelId: 'INBOX', unread: thread?.unread ?? false,
    })),
  )
  ctx.broadcast({ scope: 'transfers' })
  void processTransfers(ctx.db, (id) => clientFor(ctx, id), () => ctx.broadcast({ scope: 'transfers' }))
    .catch((e) => console.warn('[transfer] immediate:', e))
})
ipcMain.handle('transfers:list', () => listActiveTransfers(ctx.db))
ipcMain.handle('transfers:retry', (_e, id: number) => {
  retryTransfer(ctx.db, id)
  ctx.broadcast({ scope: 'transfers' })
  void processTransfers(ctx.db, (cid) => clientFor(ctx, cid), () => ctx.broadcast({ scope: 'transfers' }))
    .catch((e) => console.warn('[transfer] retry:', e))
})
ipcMain.handle('transfers:discard', (_e, id: number) => {
  discardTransfer(ctx.db, id)
  ctx.broadcast({ scope: 'transfers' })
})
```

`api.ts` — `transferThread`, `listTransfers`, `retryTransfer`, `discardTransfer`.

- [ ] **Step 5: Renderer.**

`AccountSwitcher.tsx` — account buttons become drop targets; add prop `onDropThread?: (targetAccountId: number, payload: { accountId: number; threadId: string }) => void`:

```tsx
onDragOver={(e) => e.preventDefault()}
onDrop={(e) => {
  const data = e.dataTransfer.getData('application/x-gmail-thread')
  if (!data || !onDropThread) return
  const p = JSON.parse(data) as { accountId: number; threadId: string }
  if (p.accountId !== a.id) onDropThread(a.id, p)
}}
```

`App.tsx` — state `const [transfers, setTransfers] = useState<TransferRow[]>([])`; load on `scope === 'transfers'` and on mount via `api.listTransfers()`. Pass `onDropThread={(target, p) => void api.transferThread(p.accountId, p.threadId, target)}`. Extend the bottom status strip to render transfers alongside outbox items:

```tsx
{transfers.map((tr) => (
  <div key={`tr-${tr.id}`}>
    {tr.state === 'failed' ? '✗' : '…'} copy “{tr.threadSubject}” → {accounts.find((a) => a.id === tr.targetAccountId)?.email}
    {tr.lastError && ` (${tr.lastError})`}{' '}
    {tr.state === 'failed' && (
      <>
        <button onClick={() => void api.retryTransfer(tr.id)}>Retry</button>
        <button onClick={() => void api.discardTransfer(tr.id)}>Discard</button>
      </>
    )}
  </div>
))}
```

(Adjust the strip's visibility condition to also check `transfers.length > 0`.)

- [ ] **Step 6: Verify** — `npm test` green; typecheck; build. **Step 7: Commit** — `git commit -m "feat: copy threads across accounts by drag and drop"`

---

### Task 17: Undo send + failed-outbox discard (Milestone: Write+)

**Files:**
- Modify: `src/main/store/outbox.ts`, `src/main/ipc.ts`, `src/shared/types.ts`, `src/renderer/src/api.ts`, `src/renderer/src/App.tsx`, `src/renderer/src/components/Composer.tsx`
- Test: `tests/outbox.test.ts` (append)

**Interfaces:**
- Consumes: `enqueue`, `claimNext` (already respects `next_attempt_at`), `processOutbox`.
- Produces:
  - `const UNDO_WINDOW_MS = 10_000` (exported from `outbox.ts`)
  - `enqueue(db, accountId, payload, delayMs = 0): number` — sets `next_attempt_at = Date.now() + delayMs` via a `now` param: exact new signature `enqueue(db, accountId, payload, delayMs = 0, now = Date.now())`.
  - `cancelPending(db, id): ComposePayload | null` — deletes the row iff still `pending`, returns its payload.
  - `discardOutboxItem(db, id): void` — deletes iff `failed`.
  - `OutboxRow` unchanged (has `nextAttemptAt` already).
  - `interface ComposeSeed { to?: string; cc?: string; subject?: string; html?: string; attachments?: ComposeAttachment[]; threadId?: string; inReplyTo?: string; references?: string; draftId?: string }` in `src/shared/types.ts`; helper `payloadToSeed(p: ComposePayload): ComposeSeed` in `src/shared/reply.ts`.
  - `Composer` prop becomes `seed: ComposeSeed | null` (ReplySeed is structurally assignable).
  - IPC: `compose:send` now enqueues with `UNDO_WINDOW_MS` delay and schedules a kick; `outbox:cancel(accountId, id) → ComposePayload | null`; `outbox:discard(accountId, id)`.

- [ ] **Step 1: Write the failing tests** — append to `tests/outbox.test.ts`:

```ts
test('enqueue with delay is invisible to claimNext until the window passes', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const id = enqueue(db, accountId, payload(), 10_000, 1000)
  expect(claimNext(db, accountId, 5000)).toBeNull()
  expect(claimNext(db, accountId, 11_001)?.id).toBe(id)
})

test('cancelPending returns the payload and removes the row, but never after claim', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const id = enqueue(db, accountId, payload(), 10_000, 1000)
  expect(cancelPending(db, id)?.subject).toBe(payload().subject)
  expect(cancelPending(db, id)).toBeNull()
  const id2 = enqueue(db, accountId, payload(), 0, 1000)
  claimNext(db, accountId, 2000)
  expect(cancelPending(db, id2)).toBeNull() // already sending
})

test('discardOutboxItem removes only failed rows', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const id = enqueue(db, accountId, payload(), 0, 1000)
  discardOutboxItem(db, id)
  expect(listOutbox(db, accountId)).toHaveLength(1) // still pending, not discarded
  db.prepare(`UPDATE outbox SET state = 'failed' WHERE id = ?`).run(id)
  discardOutboxItem(db, id)
  expect(listOutbox(db, accountId)).toHaveLength(0)
})
```

(Use the file's existing `payload()` fixture helper; if named differently, match it.)

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement** in `src/main/store/outbox.ts`:

```ts
export const UNDO_WINDOW_MS = 10_000

export function enqueue(db: DB, accountId: number, payload: ComposePayload, delayMs = 0, now = Date.now()): number {
  const res = db
    .prepare(`INSERT INTO outbox (account_id, payload, state, next_attempt_at) VALUES (?, ?, 'pending', ?)`)
    .run(accountId, JSON.stringify(payload), delayMs > 0 ? now + delayMs : 0)
  return Number(res.lastInsertRowid)
}

export function cancelPending(db: DB, id: number): ComposePayload | null {
  const r = db
    .prepare(`DELETE FROM outbox WHERE id = ? AND state = 'pending' RETURNING payload`)
    .get(id) as { payload: string } | undefined
  return r ? (JSON.parse(r.payload) as ComposePayload) : null
}

export function discardOutboxItem(db: DB, id: number): void {
  db.prepare(`DELETE FROM outbox WHERE id = ? AND state = 'failed'`).run(id)
}
```

`src/shared/types.ts` — add `ComposeSeed` (shape above). `src/shared/reply.ts` — add:

```ts
export function payloadToSeed(p: ComposePayload): ComposeSeed {
  return {
    to: p.to.join(', '),
    cc: p.cc.join(', '),
    subject: p.subject,
    html: p.html,
    attachments: p.attachments,
    threadId: p.threadId,
    inReplyTo: p.inReplyTo,
    references: p.references,
  }
}
```

`src/main/ipc.ts` — `compose:send` becomes:

```ts
ipcMain.handle('compose:send', (_e, accountId: number, payload: ComposePayload) => {
  const id = enqueue(ctx.db, accountId, payload, UNDO_WINDOW_MS)
  ctx.broadcast({ scope: 'outbox', accountId })
  setTimeout(() => {
    void processOutbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'outbox', accountId }),
    ).catch((e) => console.warn('[sender] delayed send:', e))
  }, UNDO_WINDOW_MS + 500)
  return id
})
ipcMain.handle('outbox:cancel', (_e, accountId: number, id: number) => {
  const payload = cancelPending(ctx.db, id)
  ctx.broadcast({ scope: 'outbox', accountId })
  return payload
})
ipcMain.handle('outbox:discard', (_e, accountId: number, id: number) => {
  discardOutboxItem(ctx.db, id)
  ctx.broadcast({ scope: 'outbox', accountId })
})
```

`api.ts` — `cancelOutbox: (accountId: number, id: number) => invoke<ComposePayload | null>('outbox:cancel', accountId, id)`, `discardOutbox`.

- [ ] **Step 4: Renderer.**

`Composer.tsx` — change prop type to `seed: ComposeSeed | null`; initialize attachments `useState<ComposeAttachment[]>(seed?.attachments ?? [])`; seed the body once:

```ts
useEffect(() => {
  if (seed?.html && bodyRef.current) bodyRef.current.innerHTML = seed.html
  // eslint-disable-next-line react-hooks/exhaustive-deps
}, [])
```

`App.tsx` — outbox strip: pending items whose `nextAttemptAt` is in the future render as an undo toast. Add a 1 s ticker while such items exist (`const [nowTick, setNowTick] = useState(Date.now())` + interval effect):

```tsx
{o.state === 'pending' && o.nextAttemptAt > nowTick ? (
  <>
    ⏳ “{o.payload.subject}” — sending in {Math.max(0, Math.ceil((o.nextAttemptAt - nowTick) / 1000))}s{' '}
    <button
      onClick={() =>
        withAccount(async (accountId) => {
          const payload = await api.cancelOutbox(accountId, o.id)
          if (payload) setComposer({ seed: payloadToSeed(payload) })
        })
      }
    >
      Undo
    </button>
  </>
) : ( /* existing failed/pending rendering */ )}
```

Failed rows additionally get `<button onClick={() => void api.discardOutbox(selectedAccountId, o.id)}>Discard</button>`.

- [ ] **Step 5: Verify** — `npm test` (existing outbox/sender tests must stay green — `enqueue`'s new params default to old behavior); typecheck; build.

- [ ] **Step 6: Commit** — `git commit -m "feat: add undo send window and failed-outbox discard"`

---

### Task 18: Drafts sync

**Files:**
- Create: `src/main/store/drafts.ts`, `src/main/sync/drafts.ts`
- Modify: `src/main/gmail/mime.ts` (none — reuse `buildMime`/`toRawBase64Url`), `src/main/sync/sender.ts`, `src/main/ipc.ts`, `src/shared/types.ts`, `src/renderer/src/api.ts`, `src/renderer/src/components/Composer.tsx`, `src/renderer/src/App.tsx`
- Test: `tests/drafts.test.ts` (new)

**Interfaces:**
- Consumes: client draft CRUD (Task 3), `mapMessage`, `buildMime`, `toRawBase64Url`, `ComposeSeed`/`payloadToSeed` (Task 17).
- Produces:
  - `ComposePayload` gains optional `draftId?: string`.
  - `interface DraftRow { draftId: string; payload: ComposePayload; updatedAt: number }` (in `src/shared/types.ts`); scope union gains `'drafts'`.
  - Store: `upsertDraftRow(db, accountId, row: DraftRow)` · `listDraftRows(db, accountId): DraftRow[]` (newest first) · `deleteDraftRow(db, accountId, draftId)` · `replaceDraftRows(db, accountId, rows: DraftRow[])`.
  - `saveDraft(db, accountId, draftId: string | null, payload: ComposePayload, client, notify): Promise<string>` — create or update remote, upsert local, returns the draft id. Client shape: `{ createDraft, updateDraft }`.
  - `refreshDrafts(db, accountId, client: { listDrafts, getDraft }, notify): Promise<void>` — full re-list; maps each draft's message to a `ComposePayload` (to/cc from headers, subject, bodyHtml/bodyText, threadId; attachments are NOT round-tripped into payloads — a resumed remote draft keeps text only, noted limitation).
  - `discardDraft(db, accountId, draftId, client: { deleteDraft }, notify): Promise<void>`
  - Sender: after `markSent`, if `payload.draftId` → best-effort `client.deleteDraft(draftId)` and `deleteDraftRow`; `MessageSender` gains `deleteDraft(id: string): Promise<unknown>`.
  - IPC: `draft:save(accountId, draftId | null, payload) → string`, `drafts:list(accountId) → DraftRow[]`, `drafts:refresh(accountId)`, `draft:discard(accountId, draftId)`.

- [ ] **Step 1: Write the failing tests** — `tests/drafts.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { listDraftRows } from '../src/main/store/drafts'
import { refreshDrafts, saveDraft } from '../src/main/sync/drafts'
import type { ComposePayload } from '../src/shared/types'

const payload = (): ComposePayload => ({
  from: 'me@x.com', to: ['bob@y.com'], cc: [], subject: 'Draft hi', text: 'hello', html: '<p>hello</p>', attachments: [],
})

test('saveDraft creates then updates, storing the mapping locally', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const calls: string[] = []
  const client = {
    createDraft: async () => (calls.push('create'), { id: 'd1' }),
    updateDraft: async (id: string) => (calls.push(`update:${id}`), { id }),
  }
  const id1 = await saveDraft(db, accountId, null, payload(), client, () => {})
  const id2 = await saveDraft(db, accountId, id1, payload(), client, () => {})
  expect([id1, id2]).toEqual(['d1', 'd1'])
  expect(calls).toEqual(['create', 'update:d1'])
  expect(listDraftRows(db, accountId)).toHaveLength(1)
})

test('refreshDrafts replaces local rows from the remote list', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const client = {
    listDrafts: async () => [{ id: 'd9', message: { id: 'm9', threadId: 't9' } }],
    getDraft: async () => ({
      id: 'd9',
      message: {
        id: 'm9', threadId: 't9', internalDate: '1234',
        payload: {
          mimeType: 'text/plain',
          headers: [
            { name: 'To', value: 'ann@y.com' }, { name: 'Subject', value: 'Phone draft' },
          ],
          body: { data: Buffer.from('typed on my phone').toString('base64url') },
        },
      },
    }),
  }
  await refreshDrafts(db, accountId, client, () => {})
  const rows = listDraftRows(db, accountId)
  expect(rows).toHaveLength(1)
  expect(rows[0].draftId).toBe('d9')
  expect(rows[0].payload.subject).toBe('Phone draft')
  expect(rows[0].payload.to).toEqual(['ann@y.com'])
  expect(rows[0].payload.text).toBe('typed on my phone')
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement.**

`src/shared/types.ts` — `draftId?: string` on `ComposePayload`; add `DraftRow`; scope union gains `'drafts'`.

`src/main/store/drafts.ts`:

```ts
import type { DB } from './db'
import type { ComposePayload, DraftRow } from '../../shared/types'

export function upsertDraftRow(db: DB, accountId: number, row: DraftRow): void {
  db.prepare(
    `INSERT INTO drafts (account_id, draft_id, payload, updated_at) VALUES (?, ?, ?, ?)
     ON CONFLICT(account_id, draft_id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at`,
  ).run(accountId, row.draftId, JSON.stringify(row.payload), row.updatedAt)
}

export function listDraftRows(db: DB, accountId: number): DraftRow[] {
  const rows = db
    .prepare(`SELECT draft_id, payload, updated_at FROM drafts WHERE account_id = ? ORDER BY updated_at DESC`)
    .all(accountId) as { draft_id: string; payload: string; updated_at: number }[]
  return rows.map((r) => ({ draftId: r.draft_id, payload: JSON.parse(r.payload) as ComposePayload, updatedAt: r.updated_at }))
}

export function deleteDraftRow(db: DB, accountId: number, draftId: string): void {
  db.prepare(`DELETE FROM drafts WHERE account_id = ? AND draft_id = ?`).run(accountId, draftId)
}

export function replaceDraftRows(db: DB, accountId: number, rows: DraftRow[]): void {
  db.transaction(() => {
    db.prepare(`DELETE FROM drafts WHERE account_id = ?`).run(accountId)
    for (const r of rows) upsertDraftRow(db, accountId, r)
  })()
}
```

`src/main/sync/drafts.ts`:

```ts
import type { DB } from '../store/db'
import type { GmailApiDraft, GmailDraftStub } from '../gmail/api-types'
import type { ComposePayload } from '../../shared/types'
import { buildMime, toRawBase64Url } from '../gmail/mime'
import { mapMessage } from '../gmail/mapping'
import { splitAddresses } from '../../shared/address'
import { deleteDraftRow, replaceDraftRows, upsertDraftRow } from '../store/drafts'

export async function saveDraft(
  db: DB,
  accountId: number,
  draftId: string | null,
  payload: ComposePayload,
  client: {
    createDraft(raw: string, threadId?: string): Promise<{ id: string }>
    updateDraft(id: string, raw: string, threadId?: string): Promise<{ id: string }>
  },
  notify: () => void,
): Promise<string> {
  const raw = toRawBase64Url(buildMime(payload))
  const res = draftId
    ? await client.updateDraft(draftId, raw, payload.threadId)
    : await client.createDraft(raw, payload.threadId)
  upsertDraftRow(db, accountId, { draftId: res.id, payload: { ...payload, draftId: res.id }, updatedAt: Date.now() })
  notify()
  return res.id
}

export async function refreshDrafts(
  db: DB,
  accountId: number,
  client: { listDrafts(): Promise<GmailDraftStub[]>; getDraft(id: string): Promise<GmailApiDraft> },
  notify: () => void,
): Promise<void> {
  const stubs = await client.listDrafts()
  const rows = []
  for (const stub of stubs) {
    const d = await client.getDraft(stub.id)
    const m = mapMessage(d.message)
    const payload: ComposePayload = {
      from: '', // filled by the composer's account context on resume
      to: splitAddresses(m.to),
      cc: splitAddresses(m.cc),
      subject: m.subject,
      text: m.bodyText ?? '',
      html: m.bodyHtml ?? (m.bodyText ? `<p>${m.bodyText}</p>` : ''),
      attachments: [],
      threadId: d.message.threadId,
      draftId: d.id,
    }
    rows.push({ draftId: d.id, payload, updatedAt: m.date })
  }
  replaceDraftRows(db, accountId, rows)
  notify()
}

export async function discardDraft(
  db: DB,
  accountId: number,
  draftId: string,
  client: { deleteDraft(id: string): Promise<unknown> },
  notify: () => void,
): Promise<void> {
  try {
    await client.deleteDraft(draftId)
  } catch (e) {
    console.warn('[drafts] remote delete failed (already gone?):', e)
  }
  deleteDraftRow(db, accountId, draftId)
  notify()
}
```

`src/main/sync/sender.ts` — `MessageSender` gains `deleteDraft(id: string): Promise<unknown>`; after `if (sent) markSent(db, item.id)` add:

```ts
    if (sent && item.payload.draftId) {
      void client.deleteDraft(item.payload.draftId).catch(() => {})
      deleteDraftRow(db, item.accountId, item.payload.draftId)
    }
```

(update `tests/sender.test.ts` fakes with a no-op `deleteDraft`).

`src/main/ipc.ts`:

```ts
import { saveDraft, refreshDrafts, discardDraft } from './sync/drafts'
import { listDraftRows } from './store/drafts'
ipcMain.handle('draft:save', (_e, accountId: number, draftId: string | null, payload: ComposePayload) =>
  saveDraft(ctx.db, accountId, draftId, payload, clientFor(ctx, accountId), () =>
    ctx.broadcast({ scope: 'drafts', accountId }),
  ),
)
ipcMain.handle('drafts:list', (_e, accountId: number) => listDraftRows(ctx.db, accountId))
ipcMain.handle('drafts:refresh', (_e, accountId: number) =>
  refreshDrafts(ctx.db, accountId, clientFor(ctx, accountId), () => ctx.broadcast({ scope: 'drafts', accountId })),
)
ipcMain.handle('draft:discard', (_e, accountId: number, draftId: string) =>
  discardDraft(ctx.db, accountId, draftId, clientFor(ctx, accountId), () =>
    ctx.broadcast({ scope: 'drafts', accountId }),
  ),
)
```

`api.ts` — `saveDraft`, `listDrafts`, `refreshDrafts`, `discardDraft`.

- [ ] **Step 4: Renderer.**

`Composer.tsx` — props gain `accountId: number` and `onDiscard?: (draftId: string) => void`. Autosave: keep `draftId` state (init `seed?.draftId ?? null`); debounce 3 s after any change to to/cc/subject/attachments or body `onInput`:

```ts
const [draftId, setDraftId] = useState<string | null>(seed?.draftId ?? null)
const draftIdRef = useRef(draftId); draftIdRef.current = draftId
const saveTimer = useRef<ReturnType<typeof setTimeout>>()
const scheduleAutosave = (): void => {
  clearTimeout(saveTimer.current)
  saveTimer.current = setTimeout(() => {
    void api
      .saveDraft(accountId, draftIdRef.current, currentPayload())
      .then(setDraftId)
      .catch((e) => console.warn('draft autosave failed', e))
  }, 3000)
}
```

where `currentPayload()` extracts the same object `send()` builds (refactor `send` to use it, adding `draftId: draftIdRef.current ?? undefined`). Call `scheduleAutosave()` from each field's onChange and the body div's `onInput`. On unmount, `clearTimeout` (do not save a half-state on close; the last debounce already ran or the user sent). Add a Discard button beside Send when `draftId` exists: calls `onDiscard?.(draftId)` then `onClose()`.

`App.tsx` — Drafts view: on `view.kind === 'drafts'`, load `api.listDrafts(accountId)` into a `drafts` state (also on `scope === 'drafts'` events) and fire `void api.refreshDrafts(accountId)` when the view is selected. Render drafts in the list area (simple rows: subject or '(no subject)', to, date; click → `setComposer({ seed: { ...payloadToSeed(d.payload), draftId: d.draftId } })`). Pass `accountId={selectedAccount.id}` and `onDiscard={(id) => withAccount((acc) => api.discardDraft(acc, id))}` to `Composer`.

- [ ] **Step 5: Verify** — `npm test` green (sender tests updated); typecheck; build.

- [ ] **Step 6: Commit** — `git commit -m "feat: sync drafts two-way with composer autosave"`

---

### Task 19: Forward

**Files:**
- Create: `src/shared/forward.ts`
- Modify: `src/main/ipc.ts`, `src/renderer/src/api.ts`, `src/renderer/src/components/ThreadReader.tsx`, `src/renderer/src/App.tsx`
- Test: `tests/forward.test.ts` (new)

**Interfaces:**
- Consumes: `MessageRow`, `ComposeSeed` (Task 17), `getAttachment` (Task 3), `escapeHtml` from `src/shared/html.ts` (if absent there, define locally in `forward.ts` as shown).
- Produces:
  - `forwardSeed(msg: MessageRow): ComposeSeed` — `Fwd:` subject, quoted body with the forwarded-message header block, no threadId (forwards start a new thread), no attachments (caller downloads and adds them).
  - IPC `attachment:get(accountId, messageId, attachmentId) → string` (standard base64, ready for `ComposeAttachment.contentBase64`).

- [ ] **Step 1: Write the failing tests** — `tests/forward.test.ts`:

```ts
import { expect, test } from 'vitest'
import { forwardSeed } from '../src/shared/forward'
import type { MessageRow } from '../src/shared/types'

const msg = (over: Partial<MessageRow> = {}): MessageRow => ({
  id: 'm1', threadId: 't1', from: 'Bob <bob@y.com>', to: 'me@x.com', cc: '', subject: 'Numbers',
  date: Date.UTC(2026, 6, 1), messageIdHeader: '<x@y>', referencesHeader: '', bodyHtml: '<p>hi</p>',
  bodyText: 'hi', attachments: [], ...over,
})

test('forwardSeed prefixes Fwd:, quotes the original, and starts a new thread', () => {
  const seed = forwardSeed(msg())
  expect(seed.subject).toBe('Fwd: Numbers')
  expect(seed.threadId).toBeUndefined()
  expect(seed.html).toContain('Forwarded message')
  expect(seed.html).toContain('Bob &lt;bob@y.com&gt;')
  expect(seed.html).toContain('<p>hi</p>')
})

test('forwardSeed does not double the prefix and falls back to escaped text bodies', () => {
  const seed = forwardSeed(msg({ subject: 'Fwd: Numbers', bodyHtml: null, bodyText: 'a < b' }))
  expect(seed.subject).toBe('Fwd: Numbers')
  expect(seed.html).toContain('a &lt; b')
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement `src/shared/forward.ts`:**

```ts
import type { ComposeSeed, MessageRow } from './types'

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

export function forwardSeed(msg: MessageRow): ComposeSeed {
  const body = msg.bodyHtml ?? `<div>${esc(msg.bodyText ?? '').replace(/\n/g, '<br>')}</div>`
  return {
    subject: /^fwd:/i.test(msg.subject) ? msg.subject : `Fwd: ${msg.subject}`,
    html: [
      '<br><br>---------- Forwarded message ----------<br>',
      `From: ${esc(msg.from)}<br>`,
      `Date: ${new Date(msg.date).toUTCString()}<br>`,
      `Subject: ${esc(msg.subject)}<br>`,
      `To: ${esc(msg.to)}<br><br>`,
      body,
    ].join(''),
  }
}
```

- [ ] **Step 4: Wire attachment download + UI.**

`src/main/ipc.ts`:

```ts
ipcMain.handle('attachment:get', async (_e, accountId: number, messageId: string, attachmentId: string) => {
  const { data } = await clientFor(ctx, accountId).getAttachment(messageId, attachmentId)
  return Buffer.from(data, 'base64url').toString('base64')
})
```

`api.ts`: `getAttachment: (accountId: number, messageId: string, attachmentId: string) => invoke<string>('attachment:get', accountId, messageId, attachmentId),`

`ThreadReader.tsx` — beside each message's Reply / Reply all buttons add `<button onClick={() => onForward(m)}>Forward</button>` (new prop `onForward: (m: MessageRow) => void`).

`App.tsx`:

```ts
const forward = (msg: MessageRow) =>
  withAccount(async (accountId) => {
    const attachments = await Promise.all(
      msg.attachments.map(async (a) => ({
        filename: a.filename,
        mimeType: a.mimeType,
        contentBase64: await api.getAttachment(accountId, msg.id, a.attachmentId),
      })),
    )
    setComposer({ seed: { ...forwardSeed(msg), attachments } })
  })
```

Pass `onForward={forward}` down through `ThreadReader`.

- [ ] **Step 5: Verify** — tests, typecheck, build. **Step 6: Commit** — `git commit -m "feat: forward messages with attachments"`

---

### Task 20: Snooze (Milestone: Snooze)

**Files:**
- Create: `src/main/store/snoozes.ts`, `src/main/sync/snooze.ts`
- Modify: `src/main/sync/loop.ts`, `src/main/index.ts`, `src/main/ipc.ts`, `src/shared/types.ts`, `src/renderer/src/api.ts`, `src/renderer/src/App.tsx`, `src/renderer/src/components/ThreadList.tsx`
- Test: `tests/snooze.test.ts` (new)

**Interfaces:**
- Consumes: `ThreadActor` + `setThreadLabelsAction` (Task 14), `setThreadLabels`, `getThread`, sync loop tick (Task 6), notifier (Task 7).
- Produces:
  - `interface SnoozedThread extends ThreadRow { wakeAt: number }` (in `src/shared/types.ts`); scope union gains `'snoozes'`.
  - Store: `addSnooze(db, accountId, threadId, wakeAt: number)` · `removeSnooze(db, accountId, threadId)` · `listSnoozedThreads(db, accountId): SnoozedThread[]` (soonest wake first) · `dueSnoozes(db, now: number): { accountId: number; threadId: string }[]`.
  - `snoozeThreadAction(db, accountId, threadId, wakeAt, client: ThreadActor, notify): Promise<void>` — server-first archive + local snooze row.
  - `unsnoozeThreadAction(db, accountId, threadId, client: ThreadActor, notify): Promise<void>` — restore INBOX now, drop the row.
  - `wakeDueSnoozes(db, clientForAccount: (id: number) => ThreadActor, notify: (accountId: number) => void, onWake: (accountId: number, threadId: string, subject: string) => void, now?: number): Promise<void>` — re-adds `INBOX` + `UNREAD`, removes the row; on API failure keeps the row for the next tick.
  - IPC: `thread:snooze(accountId, threadId, wakeAt)`, `thread:unsnooze(accountId, threadId)`, `snoozes:list(accountId) → SnoozedThread[]`.

- [ ] **Step 1: Write the failing tests** — `tests/snooze.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, upsertThread } from '../src/main/store/threads'
import { dueSnoozes, listSnoozedThreads } from '../src/main/store/snoozes'
import { snoozeThreadAction, unsnoozeThreadAction, wakeDueSnoozes } from '../src/main/sync/snooze'
import type { DB } from '../src/main/store/db'

function seed(db: DB) {
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, {
    id: 't1', snippet: '', subject: 'Wake me', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'],
  })
  return accountId
}
const okActor = () => ({ modifyThread: async () => {}, trashThread: async () => {} })

test('snooze archives server-first and lists under snoozed until due', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('INBOX')
  expect(listSnoozedThreads(db, accountId).map((t) => t.id)).toEqual(['t1'])
  expect(dueSnoozes(db, 1000)).toEqual([])
  expect(dueSnoozes(db, 6000)).toEqual([{ accountId, threadId: 't1' }])
})

test('wakeDueSnoozes restores INBOX+UNREAD, clears the row, and reports the wake', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  const woke: string[] = []
  await wakeDueSnoozes(db, () => okActor(), () => {}, (_a, threadId, subject) => woke.push(`${threadId}:${subject}`), 6000)
  const t = getThread(db, accountId, 't1')!
  expect(t.labelIds).toContain('INBOX')
  expect(t.unread).toBe(true)
  expect(listSnoozedThreads(db, accountId)).toEqual([])
  expect(woke).toEqual(['t1:Wake me'])
})

test('a failing wake keeps the snooze row for the next tick', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  const failing = { modifyThread: async () => { throw new Error('offline') }, trashThread: async () => {} }
  await wakeDueSnoozes(db, () => failing, () => {}, () => {}, 6000)
  expect(listSnoozedThreads(db, accountId)).toHaveLength(1)
})

test('unsnooze restores INBOX immediately', async () => {
  const db = openDb(':memory:')
  const accountId = seed(db)
  await snoozeThreadAction(db, accountId, 't1', 5000, okActor(), () => {})
  await unsnoozeThreadAction(db, accountId, 't1', okActor(), () => {})
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('INBOX')
  expect(listSnoozedThreads(db, accountId)).toEqual([])
})
```

- [ ] **Step 2: Run to verify failure**, then **Step 3: Implement.**

`src/shared/types.ts` — `export interface SnoozedThread extends ThreadRow { wakeAt: number }`; scope union gains `'snoozes'` (final union: `'accounts' | 'threads' | 'outbox' | 'sync' | 'labels' | 'transfers' | 'drafts' | 'snoozes'`).

`src/main/store/snoozes.ts`:

```ts
import type { DB } from './db'
import type { SnoozedThread } from '../../shared/types'
import { getThread } from './threads'

export function addSnooze(db: DB, accountId: number, threadId: string, wakeAt: number): void {
  db.prepare(
    `INSERT INTO snoozes (account_id, thread_id, wake_at) VALUES (?, ?, ?)
     ON CONFLICT(account_id, thread_id) DO UPDATE SET wake_at = excluded.wake_at`,
  ).run(accountId, threadId, wakeAt)
}

export function removeSnooze(db: DB, accountId: number, threadId: string): void {
  db.prepare(`DELETE FROM snoozes WHERE account_id = ? AND thread_id = ?`).run(accountId, threadId)
}

export function listSnoozedThreads(db: DB, accountId: number): SnoozedThread[] {
  const rows = db
    .prepare(`SELECT thread_id, wake_at FROM snoozes WHERE account_id = ? ORDER BY wake_at`)
    .all(accountId) as { thread_id: string; wake_at: number }[]
  return rows
    .map((r) => {
      const t = getThread(db, accountId, r.thread_id)
      return t ? { ...t, wakeAt: r.wake_at } : null
    })
    .filter((t): t is SnoozedThread => t !== null)
}

export function dueSnoozes(db: DB, now: number): { accountId: number; threadId: string }[] {
  const rows = db
    .prepare(`SELECT account_id, thread_id FROM snoozes WHERE wake_at <= ? ORDER BY wake_at`)
    .all(now) as { account_id: number; thread_id: string }[]
  return rows.map((r) => ({ accountId: r.account_id, threadId: r.thread_id }))
}
```

`src/main/sync/snooze.ts`:

```ts
import type { DB } from '../store/db'
import type { ThreadActor } from './actions'
import { setThreadLabelsAction } from './actions'
import { getThread } from '../store/threads'
import { addSnooze, dueSnoozes, removeSnooze } from '../store/snoozes'

export async function snoozeThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  wakeAt: number,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await setThreadLabelsAction(db, accountId, threadId, [], ['INBOX'], client, () => {})
  addSnooze(db, accountId, threadId, wakeAt)
  notify()
}

export async function unsnoozeThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await setThreadLabelsAction(db, accountId, threadId, ['INBOX'], [], client, () => {})
  removeSnooze(db, accountId, threadId)
  notify()
}

export async function wakeDueSnoozes(
  db: DB,
  clientForAccount: (accountId: number) => ThreadActor,
  notify: (accountId: number) => void,
  onWake: (accountId: number, threadId: string, subject: string) => void,
  now: number = Date.now(),
): Promise<void> {
  for (const due of dueSnoozes(db, now)) {
    try {
      await setThreadLabelsAction(
        db, due.accountId, due.threadId, ['INBOX', 'UNREAD'], [],
        clientForAccount(due.accountId), () => notify(due.accountId),
      )
      removeSnooze(db, due.accountId, due.threadId)
      onWake(due.accountId, due.threadId, getThread(db, due.accountId, due.threadId)?.subject ?? '')
    } catch (e) {
      console.warn(`[snooze] wake failed for thread ${due.threadId}; will retry:`, e)
    }
  }
}
```

- [ ] **Step 4: Wire loop + IPC + UI.**

`src/main/sync/loop.ts` — `startSyncLoop` hooks gain `onSnoozeWake: (accountId: number, threadId: string, subject: string) => void`; inside `tick`, before the delta pass:

```ts
void wakeDueSnoozes(
  ctx.db,
  (id) => clientForAccount(id),
  (accountId) => ctx.broadcast({ scope: 'threads', accountId }),
  hooks.onSnoozeWake,
).catch((e) => console.warn('[snooze]', e))
```

`src/main/index.ts` — pass the hook, reusing the notifier:

```ts
onSnoozeWake: (accountId, threadId, subject) => {
  const account = listAccounts(ctx.db).find((a) => a.id === accountId)
  if (account) notifier(account, [{ threadId, messageId: '', from: '⏰ Snoozed', subject, snippet: 'is back in your inbox' }])
},
```

`src/main/ipc.ts`:

```ts
import { snoozeThreadAction, unsnoozeThreadAction } from './sync/snooze'
import { listSnoozedThreads } from './store/snoozes'
ipcMain.handle('thread:snooze', (_e, accountId: number, threadId: string, wakeAt: number) =>
  snoozeThreadAction(ctx.db, accountId, threadId, wakeAt, clientFor(ctx, accountId), () => {
    ctx.broadcast({ scope: 'threads', accountId })
    ctx.broadcast({ scope: 'snoozes', accountId })
  }),
)
ipcMain.handle('thread:unsnooze', (_e, accountId: number, threadId: string) =>
  unsnoozeThreadAction(ctx.db, accountId, threadId, clientFor(ctx, accountId), () => {
    ctx.broadcast({ scope: 'threads', accountId })
    ctx.broadcast({ scope: 'snoozes', accountId })
  }),
)
ipcMain.handle('snoozes:list', (_e, accountId: number) => listSnoozedThreads(ctx.db, accountId))
```

`api.ts` — `snoozeThread`, `unsnoozeThread`, `listSnoozed`.

`ThreadList.tsx` — a Snooze split-button per row (only when `onSnooze` prop provided): clicking toggles a tiny inline menu with three presets computed at click time:

```ts
const presets = (): { label: string; at: number }[] => {
  const now = new Date()
  const later = new Date(now); later.setHours(now.getHours() + 3)
  const tomorrow = new Date(now); tomorrow.setDate(now.getDate() + 1); tomorrow.setHours(9, 0, 0, 0)
  const nextWeek = new Date(now)
  nextWeek.setDate(now.getDate() + ((8 - now.getDay()) % 7 || 7)); nextWeek.setHours(9, 0, 0, 0)
  return [
    { label: 'Later today (+3h)', at: later.getTime() },
    { label: 'Tomorrow 9:00', at: tomorrow.getTime() },
    { label: 'Next week Mon 9:00', at: nextWeek.getTime() },
  ]
}
```

`App.tsx` — Snoozed view: on `view.kind === 'snoozed'` (and `scope === 'snoozes'` events) load `api.listSnoozed(accountId)` and render rows with `until {new Date(wakeAt).toLocaleString()}` and an Unsnooze button. Wire `onSnooze={(t, at) => withAccount((id) => api.snoozeThread(id, t.id, at))}` (hide the button in the snoozed view itself).

- [ ] **Step 5: Verify** — `npm test` green; typecheck; build.

- [ ] **Step 6: Commit** — `git commit -m "feat: add app-local snooze with wake notifications"`

---

## Final verification (after Task 20)

- [ ] `npm test` — full suite green.
- [ ] `npm run typecheck` — clean.
- [ ] `npm run build` — clean.
- [ ] Manual GUI pass (`npm run dev`, `ELECTRON_DISABLE_SANDBOX=1` if WSLg refuses): add account → watch backfill indicator → receive a mail (notification) → search as-you-type + Enter → labels sidebar/create/color → star → drag to label → drag to other account → draft autosave visible on phone → forward with attachment → undo send → snooze/wake.




