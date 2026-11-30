# Gmail Push Relay (Part A) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the server-side relay that receives Gmail Pub/Sub notifications and forwards a `{type:'sync'}` trigger over WSS to the matching desktop client, so new-mail notification latency drops to ~1–3s.

**Architecture:** A single-instance Node/TypeScript service. It streaming-pulls one shared Pub/Sub subscription and runs a WSS server. Each client connects, sends a Google access token, and the relay verifies it (tokeninfo + allowlist) and maps `email → socket`. On each Pub/Sub notification it fans out `{type:'sync'}` to that email's sockets. It never touches mail content and never stores tokens. TLS + routing are handled by the host's existing mothership Traefik via container labels; the relay speaks plain `ws://` internally.

**Tech Stack:** Node 20, TypeScript (CommonJS output), `ws` (WSS server), `@google-cloud/pubsub` (streaming pull), global `fetch` (Google tokeninfo), Vitest. Docker + docker-compose attaching to an existing Traefik network.

**This is a NEW, separate git repository** named `gmail-push-relay`. All paths below are relative to that repo's root. This plan document lives in the `gmail-native` repo for reference; the code it describes does not.

## Global Constraints

- **Node 20+**, TypeScript compiled to **CommonJS** (`module: commonjs`, `moduleResolution: node`) — no `.js` import suffixes needed.
- **No mail content, ever.** The relay carries only `{type:'sync', historyId}`. It never calls the Gmail API and never stores access tokens beyond the synchronous verification call.
- **Ack every Pub/Sub message unconditionally** — even when no client is connected and even on malformed payloads — so the subscription never backs up. A poison message must not wedge the stream.
- **Wire protocol is fixed by the shipped client** (`gmail-native` `src/main/push/manager.ts`). Do not change frame shapes:
  - Client → relay, first frame only: `{type:'auth', accessToken:'<google token>'}`.
  - Relay → client: `{type:'ready'}` on accept; close code `4401` (invalid token) / `4403` (not on allowlist) / `4400` (malformed or non-auth first frame) on reject; `{type:'sync', historyId:'<string>'}` on mailbox change.
  - The client ignores `historyId` and does not block on `ready`; still send both.
- **Auth gate:** verify via Google tokeninfo (`email_verified` true + non-empty `email`) **and** require the normalised email be in `ALLOWED_EMAILS`.
- **Routing table is `email → Set<socket>`** (an account may connect from multiple machines); email keys are lower-cased.
- **Tests live in `test/`** (not co-located), use Vitest (`test`, `expect`, `vi`), and inject all I/O dependencies (fetch, pubsub client, timers) so no unit test touches the network.
- **Config via env, validated once at startup, fail fast.** No secrets in logs.
- **Container runs as non-root.** Deploy is a standalone-tools project on the am-dev-mothership host: image built on the host, attached to the external `dev-network`, routed by Traefik labels. Traefik serves TLS from its host-configured **file-provider** cert (`tls=true`, no ACME resolver); the relay owns no certs. Production domain only — `*.abovodevsites.nl` is local dev.

---

### Task 1: Project scaffold + config loader

Stand up the repo and implement the env loader — the first testable deliverable. Scaffolding (package.json, tsconfig, vitest) is folded in here because Task 2's test run needs it.

**Files:**
- Create: `package.json`, `tsconfig.json`, `.gitignore`
- Create: `src/config.ts`
- Test: `test/config.test.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `interface RelayConfig { port: number; subscription: string; allowedEmails: Set<string>; relayDomain: string; tokeninfoUrl: string; heartbeatMs: number }`
  - `function loadConfig(env?: NodeJS.ProcessEnv): RelayConfig`

- [ ] **Step 1: Create the scaffold files**

`package.json`:

```json
{
  "name": "gmail-push-relay",
  "version": "0.1.0",
  "private": true,
  "scripts": {
    "build": "tsc -p tsconfig.json",
    "start": "node dist/index.js",
    "dev": "tsx watch src/index.ts",
    "test": "vitest run",
    "typecheck": "tsc --noEmit"
  },
  "dependencies": {
    "@google-cloud/pubsub": "^4.9.0",
    "ws": "^8.18.0"
  },
  "devDependencies": {
    "@types/node": "^20.14.0",
    "@types/ws": "^8.5.10",
    "tsx": "^4.16.0",
    "typescript": "^5.5.0",
    "vitest": "^2.0.0"
  }
}
```

`tsconfig.json`:

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "commonjs",
    "moduleResolution": "node",
    "lib": ["ES2022"],
    "types": ["node"],
    "outDir": "dist",
    "rootDir": "src",
    "strict": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "resolveJsonModule": true
  },
  "include": ["src"]
}
```

`.gitignore`:

```
node_modules/
dist/
.env
secrets/
```

Then run `npm install`.

- [ ] **Step 2: Write the failing test**

```ts
// test/config.test.ts
import { expect, test } from 'vitest'
import { loadConfig } from '../src/config'

const base = {
  PUBSUB_SUBSCRIPTION: 'sub',
  ALLOWED_EMAILS: 'A@x.com, b@x.com',
  GOOGLE_APPLICATION_CREDENTIALS: '/k.json',
}

test('throws when a required var is missing', () => {
  expect(() => loadConfig({})).toThrow(/PUBSUB_SUBSCRIPTION/)
  expect(() => loadConfig({ ...base, ALLOWED_EMAILS: '' })).toThrow(/ALLOWED_EMAILS/)
})

test('parses and normalises the allowlist and defaults', () => {
  const c = loadConfig(base)
  expect(c.subscription).toBe('sub')
  expect([...c.allowedEmails]).toEqual(['a@x.com', 'b@x.com'])
  expect(c.port).toBe(8080)
  expect(c.heartbeatMs).toBe(30000)
  expect(c.tokeninfoUrl).toBe('https://oauth2.googleapis.com/tokeninfo')
})

test('respects overrides', () => {
  const c = loadConfig({ ...base, PORT: '9000', HEARTBEAT_MS: '5000', TOKENINFO_URL: 'https://ti' })
  expect(c.port).toBe(9000)
  expect(c.heartbeatMs).toBe(5000)
  expect(c.tokeninfoUrl).toBe('https://ti')
})
```

- [ ] **Step 3: Run test to verify it fails**

Run: `npx vitest run test/config.test.ts`
Expected: FAIL — cannot find module `../src/config`.

- [ ] **Step 4: Write minimal implementation**

```ts
// src/config.ts
export interface RelayConfig {
  port: number
  subscription: string
  allowedEmails: Set<string>
  relayDomain: string
  tokeninfoUrl: string
  heartbeatMs: number
}

const DEFAULT_TOKENINFO = 'https://oauth2.googleapis.com/tokeninfo'

export function loadConfig(env: NodeJS.ProcessEnv = process.env): RelayConfig {
  const subscription = env.PUBSUB_SUBSCRIPTION?.trim()
  const allowedRaw = env.ALLOWED_EMAILS?.trim()
  const credentials = env.GOOGLE_APPLICATION_CREDENTIALS?.trim()

  const missing: string[] = []
  if (!subscription) missing.push('PUBSUB_SUBSCRIPTION')
  if (!allowedRaw) missing.push('ALLOWED_EMAILS')
  if (!credentials) missing.push('GOOGLE_APPLICATION_CREDENTIALS')
  if (missing.length) throw new Error(`Missing required env vars: ${missing.join(', ')}`)

  const allowedEmails = new Set(
    allowedRaw!
      .split(',')
      .map((e) => e.trim().toLowerCase())
      .filter(Boolean),
  )
  if (allowedEmails.size === 0) throw new Error('ALLOWED_EMAILS must contain at least one address')

  return {
    port: Number(env.PORT?.trim() || '8080'),
    subscription: subscription!,
    allowedEmails,
    relayDomain: env.RELAY_DOMAIN?.trim() || '',
    tokeninfoUrl: env.TOKENINFO_URL?.trim() || DEFAULT_TOKENINFO,
    heartbeatMs: Number(env.HEARTBEAT_MS?.trim() || '30000'),
  }
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run test/config.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 6: Commit**

```bash
git init
git add package.json package-lock.json tsconfig.json .gitignore src/config.ts test/config.test.ts
git commit -m "feat: scaffold relay repo and add env config loader"
```

---

### Task 2: Routing registry

Pure in-memory `email → Set<socket>` table. No I/O, no timers.

**Files:**
- Create: `src/registry.ts`
- Test: `test/registry.test.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `interface Sink { send(data: string): void; close(code?: number): void }`
  - `class Registry<S extends Sink = Sink>` with `add(email: string, socket: S): void`, `remove(socket: S): void`, `socketsFor(email: string): S[]`, `size(): number`

- [ ] **Step 1: Write the failing test**

```ts
// test/registry.test.ts
import { expect, test } from 'vitest'
import { Registry } from '../src/registry'

const sink = () => ({ send() {}, close() {} })

test('routes only to sockets for the given email (case-insensitive)', () => {
  const r = new Registry()
  const a1 = sink(), a2 = sink(), b1 = sink()
  r.add('a@x.com', a1)
  r.add('A@x.com', a2)
  r.add('b@x.com', b1)
  expect(new Set(r.socketsFor('A@X.com'))).toEqual(new Set([a1, a2]))
  expect(r.socketsFor('b@x.com')).toEqual([b1])
  expect(r.socketsFor('nobody@x.com')).toEqual([])
})

test('remove drops the socket and cleans up empty sets', () => {
  const r = new Registry()
  const a = sink()
  r.add('a@x.com', a)
  expect(r.size()).toBe(1)
  r.remove(a)
  expect(r.size()).toBe(0)
  expect(r.socketsFor('a@x.com')).toEqual([])
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run test/registry.test.ts`
Expected: FAIL — cannot find module `../src/registry`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/registry.ts
export interface Sink {
  send(data: string): void
  close(code?: number): void
}

export class Registry<S extends Sink = Sink> {
  private byEmail = new Map<string, Set<S>>()

  add(email: string, socket: S): void {
    const key = email.toLowerCase()
    let set = this.byEmail.get(key)
    if (!set) {
      set = new Set<S>()
      this.byEmail.set(key, set)
    }
    set.add(socket)
  }

  remove(socket: S): void {
    for (const [key, set] of this.byEmail) {
      if (set.delete(socket) && set.size === 0) this.byEmail.delete(key)
    }
  }

  socketsFor(email: string): S[] {
    const set = this.byEmail.get(email.toLowerCase())
    return set ? [...set] : []
  }

  size(): number {
    let n = 0
    for (const set of this.byEmail.values()) n += set.size
    return n
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run test/registry.test.ts`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add src/registry.ts test/registry.test.ts
git commit -m "feat: add in-memory email to socket routing registry"
```

---

### Task 3: Token verification + allowlist

`verifyToken` calls Google tokeninfo (injectable fetch), requires a verified email, and checks the allowlist. Distinguishes "bad token" from "not allowed" so the server picks the right close code.

**Files:**
- Create: `src/auth.ts`
- Test: `test/auth.test.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `type AuthResult = { ok: true; email: string } | { ok: false; reason: 'invalid_token' | 'not_allowed' }`
  - `interface AuthDeps { tokeninfoUrl: string; allowedEmails: Set<string>; fetch?: typeof fetch }`
  - `function verifyToken(accessToken: string, deps: AuthDeps): Promise<AuthResult>`

- [ ] **Step 1: Write the failing test**

```ts
// test/auth.test.ts
import { expect, test } from 'vitest'
import { verifyToken } from '../src/auth'

const allow = new Set(['a@x.com'])
const fakeFetch = (status: number, body: unknown) =>
  (async () => ({ ok: status >= 200 && status < 300, status, json: async () => body })) as unknown as typeof fetch
const deps = (fetch: typeof fetch) => ({ tokeninfoUrl: 'https://ti', allowedEmails: allow, fetch })

test('accepts a verified, allowlisted email', async () => {
  const r = await verifyToken('t', deps(fakeFetch(200, { email: 'a@x.com', email_verified: 'true' })))
  expect(r).toEqual({ ok: true, email: 'a@x.com' })
})

test('normalises case and whitespace before the allowlist check', async () => {
  const r = await verifyToken('t', deps(fakeFetch(200, { email: ' A@X.com ', email_verified: true })))
  expect(r).toEqual({ ok: true, email: 'a@x.com' })
})

test('rejects an unverified email as invalid_token', async () => {
  const r = await verifyToken('t', deps(fakeFetch(200, { email: 'a@x.com', email_verified: 'false' })))
  expect(r).toEqual({ ok: false, reason: 'invalid_token' })
})

test('rejects a non-200 tokeninfo response as invalid_token', async () => {
  const r = await verifyToken('t', deps(fakeFetch(401, {})))
  expect(r).toEqual({ ok: false, reason: 'invalid_token' })
})

test('rejects a non-allowlisted email as not_allowed', async () => {
  const r = await verifyToken('t', deps(fakeFetch(200, { email: 'z@x.com', email_verified: true })))
  expect(r).toEqual({ ok: false, reason: 'not_allowed' })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run test/auth.test.ts`
Expected: FAIL — cannot find module `../src/auth`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/auth.ts
export type AuthResult =
  | { ok: true; email: string }
  | { ok: false; reason: 'invalid_token' | 'not_allowed' }

export interface AuthDeps {
  tokeninfoUrl: string
  allowedEmails: Set<string>
  fetch?: typeof fetch
}

interface TokenInfo {
  email?: string
  email_verified?: string | boolean
}

export async function verifyToken(accessToken: string, deps: AuthDeps): Promise<AuthResult> {
  const doFetch = deps.fetch ?? fetch
  let res: Response
  try {
    const url = `${deps.tokeninfoUrl}?access_token=${encodeURIComponent(accessToken)}`
    res = await doFetch(url)
  } catch {
    return { ok: false, reason: 'invalid_token' }
  }
  if (!res.ok) return { ok: false, reason: 'invalid_token' }

  let body: TokenInfo
  try {
    body = (await res.json()) as TokenInfo
  } catch {
    return { ok: false, reason: 'invalid_token' }
  }

  const verified = body.email_verified === true || body.email_verified === 'true'
  const email = body.email?.trim().toLowerCase()
  if (!verified || !email) return { ok: false, reason: 'invalid_token' }
  if (!deps.allowedEmails.has(email)) return { ok: false, reason: 'not_allowed' }
  return { ok: true, email }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run test/auth.test.ts`
Expected: PASS (5 tests).

- [ ] **Step 5: Commit**

```bash
git add src/auth.ts test/auth.test.ts
git commit -m "feat: verify google access tokens against tokeninfo and allowlist"
```

---

### Task 4: Pub/Sub streaming subscriber

Subscribe to the pull subscription, decode `{emailAddress, historyId}`, invoke the callback, and ack every message. The pubsub client is injected so tests use a fake.

**Files:**
- Create: `src/pubsub.ts`
- Test: `test/pubsub.test.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `interface Notification { emailAddress: string; historyId: string }`
  - `interface PubsubMessage { data: Buffer | Uint8Array; ack(): void }`
  - `interface Subscription { on(event: 'message', h: (m: PubsubMessage) => void): void; on(event: 'error', h: (e: unknown) => void): void; removeAllListeners(): void; close(): Promise<void> }`
  - `interface PubsubClientLike { subscription(name: string): Subscription }`
  - `interface Subscriber { stop: () => Promise<void> }`
  - `function startSubscriber(client: PubsubClientLike, subscriptionName: string, onNotification: (n: Notification) => void, log?: (msg: string, extra?: unknown) => void): Subscriber`

- [ ] **Step 1: Write the failing test**

```ts
// test/pubsub.test.ts
import { expect, test, vi } from 'vitest'
import { startSubscriber } from '../src/pubsub'

function fakeClient() {
  const handlers: Record<string, (arg: unknown) => void> = {}
  const sub = {
    on: (ev: string, h: (arg: unknown) => void) => { handlers[ev] = h },
    removeAllListeners: vi.fn(),
    close: vi.fn(async () => {}),
  }
  return {
    client: { subscription: () => sub },
    sub,
    emit: (ev: string, arg: unknown) => handlers[ev]?.(arg),
  }
}
const msg = (obj: unknown) => ({ data: Buffer.from(JSON.stringify(obj)), ack: vi.fn() })

test('decodes a notification, invokes the callback, and acks', () => {
  const f = fakeClient()
  const onN = vi.fn()
  startSubscriber(f.client as never, 'sub', onN)
  const m = msg({ emailAddress: 'a@x.com', historyId: 123 })
  f.emit('message', m)
  expect(onN).toHaveBeenCalledWith({ emailAddress: 'a@x.com', historyId: '123' })
  expect(m.ack).toHaveBeenCalled()
})

test('acks and skips malformed payloads without calling back', () => {
  const f = fakeClient()
  const onN = vi.fn()
  startSubscriber(f.client as never, 'sub', onN)
  const bad = { data: Buffer.from('not json'), ack: vi.fn() }
  f.emit('message', bad)
  expect(onN).not.toHaveBeenCalled()
  expect(bad.ack).toHaveBeenCalled()
})

test('stop removes listeners and closes the subscription', async () => {
  const f = fakeClient()
  const s = startSubscriber(f.client as never, 'sub', vi.fn())
  await s.stop()
  expect(f.sub.removeAllListeners).toHaveBeenCalled()
  expect(f.sub.close).toHaveBeenCalled()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run test/pubsub.test.ts`
Expected: FAIL — cannot find module `../src/pubsub`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/pubsub.ts
export interface Notification {
  emailAddress: string
  historyId: string
}

export interface PubsubMessage {
  data: Buffer | Uint8Array
  ack(): void
}

export interface Subscription {
  on(event: 'message', handler: (m: PubsubMessage) => void): void
  on(event: 'error', handler: (e: unknown) => void): void
  removeAllListeners(): void
  close(): Promise<void>
}

export interface PubsubClientLike {
  subscription(name: string): Subscription
}

export interface Subscriber {
  stop: () => Promise<void>
}

export function startSubscriber(
  client: PubsubClientLike,
  subscriptionName: string,
  onNotification: (n: Notification) => void,
  log: (msg: string, extra?: unknown) => void = () => {},
): Subscriber {
  const sub = client.subscription(subscriptionName)

  sub.on('message', (m) => {
    try {
      const parsed = JSON.parse(Buffer.from(m.data).toString('utf8')) as Partial<Notification>
      if (parsed.emailAddress && parsed.historyId != null) {
        onNotification({ emailAddress: parsed.emailAddress, historyId: String(parsed.historyId) })
      } else {
        log('[pubsub] message missing fields, acking', parsed)
      }
    } catch (e) {
      log('[pubsub] malformed message, acking', e)
    } finally {
      m.ack()
    }
  })

  sub.on('error', (e) => log('[pubsub] stream error', e))

  return {
    stop: async () => {
      sub.removeAllListeners()
      await sub.close()
    },
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run test/pubsub.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/pubsub.ts test/pubsub.test.ts
git commit -m "feat: add pub/sub streaming subscriber with ack-always semantics"
```

---

### Task 5: Connection protocol handler

The per-connection state machine, decoupled from `ws` so it is unit-testable against a fake socket. Enforces first-frame-must-be-auth, verifies, registers, and picks close codes.

**Files:**
- Create: `src/connection.ts`
- Test: `test/connection.test.ts`

**Interfaces:**
- Consumes: `Registry`, `Sink` (Task 2); `AuthResult` (Task 3).
- Produces:
  - `interface Socket extends Sink { onMessage(cb: (data: string) => void): void; onClose(cb: () => void): void }`
  - `interface HandleConnectionDeps { registry: Registry<Socket>; verify: (accessToken: string) => Promise<AuthResult>; log?: (msg: string, extra?: unknown) => void }`
  - `function handleConnection(socket: Socket, deps: HandleConnectionDeps): void`
  - close-code constants: `CLOSE_BAD_FRAME = 4400`, `CLOSE_INVALID_TOKEN = 4401`, `CLOSE_NOT_ALLOWED = 4403`

- [ ] **Step 1: Write the failing test**

```ts
// test/connection.test.ts
import { expect, test, vi } from 'vitest'
import { handleConnection } from '../src/connection'
import { Registry } from '../src/registry'
import type { AuthResult } from '../src/auth'

function makeSocket() {
  const sent: string[] = []
  const state = { closedWith: undefined as number | undefined }
  let msgCb: (d: string) => void = () => {}
  let closeCb: () => void = () => {}
  const socket = {
    send: (d: string) => sent.push(d),
    close: (code?: number) => { state.closedWith = code },
    onMessage: (cb: (d: string) => void) => { msgCb = cb },
    onClose: (cb: () => void) => { closeCb = cb },
  }
  return { socket, sent, state, emit: (d: string) => msgCb(d), emitClose: () => closeCb() }
}
const verifyOk = (email: string) => vi.fn(async (): Promise<AuthResult> => ({ ok: true, email }))

test('accepts a valid auth frame, registers, and sends ready', async () => {
  const registry = new Registry()
  const s = makeSocket()
  handleConnection(s.socket, { registry, verify: verifyOk('a@x.com') })
  s.emit(JSON.stringify({ type: 'auth', accessToken: 'tok' }))
  await vi.waitFor(() => expect(s.sent).toContain(JSON.stringify({ type: 'ready' })))
  expect(registry.socketsFor('a@x.com')).toContain(s.socket)
})

test('closes 4403 when the email is not allowed', async () => {
  const s = makeSocket()
  const verify = vi.fn(async (): Promise<AuthResult> => ({ ok: false, reason: 'not_allowed' }))
  handleConnection(s.socket, { registry: new Registry(), verify })
  s.emit(JSON.stringify({ type: 'auth', accessToken: 'tok' }))
  await vi.waitFor(() => expect(s.state.closedWith).toBe(4403))
})

test('closes 4401 when the token is invalid', async () => {
  const s = makeSocket()
  const verify = vi.fn(async (): Promise<AuthResult> => ({ ok: false, reason: 'invalid_token' }))
  handleConnection(s.socket, { registry: new Registry(), verify })
  s.emit(JSON.stringify({ type: 'auth', accessToken: 'tok' }))
  await vi.waitFor(() => expect(s.state.closedWith).toBe(4401))
})

test('closes 4400 on a malformed or non-auth first frame', () => {
  const s1 = makeSocket()
  handleConnection(s1.socket, { registry: new Registry(), verify: vi.fn() })
  s1.emit('not json')
  expect(s1.state.closedWith).toBe(4400)

  const s2 = makeSocket()
  handleConnection(s2.socket, { registry: new Registry(), verify: vi.fn() })
  s2.emit(JSON.stringify({ type: 'hello' }))
  expect(s2.state.closedWith).toBe(4400)
})

test('removes the socket from the registry on close', async () => {
  const registry = new Registry()
  const s = makeSocket()
  handleConnection(s.socket, { registry, verify: verifyOk('a@x.com') })
  s.emit(JSON.stringify({ type: 'auth', accessToken: 'tok' }))
  await vi.waitFor(() => expect(registry.size()).toBe(1))
  s.emitClose()
  expect(registry.size()).toBe(0)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run test/connection.test.ts`
Expected: FAIL — cannot find module `../src/connection`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/connection.ts
import type { AuthResult } from './auth'
import type { Registry, Sink } from './registry'

export const CLOSE_BAD_FRAME = 4400
export const CLOSE_INVALID_TOKEN = 4401
export const CLOSE_NOT_ALLOWED = 4403

export interface Socket extends Sink {
  onMessage(cb: (data: string) => void): void
  onClose(cb: () => void): void
}

export interface HandleConnectionDeps {
  registry: Registry<Socket>
  verify: (accessToken: string) => Promise<AuthResult>
  log?: (msg: string, extra?: unknown) => void
}

export function handleConnection(socket: Socket, deps: HandleConnectionDeps): void {
  let authed = false
  socket.onClose(() => deps.registry.remove(socket))

  socket.onMessage((data) => {
    if (authed) return // the client sends nothing after auth; ignore any further frames

    let msg: { type?: string; accessToken?: string }
    try {
      msg = JSON.parse(data)
    } catch {
      socket.close(CLOSE_BAD_FRAME)
      return
    }
    if (msg.type !== 'auth' || typeof msg.accessToken !== 'string') {
      socket.close(CLOSE_BAD_FRAME)
      return
    }

    void deps.verify(msg.accessToken).then((result) => {
      if (!result.ok) {
        socket.close(result.reason === 'not_allowed' ? CLOSE_NOT_ALLOWED : CLOSE_INVALID_TOKEN)
        return
      }
      authed = true
      deps.registry.add(result.email, socket)
      socket.send(JSON.stringify({ type: 'ready' }))
      deps.log?.('[auth] accepted', result.email)
    })
  })
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run test/connection.test.ts`
Expected: PASS (5 tests).

- [ ] **Step 5: Commit**

```bash
git add src/connection.ts test/connection.test.ts
git commit -m "feat: add connection protocol handler with auth handshake and close codes"
```

---

### Task 6: WSS server (ws wiring, heartbeat, health, broadcast)

Wires an HTTP server (WebSocket upgrade + `/healthz`) to the connection handler, runs the heartbeat, and exposes `broadcastSync`. The heartbeat sweep is a pure function so it is unit-tested; the wiring is exercised by an integration test over a real `ws` connection.

**Files:**
- Create: `src/server.ts`
- Test: `test/server.test.ts`

**Interfaces:**
- Consumes: `Registry`, `handleConnection`, `Socket` (Tasks 2/5); `AuthResult` (Task 3).
- Produces:
  - `function heartbeatSweep(clients: Iterable<WebSocket>, alive: WeakMap<WebSocket, boolean>, ping: (ws: WebSocket) => void, terminate: (ws: WebSocket) => void): void`
  - `interface RelayServerDeps { port: number; heartbeatMs: number; verify: (accessToken: string) => Promise<AuthResult>; log?: (msg: string, extra?: unknown) => void }`
  - `interface RelayServer { listening: Promise<number>; broadcastSync(email: string, historyId: string): void; connectionCount(): number; close(): Promise<void> }`
  - `function createRelayServer(deps: RelayServerDeps): RelayServer`

- [ ] **Step 1: Write the failing test**

```ts
// test/server.test.ts
import { afterEach, expect, test, vi } from 'vitest'
import { WebSocket } from 'ws'
import { createRelayServer, heartbeatSweep, type RelayServer } from '../src/server'
import type { AuthResult } from '../src/auth'

let server: RelayServer | undefined
afterEach(async () => {
  await server?.close()
  server = undefined
})

const open = (ws: WebSocket) => new Promise<void>((r) => ws.on('open', () => r()))

test('heartbeat terminates sockets that did not pong and pings the rest', () => {
  const a = {} as WebSocket, b = {} as WebSocket
  const alive = new WeakMap<WebSocket, boolean>([[a, true], [b, false]])
  const pinged: WebSocket[] = [], killed: WebSocket[] = []
  heartbeatSweep([a, b], alive, (w) => pinged.push(w), (w) => killed.push(w))
  expect(killed).toEqual([b])
  expect(pinged).toEqual([a])
  expect(alive.get(a)).toBe(false)
})

test('GET /healthz returns 200', async () => {
  server = createRelayServer({ port: 0, heartbeatMs: 60_000, verify: async () => ({ ok: false, reason: 'invalid_token' }) })
  const port = await server.listening
  const res = await fetch(`http://localhost:${port}/healthz`)
  expect(res.status).toBe(200)
})

test('accepts a valid auth and delivers a sync broadcast to that email only', async () => {
  server = createRelayServer({ port: 0, heartbeatMs: 60_000, verify: async () => ({ ok: true, email: 'a@x.com' }) })
  const port = await server.listening
  const ws = new WebSocket(`ws://localhost:${port}`)
  const messages: unknown[] = []
  ws.on('message', (d) => messages.push(JSON.parse(d.toString())))
  await open(ws)
  ws.send(JSON.stringify({ type: 'auth', accessToken: 'tok' }))
  await vi.waitFor(() => expect(messages).toContainEqual({ type: 'ready' }))
  server.broadcastSync('b@x.com', '1') // different email — must NOT arrive
  server.broadcastSync('a@x.com', '42')
  await vi.waitFor(() => expect(messages).toContainEqual({ type: 'sync', historyId: '42' }))
  expect(messages).not.toContainEqual({ type: 'sync', historyId: '1' })
  ws.close()
})

test('closes with 4401 when verify rejects the token', async () => {
  server = createRelayServer({ port: 0, heartbeatMs: 60_000, verify: async () => ({ ok: false, reason: 'invalid_token' }) })
  const port = await server.listening
  const ws = new WebSocket(`ws://localhost:${port}`)
  await open(ws)
  const closed = new Promise<number>((resolve) => ws.on('close', (c) => resolve(c)))
  ws.send(JSON.stringify({ type: 'auth', accessToken: 'x' }))
  expect(await closed).toBe(4401)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run test/server.test.ts`
Expected: FAIL — cannot find module `../src/server`.

- [ ] **Step 3: Write minimal implementation**

```ts
// src/server.ts
import { createServer } from 'node:http'
import { WebSocket, WebSocketServer } from 'ws'
import type { AuthResult } from './auth'
import { handleConnection, type Socket } from './connection'
import { Registry } from './registry'

export function heartbeatSweep(
  clients: Iterable<WebSocket>,
  alive: WeakMap<WebSocket, boolean>,
  ping: (ws: WebSocket) => void,
  terminate: (ws: WebSocket) => void,
): void {
  for (const ws of clients) {
    if (alive.get(ws) === false) {
      terminate(ws)
      continue
    }
    alive.set(ws, false)
    ping(ws)
  }
}

export interface RelayServerDeps {
  port: number
  heartbeatMs: number
  verify: (accessToken: string) => Promise<AuthResult>
  log?: (msg: string, extra?: unknown) => void
}

export interface RelayServer {
  listening: Promise<number>
  broadcastSync(email: string, historyId: string): void
  connectionCount(): number
  close(): Promise<void>
}

export function createRelayServer(deps: RelayServerDeps): RelayServer {
  const registry = new Registry<Socket>()
  const alive = new WeakMap<WebSocket, boolean>()

  const httpServer = createServer((req, res) => {
    if (req.url === '/healthz') {
      res.writeHead(200, { 'content-type': 'text/plain' })
      res.end('ok')
      return
    }
    res.writeHead(404)
    res.end()
  })

  const wss = new WebSocketServer({ server: httpServer })
  wss.on('connection', (ws) => {
    alive.set(ws, true)
    ws.on('pong', () => alive.set(ws, true))
    const socket: Socket = {
      send: (d) => ws.send(d),
      close: (code) => ws.close(code),
      onMessage: (cb) => ws.on('message', (raw) => cb(raw.toString())),
      onClose: (cb) => ws.on('close', cb),
    }
    handleConnection(socket, { registry, verify: deps.verify, log: deps.log })
  })

  const heartbeat = setInterval(() => {
    heartbeatSweep(
      wss.clients,
      alive,
      (ws) => ws.ping(),
      (ws) => ws.terminate(),
    )
  }, deps.heartbeatMs)
  heartbeat.unref?.()

  const listening = new Promise<number>((resolve) => {
    httpServer.listen(deps.port, () => {
      const addr = httpServer.address()
      resolve(typeof addr === 'object' && addr ? addr.port : deps.port)
    })
  })

  return {
    listening,
    broadcastSync: (email, historyId) => {
      const frame = JSON.stringify({ type: 'sync', historyId })
      for (const s of registry.socketsFor(email)) s.send(frame)
    },
    connectionCount: () => registry.size(),
    close: async () => {
      clearInterval(heartbeat)
      for (const ws of wss.clients) ws.close(1001)
      await new Promise<void>((r) => wss.close(() => r()))
      await new Promise<void>((r) => httpServer.close(() => r()))
    },
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run test/server.test.ts`
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add src/server.ts test/server.test.ts
git commit -m "feat: add wss server with heartbeat, health check and sync broadcast"
```

---

### Task 7: Composition root + graceful shutdown

Wire config → server → pubsub subscriber, and handle SIGTERM/SIGINT. Verified by building and by running with missing env (must fail fast) — a composition root is not unit-tested.

**Files:**
- Create: `src/index.ts`
- Modify: `package.json` (already has `build`/`start`; no change needed if Task 1 used the block above)

**Interfaces:**
- Consumes: `loadConfig` (Task 1), `verifyToken` (Task 3), `createRelayServer` (Task 6), `startSubscriber` (Task 4).
- Produces: the runnable entrypoint `dist/index.js`.

- [ ] **Step 1: Write the entrypoint**

```ts
// src/index.ts
import { PubSub } from '@google-cloud/pubsub'
import { verifyToken } from './auth'
import { loadConfig } from './config'
import { startSubscriber } from './pubsub'
import { createRelayServer } from './server'

const log = (msg: string, extra?: unknown): void => {
  if (extra !== undefined) console.log(msg, extra)
  else console.log(msg)
}

async function main(): Promise<void> {
  const config = loadConfig()
  log(
    `[relay] starting on port ${config.port}, subscription "${config.subscription}", ` +
      `${config.allowedEmails.size} allowed email(s)`,
  )

  const server = createRelayServer({
    port: config.port,
    heartbeatMs: config.heartbeatMs,
    verify: (token) =>
      verifyToken(token, { tokeninfoUrl: config.tokeninfoUrl, allowedEmails: config.allowedEmails }),
    log,
  })
  await server.listening

  const pubsub = new PubSub()
  const subscriber = startSubscriber(
    pubsub,
    config.subscription,
    ({ emailAddress, historyId }) => {
      log(`[relay] notification for ${emailAddress} -> ${server.connectionCount()} socket(s)`)
      server.broadcastSync(emailAddress, historyId)
    },
    log,
  )

  const shutdown = async (sig: string): Promise<void> => {
    log(`[relay] ${sig} received, shutting down`)
    await subscriber.stop().catch((e) => log('[relay] subscriber stop error', e))
    await server.close().catch((e) => log('[relay] server close error', e))
    process.exit(0)
  }
  process.on('SIGTERM', () => void shutdown('SIGTERM'))
  process.on('SIGINT', () => void shutdown('SIGINT'))
}

main().catch((e) => {
  console.error('[relay] fatal', e)
  process.exit(1)
})
```

- [ ] **Step 2: Verify the build compiles**

Run: `npm run build`
Expected: exits 0; `dist/index.js` exists.

- [ ] **Step 3: Verify fail-fast on missing config**

Run: `env -i PATH="$PATH" node dist/index.js; echo "exit=$?"`
Expected: prints `[relay] fatal Error: Missing required env vars: PUBSUB_SUBSCRIPTION, ALLOWED_EMAILS, GOOGLE_APPLICATION_CREDENTIALS` and `exit=1`.

- [ ] **Step 4: Run the full test suite**

Run: `npm test`
Expected: all suites PASS (config, registry, auth, pubsub, connection, server).

- [ ] **Step 5: Commit**

```bash
git add src/index.ts
git commit -m "feat: wire composition root with graceful shutdown"
```

---

### Task 8: Docker image + am-dev-mothership deploy (dev-network + Traefik) + docs

Package the service and deploy it as a **standalone-tools project on the am-dev-mothership host**: build the image on the host, attach to the external `dev-network`, and route via Traefik labels. TLS is served by the host's Traefik **file-provider** cert (`tls=true`, **no ACME/certresolver** — the mothership loads a cert file, see `dev-infra/docker/dynamic.yml`). No unit test — verification is a clean `docker build` and a valid `docker compose config`.

This follows `dev-infra/docker/templates/standalone-tools` with **two deliberate deviations**, because the relay is a long-lived public service, not a dev shell:
1. The container **runs the relay** (`build:` our image + its `CMD`) instead of `image: playwright` + `sleep infinity`.
2. It **adds Traefik labels** so it gets a domain — exactly how the mothership's own `pma`/`mailpit` tools are routed. `PROJECT_TYPE="tool"` still applies (node-only, no Apache vhost; `bin/rebuild` skips it), and routing is done by Traefik labels, not Apache.

**Deploy prerequisite (outside this repo):** `*.abovodevsites.nl` is **local-dev only**. The production host must (a) have DNS for the chosen `RELAY_DOMAIN` pointing at it, and (b) have its Traefik serve a **publicly-trusted** cert for that domain (same file-provider mechanism as the dev wildcard — install the real cert where `dynamic.yml` expects it). Desktop clients connect from the open internet, so a self-signed cert will not work.

**Files:**
- Create: `Dockerfile`, `.dockerignore`, `docker-compose.yml`, `.webconfig.env`, `.env.example`, `README.md`

**Interfaces:**
- Consumes: the built `dist/index.js` (Task 7) and the env contract (Task 1).
- Produces: a deployable standalone-tools project for the mothership host.

- [ ] **Step 1: Write the Dockerfile**

```dockerfile
# Dockerfile
FROM node:20-slim AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY tsconfig.json ./
COPY src ./src
RUN npm run build

FROM node:20-slim AS runtime
WORKDIR /app
ENV NODE_ENV=production
COPY package.json package-lock.json ./
RUN npm ci --omit=dev && npm cache clean --force
COPY --from=build /app/dist ./dist
USER node
CMD ["node", "dist/index.js"]
```

- [ ] **Step 2: Write `.dockerignore`**

```
node_modules
dist
.env
secrets
test
.git
```

- [ ] **Step 3: Write `.webconfig.env`** (mothership project marker)

```bash
# .webconfig.env
PROJECT_NAME="gmail-push-relay"
PROJECT_TYPE="tool"   # node-only, no Apache vhost; routed via the Traefik labels below
```

- [ ] **Step 4: Write the compose file (mothership dev-network + Traefik)**

```yaml
# docker-compose.yml
services:
  relay:
    build: .
    container_name: ${PROJECT_NAME:-gmail-push-relay}-relay-1
    restart: unless-stopped
    env_file: .env
    environment:
      GOOGLE_APPLICATION_CREDENTIALS: /secrets/sa.json
    volumes:
      - ./secrets/sa.json:/secrets/sa.json:ro
    networks:
      - dev-network
    extra_hosts:
      - "host.docker.internal:host-gateway"
    healthcheck:
      test:
        - CMD
        - node
        - -e
        - "require('http').get('http://localhost:'+(process.env.PORT||8080)+'/healthz',r=>process.exit(r.statusCode===200?0:1)).on('error',()=>process.exit(1))"
      interval: 30s
      timeout: 5s
      retries: 3
    labels:
      - "traefik.enable=true"
      - "traefik.http.routers.gmail-relay.rule=Host(`${RELAY_DOMAIN}`)"
      - "traefik.http.routers.gmail-relay.entrypoints=websecure"
      - "traefik.http.routers.gmail-relay.tls=true"
      - "traefik.http.routers.gmail-relay.priority=100"
      - "traefik.http.services.gmail-relay.loadbalancer.server.port=${PORT:-8080}"

networks:
  dev-network:
    external: true
    name: dev-network
```

Notes:
- **No `certresolver`** — the mothership Traefik serves TLS from its file-provider cert (`dev-infra/docker/dynamic.yml`). The production host must have a publicly-trusted cert installed there for `RELAY_DOMAIN` (see the prerequisite above).
- `priority=100` puts this router above the mothership's Apache catch-all (`HostRegexp(.+)`, priority 1), so `RELAY_DOMAIN` reaches the relay, not the default vhost.
- Traefik upgrades the WebSocket transparently — no extra label needed for `ws`.
- Unlike the stock standalone-tools template, no source-mount and no `user:` override: this is a built image with its own non-root `node` user, and it only mounts a read-only secret (nothing host-owned to write).

- [ ] **Step 5: Write `.env.example`**

```bash
# .env.example — copy to .env and fill in
PORT=8080
PUBSUB_SUBSCRIPTION=gmail-push-relay
GOOGLE_APPLICATION_CREDENTIALS=/secrets/sa.json
ALLOWED_EMAILS=alice@abovomaxlead.nl,bob@abovomaxlead.nl
# Production domain for the relay. NOT *.abovodevsites.nl (that's local dev only).
# The host's Traefik must serve a publicly-trusted cert for this host.
RELAY_DOMAIN=push.example.com
HEARTBEAT_MS=30000
```

- [ ] **Step 6: Write the README**

````markdown
# gmail-push-relay

Server component (Part A) for gmail-native realtime notifications. Streaming-pulls
Gmail Pub/Sub notifications and forwards a `{type:'sync'}` trigger over WSS to the
matching desktop client. Never sees mail content; never stores user tokens.

## GCP one-time setup (same project as the app)

1. Enable the Pub/Sub API.
2. Create the topic (matches the app's `GMAIL_PUSH_TOPIC`, e.g. `gmail-push`).
3. Grant `roles/pubsub.publisher` on that topic to
   `gmail-api-push@system.gserviceaccount.com`.
4. Create a **pull** subscription on the topic (e.g. `gmail-push-relay`).
5. Create a service account with `roles/pubsub.subscriber`; download its JSON key.

## Deploy (am-dev-mothership host)

Runs as a standalone-tools project next to the mothership's Traefik, image built
on the host. `*.abovodevsites.nl` is local-dev only — use a real production domain.

1. Clone into the projects dir on the server, e.g. `~/projects/gmail-push-relay`.
2. `cp .env.example .env`; set `ALLOWED_EMAILS` and `RELAY_DOMAIN` (a real
   production domain, not `*.abovodevsites.nl`).
3. Place the service-account key at `./secrets/sa.json`.
4. Ensure DNS for `RELAY_DOMAIN` points at the host **and** the host's Traefik
   serves a publicly-trusted cert for it (file provider, same mechanism as the dev
   wildcard in `dynamic.yml`).
5. Build + start on the host:
   ```bash
   docker compose up -d --build
   ```
   (`pu` also brings it up if it builds the image; otherwise use the command above.)
6. Confirm `https://$RELAY_DOMAIN/healthz` returns `ok` and the Traefik dashboard
   shows the `gmail-relay` router.

The client enables push by setting `GMAIL_PUSH_RELAY_URL=wss://$RELAY_DOMAIN` and
`GMAIL_PUSH_TOPIC=projects/<proj>/topics/gmail-push` in its environment.

## Wire protocol

- Client → relay: `{"type":"auth","accessToken":"..."}` (first frame).
- Relay → client: `{"type":"ready"}`, or close `4401`/`4403`/`4400`.
- Relay → client: `{"type":"sync","historyId":"..."}` on mailbox change.

## Develop

- `npm install`
- `npm test` — unit + integration tests
- `npm run dev` — watch mode
````

- [ ] **Step 7: Verify the image builds and compose is valid**

Run: `docker build -t gmail-push-relay .`
Expected: build succeeds; final image runs as `node` user.

Run: `RELAY_DOMAIN=push.example.com docker compose config`
Expected: prints the resolved config with no interpolation errors; the `relay`
service is on `dev-network` with the `gmail-relay` Traefik router labels.

- [ ] **Step 8: Commit**

```bash
git add Dockerfile .dockerignore docker-compose.yml .webconfig.env .env.example README.md
git commit -m "chore: add docker image and mothership traefik deployment"
```

---

## Manual E2E (after deploy, requires a running client)

1. Start the desktop client with `GMAIL_PUSH_RELAY_URL`/`GMAIL_PUSH_TOPIC` set and an account connected.
2. Confirm the relay logs `[auth] accepted <email>` and the client logs a connection.
3. Send an email to that account from elsewhere.
4. Confirm a desktop notification appears in **< ~3s** (vs the ~45–90s polling baseline).
5. Kill the relay; confirm the client falls back to polling and still notifies (slower). Restart the relay; confirm the client reconnects and resumes fast notifications.

## Self-review notes (coverage vs spec)

- Modules `config / registry / auth / pubsub / connection+server / index` map 1:1 to the spec's component list (spec folds `connection` into `server`; split here purely for testability).
- Protocol frames, close codes (incl. `4400` for malformed first frame, added here and mirrored in the spec), ack-always, allowlist, `email → Set<socket>`, heartbeat, `/healthz`, non-root container, existing-Traefik attachment, and the GCP runbook are each covered by a task.
- No live GCP/network in unit tests (all I/O injected); the one integration test uses a real `ws` loopback connection on an ephemeral port.
