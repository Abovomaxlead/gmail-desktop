# Gmail Push Notifications — Client Integration (Part B) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cut new-mail notification latency from ~45–90s to ~1–3s by having the Electron client react to a relay-delivered push trigger and run an immediate per-account delta sync, while polling remains as a graceful fallback.

**Architecture:** A separate relay service (own repo) streaming-pulls Gmail Pub-Sub notifications and forwards a tiny `{type:'sync'}` trigger over WSS to the desktop client. This plan covers only the client (Part B): a push manager opens one authenticated WSS connection per account, calls `users.watch()` so Gmail publishes changes, and on each trigger runs a per-account sync tick that reuses the existing delta → notifier path (so desktop notification + sound + badge all fire unchanged). The relay never sees mail content — all mail flows client↔Gmail with the user's own token.

**Tech Stack:** TypeScript, Electron main process, `ws` (new dependency, WSS client), Vitest, better-sqlite3 (existing in-memory test DB helper).

## Global Constraints

- No new OAuth scope: `users.watch` is covered by the existing `gmail.modify` scope (`src/main/auth/oauth.ts:13`). Do not add scopes or trigger reconnect.
- The relay carries only the trigger signal (`{type:'sync'}`); never send or expect mail content over the WSS connection.
- Push is optional: if the relay URL / topic env vars are unset, `loadPushConfig` returns `null`, the push manager never starts, and polling continues at today's 45s cadence. Never regress non-push users to a slower interval.
- Relay URL and Pub-Sub topic come from env vars (`GMAIL_PUSH_RELAY_URL`, `GMAIL_PUSH_TOPIC`), read in the main process — not hardcoded, not `VITE_`-prefixed.
- Follow existing patterns: tests live in `tests/` (not co-located), use `openDb(':memory:')` + `upsertAccount`, and Vitest (`test`, `expect`, `vi`). GmailClient methods go through `this.request(...)`.
- Do not modify `src/main/notify.ts`. Push reuses the existing notifier via the sync loop, so sound/badge behaviour is inherited automatically.

---

### Task 1: Push config loader

Reads the relay URL and topic from env. Returns `null` when either is missing so the feature stays fully optional.

**Files:**
- Create: `src/main/push/config.ts`
- Test: `tests/push-config.test.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `interface PushConfig { relayUrl: string; topicName: string }`
  - `function loadPushConfig(env?: NodeJS.ProcessEnv): PushConfig | null`

- [ ] **Step 1: Write the failing test**

```ts
// tests/push-config.test.ts
import { expect, test } from 'vitest'
import { loadPushConfig } from '../src/main/push/config'

test('returns null when either env var is missing', () => {
  expect(loadPushConfig({})).toBeNull()
  expect(loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'wss://r' })).toBeNull()
  expect(loadPushConfig({ GMAIL_PUSH_TOPIC: 'projects/p/topics/t' })).toBeNull()
})

test('returns config when both env vars are set', () => {
  expect(
    loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'wss://r', GMAIL_PUSH_TOPIC: 'projects/p/topics/t' }),
  ).toEqual({ relayUrl: 'wss://r', topicName: 'projects/p/topics/t' })
})

test('treats blank/whitespace values as missing', () => {
  expect(loadPushConfig({ GMAIL_PUSH_RELAY_URL: '  ', GMAIL_PUSH_TOPIC: 't' })).toBeNull()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/push-config.test.ts`
Expected: FAIL — cannot find module `../src/main/push/config`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/main/push/config.ts
export interface PushConfig {
  relayUrl: string
  topicName: string
}

export function loadPushConfig(env: NodeJS.ProcessEnv = process.env): PushConfig | null {
  const relayUrl = env['GMAIL_PUSH_RELAY_URL']?.trim()
  const topicName = env['GMAIL_PUSH_TOPIC']?.trim()
  if (!relayUrl || !topicName) return null
  return { relayUrl, topicName }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/push-config.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/main/push/config.ts tests/push-config.test.ts
git commit -m "feat: add optional push config loader from env"
```

---

### Task 2: `users.watch()` / `stop()` client methods

Lets the client tell Gmail to publish mailbox changes to the Pub-Sub topic. Idempotent to call repeatedly (each call resets the ~7-day expiry).

**Files:**
- Modify: `src/main/gmail/client.ts` (add methods after `getInboxLabel()`, ~line 171)
- Test: `tests/gmail-client.test.ts` (extend)

**Interfaces:**
- Consumes: existing `GmailClient` / `this.request` (`src/main/gmail/client.ts:35`).
- Produces:
  - `watch(topicName: string, labelIds?: string[]): Promise<{ historyId: string; expiration: string }>`
  - `stopWatch(): Promise<void>`

- [ ] **Step 1: Write the failing test**

First look at `tests/gmail-client.test.ts` to match its existing mock-fetch harness (a `GmailClient` built with a fake `fetchFn` and a stub token source). Then add:

```ts
test('watch posts topicName and INBOX label filter', async () => {
  const calls: { url: string; init: RequestInit }[] = []
  const fetchFn = (async (url: string, init: RequestInit) => {
    calls.push({ url, init })
    return new Response(JSON.stringify({ historyId: '99', expiration: '1700000000000' }), { status: 200 })
  }) as unknown as typeof fetch
  const client = new GmailClient({ getAccessToken: async () => 'tok' }, fetchFn)

  const r = await client.watch('projects/p/topics/t')

  expect(r).toEqual({ historyId: '99', expiration: '1700000000000' })
  expect(calls[0].url).toBe('https://gmail.googleapis.com/gmail/v1/users/me/watch')
  expect(calls[0].init.method).toBe('POST')
  expect(JSON.parse(calls[0].init.body as string)).toEqual({
    topicName: 'projects/p/topics/t',
    labelIds: ['INBOX'],
  })
})
```

(Adapt `new GmailClient(...)` and the `Response` construction to whatever the file's existing tests already use.)

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/gmail-client.test.ts -t watch`
Expected: FAIL — `client.watch is not a function`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/main/gmail/client.ts — add after getInboxLabel()
  watch(topicName: string, labelIds: string[] = ['INBOX']): Promise<{ historyId: string; expiration: string }> {
    return this.request('POST', '/watch', { topicName, labelIds })
  }

  stopWatch(): Promise<void> {
    return this.request('POST', '/stop')
  }
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/gmail-client.test.ts -t watch`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/main/gmail/client.ts tests/gmail-client.test.ts
git commit -m "feat: add users.watch/stop to the Gmail client"
```

---

### Task 3: Notify before the full-thread refetch

Today `runDelta` fetches every changed thread sequentially and only then returns the batch for notification (`src/main/sync/delta.ts:88-114`, `src/main/sync/loop.ts:25-26`). This task makes new-inbox threads refetch first and fires a notification as soon as each new message is ready, so the first alert no longer waits behind unrelated label-only refetches.

**Files:**
- Modify: `src/main/sync/delta.ts` (`runDelta`, lines 28-115)
- Modify: `src/main/sync/loop.ts` (`syncTick`, lines 23-26 — pass the incremental callback)
- Test: `tests/delta-sync.test.ts` (extend)

**Interfaces:**
- Consumes: `NewInboxMessage` (`src/main/sync/delta.ts:9`).
- Produces (changed signature):
  - `runDelta(db, accountId, client, notify, onNewMail?: (n: NewInboxMessage) => void): Promise<NewInboxMessage[]>`
  - `runDelta` still returns the full `NewInboxMessage[]`, and additionally invokes `onNewMail` once per new message, in the order the messages are fetched (new-inbox threads first).

- [ ] **Step 1: Write the failing test**

Look at `tests/delta-sync.test.ts` for its existing `stubClient` / history-record fixtures, then add:

```ts
test('new-inbox thread is fetched first and notified incrementally', async () => {
  const db = openDb(':memory:')
  const acc = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  setHistoryId(db, acc, '1')

  const fetchOrder: string[] = []
  const client = stubClient({
    listHistory: async () => ({
      historyId: '2',
      history: [
        { id: 'h1', labelsAdded: [{ message: { id: 'm0', threadId: 'labelOnly' }, labelIds: ['IMPORTANT'] }] },
        { id: 'h2', messagesAdded: [{ message: { id: 'm1', threadId: 'newmail', labelIds: ['INBOX'] } }] },
      ],
    }),
    getThreadFull: async (id: string) => {
      fetchOrder.push(id)
      return { id, messages: [{ id: 'm1', threadId: id }] }
    },
  })

  const notified: string[] = []
  const news = await runDelta(db, acc, client, () => {}, (n) => notified.push(n.threadId))

  expect(fetchOrder[0]).toBe('newmail') // inbox thread refetched before the label-only one
  expect(notified).toEqual(['newmail']) // incremental callback fired for the new message
  expect(news.map((n) => n.threadId)).toEqual(['newmail'])
})
```

(Match the `getThreadFull` return shape to what `mapThread` expects in the file's existing tests — copy an existing fixture's message shape rather than the minimal one above if `mapThread` needs more fields.)

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/delta-sync.test.ts -t incrementally`
Expected: FAIL — `onNewMail` arg unused / fetch order wrong.

- [ ] **Step 3: Write minimal implementation**

In `src/main/sync/delta.ts`, change the signature and the refetch loop:

```ts
export async function runDelta(
  db: DB,
  accountId: number,
  client: DeltaClient,
  notify: () => void,
  onNewMail?: (n: NewInboxMessage) => void,
): Promise<NewInboxMessage[]> {
```

Replace the `for (const threadId of toRefetch)` loop (lines 88-110) so inbox-bearing threads are ordered first and each new message notifies as it is produced:

```ts
  const news: NewInboxMessage[] = []
  const inboxThreadIds = new Set(addedInbox.map((x) => x.threadId))
  const ordered = [...toRefetch].sort(
    (a, b) => Number(inboxThreadIds.has(b)) - Number(inboxThreadIds.has(a)),
  )
  for (const threadId of ordered) {
    try {
      const { thread, messages } = mapThread(await client.getThreadFull(threadId))
      upsertThread(db, accountId, thread)
      upsertMessages(db, accountId, messages)
      for (const a of addedInbox.filter((x) => x.threadId === threadId)) {
        const m = messages.find((msg) => msg.id === a.messageId)
        const item: NewInboxMessage = {
          threadId,
          messageId: a.messageId,
          from: m?.from ?? thread.participants,
          subject: m?.subject ?? thread.subject,
          snippet: thread.snippet,
        }
        news.push(item)
        onNewMail?.(item)
      }
    } catch (e) {
      if (e instanceof GmailApiError && e.status === 404) {
        deleteThreadRows(db, accountId, threadId)
      } else {
        throw e
      }
    }
  }
```

In `src/main/sync/loop.ts`, change `syncTick` (lines 23-26) to pass the incremental callback and drop the batch-only notification:

```ts
  for (const a of listAccounts(db).filter((a) => a.connectionState === 'connected')) {
    try {
      await runDelta(db, a.id, clientForAccount(a.id), () => notify(a.id), (n) => onNewMail(a.id, [n]))
    } catch (e) {
      console.warn(`[sync] delta failed for ${a.email}:`, e)
    }
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `npx vitest run tests/delta-sync.test.ts tests/sync-loop.test.ts`
Expected: PASS. If a pre-existing sync-loop test asserted a batched `onNewMail` call with more than one item, update it to expect one call per new message (the notifier dedups per thread, so behaviour is equivalent).

- [ ] **Step 5: Commit**

```bash
git add src/main/sync/delta.ts src/main/sync/loop.ts tests/delta-sync.test.ts tests/sync-loop.test.ts
git commit -m "feat: notify per new message before full-thread refetch"
```

---

### Task 4: Per-account tick with in-flight guard and pending-rerun

The interval's `deltaTickRunning` guard drops a whole tick if one is in flight (`src/main/sync/loop.ts:86`). Push triggers must not be dropped. This task adds a `tickAccount(accountId)` entry point that syncs one account, guarded per-account, and re-runs once if a trigger arrives mid-sync.

**Files:**
- Modify: `src/main/sync/loop.ts` (`SyncLoopHandle`, `startSyncLoop`)
- Test: `tests/sync-loop.test.ts` (extend)

**Interfaces:**
- Consumes: `syncTick` (unchanged), `runDelta`/`syncLabels`.
- Produces (extended `SyncLoopHandle`):
  - `tickAccount: (accountId: number) => void` — runs delta+labels for one connected account; if already running, sets a pending flag and re-runs once after the current pass completes; ignores unknown/disconnected accounts.

- [ ] **Step 1: Write the failing test**

```ts
test('tickAccount coalesces overlapping triggers into one rerun', async () => {
  const db = openDb(':memory:')
  const acc = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, acc, '1')
  // Start disconnected so startSyncLoop's immediate tick() skips this account
  // (syncTick filters to connected accounts). We connect it after construction
  // so only tickAccount drives the gated listHistory below.
  setConnectionState(db, acc, 'reconnect_needed')

  let active = 0
  let maxConcurrent = 0
  let runs = 0
  let release: () => void = () => {}
  const gate = () => new Promise<void>((r) => (release = r))

  const handle = startSyncLoop(
    { db, broadcast: () => {} } as unknown as AppContext,
    () =>
      stubClient({
        listHistory: async () => {
          runs++
          active++
          maxConcurrent = Math.max(maxConcurrent, active)
          await gate()
          active--
          return { historyId: '2', history: [] }
        },
      }),
    { onNewMail: () => {}, onSnoozeWake: () => {} },
    999_999, // long interval so the interval timer never fires during the test
  )
  clearInterval(handle.timer)
  setConnectionState(db, acc, 'connected') // now eligible for tickAccount

  handle.tickAccount(acc) // starts run #1
  handle.tickAccount(acc) // in-flight -> should queue exactly one rerun
  handle.tickAccount(acc) // still in-flight -> collapses into the same single rerun
  await Promise.resolve()
  release() // finish run #1
  await new Promise((r) => setTimeout(r, 0))
  release() // finish the single rerun
  await new Promise((r) => setTimeout(r, 0))

  expect(maxConcurrent).toBe(1) // never two deltas for one account at once
  expect(runs).toBe(2) // original + exactly one coalesced rerun
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/sync-loop.test.ts -t coalesces`
Expected: FAIL — `handle.tickAccount is not a function`.

- [ ] **Step 3: Write minimal implementation**

In `src/main/sync/loop.ts`, add a per-account sync helper reused by both `syncTick` and `tickAccount`. Add near the module state (`let deltaTickRunning`):

```ts
const accountRunning = new Set<number>()
const accountRerun = new Set<number>()
```

Add to the `SyncLoopHandle` interface:

```ts
  /** Runs delta + labels for a single account on demand (push trigger). */
  tickAccount: (accountId: number) => void
```

Inside `startSyncLoop`, before `return`, define and expose it:

```ts
  const tickAccount = (accountId: number): void => {
    const a = listAccounts(ctx.db).find((x) => x.id === accountId && x.connectionState === 'connected')
    if (!a) return
    if (accountRunning.has(accountId)) {
      accountRerun.add(accountId)
      return
    }
    accountRunning.add(accountId)
    void (async () => {
      try {
        await runDelta(
          ctx.db,
          accountId,
          clientForAccount(accountId),
          () => ctx.broadcast({ scope: 'threads', accountId }),
          (n) => hooks.onNewMail(accountId, [n]),
        )
        await syncLabels(ctx.db, accountId, clientForAccount(accountId), () =>
          ctx.broadcast({ scope: 'labels', accountId }),
        )
      } catch (e) {
        console.warn(`[push] account tick failed for ${a.email}:`, e)
      }
    })().finally(() => {
      accountRunning.delete(accountId)
      if (accountRerun.delete(accountId)) tickAccount(accountId)
    })
  }
  tick()
  return { timer: setInterval(tick, deltaMs), tickNow: tick, tickAccount }
```

Add the imports at the top if not already present: `import { runDelta } from './delta'` is already imported via the `type` import on line 6 — change it to also import the value:

```ts
import { runDelta, type DeltaClient, type NewInboxMessage } from './delta'
```

(`syncLabels` and `listAccounts` are already imported.)

- [ ] **Step 4: Run tests to verify they pass**

Run: `npx vitest run tests/sync-loop.test.ts`
Expected: PASS (existing tests + the new one).

- [ ] **Step 5: Commit**

```bash
git add src/main/sync/loop.ts tests/sync-loop.test.ts
git commit -m "feat: add guarded per-account sync tick for push triggers"
```

---

### Task 5: WSS transport interface + `ws` implementation

A thin transport seam so the push manager is testable with a fake and the real `ws` dependency stays isolated.

**Files:**
- Create: `src/main/push/transport.ts`
- Test: `tests/push-transport.test.ts`
- Modify: `package.json` (add `ws` + `@types/ws`)

**Interfaces:**
- Produces:
  - `interface PushSocket { send(data: string): void; close(): void; onOpen(cb: () => void): void; onMessage(cb: (data: string) => void): void; onClose(cb: () => void): void; onError(cb: (e: unknown) => void): void }`
  - `interface PushTransport { connect(url: string): PushSocket }`
  - `const wsTransport: PushTransport`

- [ ] **Step 1: Add the dependency**

Run: `npm install ws && npm install -D @types/ws`
Expected: `ws` in `dependencies`, `@types/ws` in `devDependencies`.

- [ ] **Step 2: Write the failing test**

The `ws` impl is thin glue; test only that `connect` returns an object satisfying the `PushSocket` shape (do not open a real socket in unit tests).

```ts
// tests/push-transport.test.ts
import { expect, test, vi } from 'vitest'

test('wsTransport.connect returns a PushSocket-shaped object', async () => {
  vi.doMock('ws', () => {
    class FakeWs {
      on() {}
      send() {}
      close() {}
    }
    return { default: FakeWs, WebSocket: FakeWs }
  })
  const { wsTransport } = await import('../src/main/push/transport')
  const sock = wsTransport.connect('wss://example')
  for (const m of ['send', 'close', 'onOpen', 'onMessage', 'onClose', 'onError'] as const) {
    expect(typeof sock[m]).toBe('function')
  }
})
```

- [ ] **Step 3: Run test to verify it fails**

Run: `npx vitest run tests/push-transport.test.ts`
Expected: FAIL — cannot find module `../src/main/push/transport`.

- [ ] **Step 4: Write minimal implementation**

```ts
// src/main/push/transport.ts
import WebSocket from 'ws'

export interface PushSocket {
  send(data: string): void
  close(): void
  onOpen(cb: () => void): void
  onMessage(cb: (data: string) => void): void
  onClose(cb: () => void): void
  onError(cb: (e: unknown) => void): void
}

export interface PushTransport {
  connect(url: string): PushSocket
}

export const wsTransport: PushTransport = {
  connect(url) {
    const ws = new WebSocket(url)
    return {
      send: (data) => ws.send(data),
      close: () => ws.close(),
      onOpen: (cb) => ws.on('open', cb),
      onMessage: (cb) => ws.on('message', (d: WebSocket.RawData) => cb(d.toString())),
      onClose: (cb) => ws.on('close', cb),
      onError: (cb) => ws.on('error', cb),
    }
  },
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run tests/push-transport.test.ts`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add src/main/push/transport.ts tests/push-transport.test.ts package.json package-lock.json
git commit -m "feat: add WSS transport seam for push"
```

---

### Task 6: Push manager (connect, auth, reconnect, trigger, watch renewal)

Owns one WSS connection per connected account: authenticates with the account's Google access token, calls `users.watch()` on connect and daily, fires an immediate catch-up sync on (re)connect, invokes `onSync(accountId)` on each `{type:'sync'}` message, and reconnects with capped exponential backoff.

**Files:**
- Create: `src/main/push/manager.ts`
- Test: `tests/push-manager.test.ts`

**Interfaces:**
- Consumes: `PushConfig` (Task 1), `PushTransport`/`PushSocket` (Task 5), `tickAccount` (Task 4).
- Produces:

```ts
export interface PushManagerDeps {
  config: PushConfig
  connectedAccountIds: () => number[]
  accessToken: (accountId: number) => Promise<string>
  armWatch: (accountId: number) => Promise<void>   // calls client.watch(config.topicName)
  onSync: (accountId: number) => void               // -> tickAccount(accountId)
  transport?: PushTransport                          // default: wsTransport
  backoffMs?: (attempt: number) => number            // default: min(30000, 1000 * 2 ** attempt)
  renewMs?: number                                   // default: 24h
  setTimer?: (fn: () => void, ms: number) => { clear: () => void } // default: setTimeout wrapper
}
export function startPushManager(deps: PushManagerDeps): { stop: () => void }
```

Wire contract (client → relay `{type:'auth', accessToken}`; relay → client `{type:'ready'}` then `{type:'sync', historyId}`). The manager keys each connection to its `accountId`, so a `sync` message maps straight to `onSync(accountId)`.

- [ ] **Step 1: Write the failing test**

```ts
// tests/push-manager.test.ts
import { expect, test, vi } from 'vitest'
import { startPushManager, type PushManagerDeps } from '../src/main/push/manager'
import type { PushSocket, PushTransport } from '../src/main/push/transport'

function fakeSocket() {
  const cbs: Record<string, ((arg?: unknown) => void)[]> = { open: [], message: [], close: [], error: [] }
  const sent: string[] = []
  const sock: PushSocket = {
    send: (d) => sent.push(d),
    close: () => cbs.close.forEach((c) => c()),
    onOpen: (c) => cbs.open.push(c),
    onMessage: (c) => cbs.message.push(c as (a?: unknown) => void),
    onClose: (c) => cbs.close.push(c),
    onError: (c) => cbs.error.push(c as (a?: unknown) => void),
  }
  return {
    sock,
    sent,
    fire: (ev: string, arg?: unknown) => cbs[ev].forEach((c) => c(arg)),
  }
}

function baseDeps(transport: PushTransport, over: Partial<PushManagerDeps> = {}): PushManagerDeps {
  return {
    config: { relayUrl: 'wss://r', topicName: 'projects/p/topics/t' },
    connectedAccountIds: () => [7],
    accessToken: async () => 'tok-7',
    armWatch: async () => {},
    onSync: () => {},
    transport,
    setTimer: (fn, _ms) => ({ clear: () => {} }), // never auto-fire timers in tests
    ...over,
  }
}

test('authenticates and arms watch on open, then routes sync to onSync', async () => {
  const f = fakeSocket()
  const transport: PushTransport = { connect: () => f.sock }
  const synced: number[] = []
  const armed: number[] = []
  const mgr = startPushManager(
    baseDeps(transport, { onSync: (id) => synced.push(id), armWatch: async (id) => void armed.push(id) }),
  )

  f.fire('open')
  await new Promise((r) => setTimeout(r, 0)) // let the async open handler resolve

  expect(JSON.parse(f.sent[0])).toEqual({ type: 'auth', accessToken: 'tok-7' })
  expect(armed).toEqual([7])
  expect(synced).toEqual([7]) // catch-up sync on connect

  f.fire('message', JSON.stringify({ type: 'sync', historyId: '42' }))
  expect(synced).toEqual([7, 7])

  mgr.stop()
})

test('reconnects with backoff after close', async () => {
  let connects = 0
  const sockets: ReturnType<typeof fakeSocket>[] = []
  const transport: PushTransport = {
    connect: () => {
      connects++
      const f = fakeSocket()
      sockets.push(f)
      return f.sock
    },
  }
  const timers: (() => void)[] = []
  const mgr = startPushManager(
    baseDeps(transport, { setTimer: (fn) => (timers.push(fn), { clear: () => {} }) }),
  )
  expect(connects).toBe(1)

  sockets[0].fire('close') // schedules a reconnect via setTimer
  expect(timers.length).toBe(1)
  timers[0]() // fire the scheduled reconnect
  expect(connects).toBe(2)

  mgr.stop()
})

test('does not connect when there are no connected accounts', () => {
  let connects = 0
  const transport: PushTransport = { connect: () => (connects++, fakeSocket().sock) }
  const mgr = startPushManager(baseDeps(transport, { connectedAccountIds: () => [] }))
  expect(connects).toBe(0)
  mgr.stop()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/push-manager.test.ts`
Expected: FAIL — cannot find module `../src/main/push/manager`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/main/push/manager.ts
import { wsTransport, type PushSocket, type PushTransport } from './transport'
import type { PushConfig } from './config'

export interface PushManagerDeps {
  config: PushConfig
  connectedAccountIds: () => number[]
  accessToken: (accountId: number) => Promise<string>
  armWatch: (accountId: number) => Promise<void>
  onSync: (accountId: number) => void
  transport?: PushTransport
  backoffMs?: (attempt: number) => number
  renewMs?: number
  setTimer?: (fn: () => void, ms: number) => { clear: () => void }
}

const DAY_MS = 24 * 60 * 60 * 1000

export function startPushManager(deps: PushManagerDeps): { stop: () => void } {
  const transport = deps.transport ?? wsTransport
  const backoffMs = deps.backoffMs ?? ((attempt) => Math.min(30_000, 1000 * 2 ** attempt))
  const renewMs = deps.renewMs ?? DAY_MS
  const setTimer = deps.setTimer ?? ((fn, ms) => { const t = setTimeout(fn, ms); return { clear: () => clearTimeout(t) } })

  let stopped = false
  const conns = new Map<number, { sock?: PushSocket; attempt: number; reconnect?: { clear: () => void } }>()

  const connect = (accountId: number): void => {
    if (stopped) return
    const state = conns.get(accountId) ?? { attempt: 0 }
    conns.set(accountId, state)
    const sock = transport.connect(deps.config.relayUrl)
    state.sock = sock

    sock.onOpen(() => {
      void (async () => {
        try {
          const token = await deps.accessToken(accountId)
          sock.send(JSON.stringify({ type: 'auth', accessToken: token }))
          await deps.armWatch(accountId)
          state.attempt = 0
          deps.onSync(accountId) // catch-up: pull anything missed while disconnected
        } catch (e) {
          console.warn(`[push] open handshake failed for account ${accountId}:`, e)
        }
      })()
    })

    sock.onMessage((data) => {
      let msg: { type?: string }
      try {
        msg = JSON.parse(data) as { type?: string }
      } catch {
        return
      }
      if (msg.type === 'sync') deps.onSync(accountId)
    })

    sock.onError((e) => console.warn(`[push] socket error for account ${accountId}:`, e))

    sock.onClose(() => {
      if (stopped) return
      const delay = backoffMs(state.attempt++)
      state.reconnect = setTimer(() => connect(accountId), delay)
    })
  }

  for (const id of deps.connectedAccountIds()) connect(id)

  const renew = setTimer(function tick() {
    if (stopped) return
    for (const id of deps.connectedAccountIds()) {
      deps.armWatch(id).catch((e) => console.warn(`[push] watch renewal failed for account ${id}:`, e))
    }
  }, renewMs)

  return {
    stop: () => {
      stopped = true
      renew.clear()
      for (const state of conns.values()) {
        state.reconnect?.clear()
        state.sock?.close()
      }
      conns.clear()
    },
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/push-manager.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/main/push/manager.ts tests/push-manager.test.ts
git commit -m "feat: add push manager with auth, reconnect and watch renewal"
```

---

### Task 7: Wire push into app startup

Start the push manager only when configured, feed it the real account/token/watch/tick functions, and choose the poll interval based on whether push is active (300s fallback with push, unchanged 45s without) — no regression for non-push users.

**Files:**
- Modify: `src/main/index.ts` (after `ctx.syncNow = syncLoop.tickNow`, ~line 155)
- Modify: `src/main/ipc.ts` (export `providerFor` so index can obtain access tokens)

**Interfaces:**
- Consumes: `loadPushConfig` (Task 1), `startPushManager` (Task 6), `startSyncLoop().tickAccount` (Task 4), `clientFor`/`providerFor` (`src/main/ipc.ts`).
- Produces: no new exports beyond making `providerFor` exported.

- [ ] **Step 1: Export `providerFor` from ipc.ts**

In `src/main/ipc.ts`, change the declaration on line 128 from `function providerFor(` to `export function providerFor(`.

- [ ] **Step 2: Set the poll interval from push presence and start the manager**

In `src/main/index.ts`, add imports near the other `./sync` / `./push` imports:

```ts
import { loadPushConfig } from './push/config'
import { startPushManager } from './push/manager'
import { clientFor, broadcast, notifyTransferDone, registerIpc, providerFor } from './ipc'
```

(Merge `providerFor` into the existing `./ipc` import on line 9 rather than adding a duplicate import line.)

Replace the `const syncLoop = startSyncLoop(...)` call (lines 145-154) so the interval depends on push config, then start the manager after `ctx.syncNow`:

```ts
    const pushConfig = loadPushConfig()
    const syncLoop = startSyncLoop(
      ctx,
      (accountId) => clientFor(ctx, accountId),
      {
        onNewMail: (accountId, news) => {
          const account = listAccounts(ctx.db).find((a) => a.id === accountId)
          if (account) notifier(account, news)
        },
        onSnoozeWake: (accountId, threadId, subject) => {
          const account = listAccounts(ctx.db).find((a) => a.id === accountId)
          if (account) notifier(account, [{ threadId, messageId: '', from: '⏰ Snoozed', subject, snippet: 'is back in your inbox' }])
        },
      },
      pushConfig ? 300_000 : 45_000, // push covers realtime; poll is only a fallback when configured
    )
    ctx.syncNow = syncLoop.tickNow
    if (pushConfig) {
      startPushManager({
        config: pushConfig,
        connectedAccountIds: () =>
          listAccounts(ctx.db).filter((a) => a.connectionState === 'connected').map((a) => a.id),
        accessToken: (accountId) => providerFor(ctx, accountId).getAccessToken(),
        armWatch: async (accountId) => {
          await clientFor(ctx, accountId).watch(pushConfig.topicName)
        },
        onSync: (accountId) => syncLoop.tickAccount(accountId),
      })
    }
```

- [ ] **Step 3: Typecheck and run the full suite**

Run: `npm run test`
Expected: PASS (no type errors, all suites green).

- [ ] **Step 4: Manual end-to-end check**

Follow the memory recipe for a native Windows run (`windows-native-run.md` / `dev-run-abi-recipe.md`). With `GMAIL_PUSH_RELAY_URL` and `GMAIL_PUSH_TOPIC` set and the relay running, send a mail to a connected account and confirm the desktop notification appears within ~3s. With the env vars unset, confirm the app still starts and polls (no push manager, 45s cadence).

- [ ] **Step 5: Commit**

```bash
git add src/main/index.ts src/main/ipc.ts
git commit -m "feat: start push manager when relay is configured"
```

---

## Notes for the relay repo (out of scope here, for reference)

The separate relay must implement the other side of the wire contract:
- Accept WSS connections; expect a first message `{type:'auth', accessToken}`.
- Verify the access token with Google (tokeninfo/userinfo), derive the verified email, map `email → socket`. Reject on failure.
- Streaming-pull the Pub-Sub subscription; on `{emailAddress, historyId}`, send `{type:'sync', historyId}` to that email's socket(s) and ack. Ack even with no connected client.
- GCP one-time setup: topic grants `roles/pubsub.publisher` to `gmail-api-push@system.gserviceaccount.com`; a pull subscription; a service account with `roles/pubsub.subscriber`.
