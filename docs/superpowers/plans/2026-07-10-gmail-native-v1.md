# Gmail Native Client v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A multi-account Gmail desktop client (Electron + React) that talks to the Gmail REST API from the main process only, stores everything in SQLite, and supports inbox reading, thread reading, archive/delete/mark-read, compose/reply/send via an outbox, and 2-minute polling.

**Architecture:** Approach C (hybrid start) from the spec `docs/superpowers/specs/2026-07-10-gmail-native-client-design.md`: a fetch-on-demand thin client whose SQLite schema and main/renderer layering are designed for a later local-first sync engine. The renderer NEVER calls Google — it queries the local store and issues commands over IPC; only main-process code talks to the Gmail API and writes results into SQLite, then broadcasts a `store-changed` event.

**Tech Stack:** Electron, React, Vite (via `electron-vite`), TypeScript (strict), Vitest, `better-sqlite3`.

## Global Constraints

- **Renderer never sees the Gmail API.** All Google calls and SQLite writes happen in `src/main/`. The renderer reads via IPC queries and issues commands; updates arrive via the `store-changed` IPC event.
- OAuth scope is exactly `https://www.googleapis.com/auth/gmail.modify` (NOT `https://mail.google.com/`).
- OAuth uses authorization-code + **PKCE**, consent in the **system browser**, redirect caught by a localhost loopback server on an ephemeral port.
- Refresh tokens are encrypted at rest with Electron `safeStorage` (with a plaintext fallback + warning when no OS keyring is available, e.g. some WSL setups).
- An expired/revoked refresh token (`invalid_grant`) marks the account `reconnect_needed` — never a hard error, never a crash.
- Tests never call live Google. The API client and mappers are tested against fixture objects shaped like real Gmail API responses.
- HTML mail bodies render in a **sandboxed iframe**; remote images blocked by default via CSP, with a per-sender "load images" allowance persisted in SQLite.
- A queued send is never silently lost: every send goes through the `outbox` table with states `pending`/`sending`/`sent`/`failed` and visible failure + retry.
- TypeScript `strict: true` everywhere. Vitest runs in a plain `node` environment.
- Commits use the house style: type-only Conventional Commits (`feat: …`, `fix: …`, `test: …`, `chore: …`), imperative mood, summary under 72 chars, **no scope, no Co-authored-by trailer**.
- README files are written in English.
- Native-module ABI rule: `better-sqlite3` must be rebuilt for Electron's ABI to run the app and for Node's ABI to run Vitest. The `predev`/`pretest` npm hooks (Task 1) handle this automatically — never remove them.

## File Structure

```
package.json, tsconfig.json, electron.vite.config.ts, vitest.config.ts, .gitignore, README.md
oauth.client.json            (gitignored — user-provided OAuth client id/secret)
src/
  shared/                    types + pure helpers used by BOTH main and renderer
    types.ts                 AccountRow, ThreadRow, MessageRow, OutboxRow, ComposePayload, StoreChangedEvent
    address.ts               displayName(), emailOf(), splitAddresses()
    reply.ts                 replyDraft() — reply/reply-all prefill logic
  main/
    index.ts                 app bootstrap: window, db, config, IPC, loops
    context.ts               AppContext bag (db, oauth cfg, cipher, broadcast)
    ipc.ts                   all ipcMain handlers + store-changed broadcast + clientFor()
    auth/
      pkce.ts                verifier/challenge/auth-URL (pure)
      oauth.ts               loopback flow, code exchange, token refresh
      client-config.ts       loads oauth.client.json
      token-cipher.ts        safeStorage wrapper (TokenCipher interface)
      token-provider.ts      AccountTokenProvider — access-token cache + refresh + reconnect_needed
    gmail/
      api-types.ts           Gmail REST wire types
      client.ts              GmailClient — typed REST calls, 401 refresh, 429/5xx retry
      mapping.ts             Gmail JSON → ThreadRow/MessageRow (body extraction)
      mime.ts                RFC 2822 builder + base64url raw encoding
    store/
      db.ts                  openDb(), migrations (user_version)
      accounts.ts            accounts CRUD
      threads.ts             thread/message upsert + queries + label updates
      outbox.ts              outbox state machine
      images.ts              per-sender image allowances
    sync/
      inbox.ts               refreshInbox(), openThread() — fetch-on-demand write-through
      actions.ts             archive / trash / mark read-unread (server call + store update)
      sender.ts              processOutbox() + startSenderLoop()
      poller.ts              startPolling() — 2-minute inbox poll
  preload/
    index.ts                 contextBridge: invoke() + onStoreChanged()
  renderer/
    index.html
    src/
      main.tsx
      App.tsx                account/thread selection state, layout
      api.ts                 typed wrappers over window.gmailNative.invoke
      components/
        AccountSwitcher.tsx
        ThreadList.tsx
        ThreadReader.tsx     includes MessageView + sandboxed-iframe MessageBody
        Composer.tsx
tests/
  *.test.ts                  one file per module under test
  fixtures/
    thread-full.ts           full-format Gmail thread fixture
    thread-metadata.ts       metadata-format Gmail thread fixture
```

Milestone boundaries: Task 6 completes **M1 Auth**, Task 11 **M2 Read**, Task 12 **M3 Act**, Task 16 **M4 Write**, Task 17 **M5 Fresh** (the daily-usable line).

---

### Task 1: Project scaffold — Electron + Vite + React + Vitest boot

**Files:**
- Create: `package.json` (via npm), `tsconfig.json`, `electron.vite.config.ts`, `vitest.config.ts`, `.gitignore`, `README.md`
- Create: `src/main/index.ts`, `src/preload/index.ts`, `src/renderer/index.html`, `src/renderer/src/main.tsx`, `src/renderer/src/App.tsx`
- Test: `tests/smoke.test.ts`

**Interfaces:**
- Consumes: nothing (first task).
- Produces: a bootable Electron window and a working `npm test`. Later tasks rely on the npm scripts `dev`, `test`, `typecheck` and on the `predev`/`pretest` ABI-rebuild hooks.

- [ ] **Step 1: Install dependencies**

Run from the repo root (`~/projects/gmail-native`):

```bash
npm init -y
npm install better-sqlite3 react react-dom
npm install -D electron electron-vite @vitejs/plugin-react typescript vitest \
  @electron/rebuild @types/better-sqlite3 @types/node @types/react @types/react-dom
```

Keep whatever versions npm resolves (latest). Expected: `node_modules/` created, no install errors.

- [ ] **Step 2: Set package.json fields**

Edit `package.json` — set these fields (leave `dependencies`/`devDependencies` as npm wrote them):

```json
{
  "name": "gmail-native",
  "version": "0.1.0",
  "private": true,
  "main": "./out/main/index.js",
  "scripts": {
    "dev": "electron-vite dev",
    "predev": "electron-rebuild -f -w better-sqlite3",
    "build": "electron-vite build",
    "test": "vitest run",
    "pretest": "npm rebuild better-sqlite3",
    "typecheck": "tsc --noEmit"
  }
}
```

Why the hooks: `better-sqlite3` is a native module. Electron and Node have different ABIs, so the module must be rebuilt for Electron before `dev` and back for Node before `test`. Both commands download prebuilt binaries (no compile) and are fast after the first run.

- [ ] **Step 3: Write config files**

`tsconfig.json`:

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "strict": true,
    "jsx": "react-jsx",
    "esModuleInterop": true,
    "skipLibCheck": true,
    "resolveJsonModule": true,
    "types": ["node"],
    "noEmit": true
  },
  "include": ["src", "tests"]
}
```

`electron.vite.config.ts`:

```ts
import { defineConfig, externalizeDepsPlugin } from 'electron-vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  main: { plugins: [externalizeDepsPlugin()] },
  preload: { plugins: [externalizeDepsPlugin()] },
  renderer: { plugins: [react()] },
})
```

`vitest.config.ts`:

```ts
import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: { environment: 'node', include: ['tests/**/*.test.ts'] },
})
```

`.gitignore`:

```
node_modules/
out/
dist/
oauth.client.json
*.db
*.db-*
```

`README.md`:

```markdown
# gmail-native

A native desktop Gmail client built on the Gmail REST API — no webview.
Electron + React + Vite, with a local SQLite store. The renderer never talks
to Google; only the Electron main process does.

Design doc: `docs/superpowers/specs/2026-07-10-gmail-native-client-design.md`.

## Setup

1. `npm install`
2. Create `oauth.client.json` in the repo root (see the design doc / plan Task 5
   for the Google Cloud console steps):
   `{ "clientId": "…apps.googleusercontent.com", "clientSecret": "GOCSPX-…" }`
3. `npm run dev`

## Development

- `npm run dev` — start the app (rebuilds better-sqlite3 for Electron first)
- `npm test` — run Vitest (rebuilds better-sqlite3 for Node first)
- `npm run typecheck` — strict TypeScript check
```

- [ ] **Step 4: Write the hello-world app shell**

`src/main/index.ts`:

```ts
import { app, BrowserWindow, shell } from 'electron'
import path from 'node:path'

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1200,
    height: 800,
    webPreferences: {
      preload: path.join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  })
  win.webContents.setWindowOpenHandler(({ url }) => {
    void shell.openExternal(url)
    return { action: 'deny' }
  })
  if (process.env['ELECTRON_RENDERER_URL']) {
    void win.loadURL(process.env['ELECTRON_RENDERER_URL'])
  } else {
    void win.loadFile(path.join(__dirname, '../renderer/index.html'))
  }
}

app.whenReady().then(() => {
  createWindow()
})

app.on('window-all-closed', () => app.quit())
```

`src/preload/index.ts` (placeholder bridge, replaced in Task 6):

```ts
import { contextBridge } from 'electron'

contextBridge.exposeInMainWorld('gmailNative', { ready: true })
```

`src/renderer/index.html`:

```html
<!doctype html>
<html>
  <head>
    <meta charset="UTF-8" />
    <title>Gmail Native</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
```

`src/renderer/src/main.tsx`:

```tsx
import React from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)
```

`src/renderer/src/App.tsx`:

```tsx
export default function App() {
  return (
    <div style={{ padding: 16, fontFamily: 'system-ui' }}>
      <h1>Gmail Native</h1>
      <p>Hello from the renderer.</p>
    </div>
  )
}
```

- [ ] **Step 5: Write and run the Vitest smoke test**

`tests/smoke.test.ts`:

```ts
import { expect, test } from 'vitest'

test('vitest runs', () => {
  expect(1 + 1).toBe(2)
})
```

Run: `npm test`
Expected: `1 passed`. (The `pretest` hook runs `npm rebuild better-sqlite3` first — that is expected output, not an error.)

- [ ] **Step 6: Verify the app boots**

Run: `npm run dev`
Expected: an Electron window titled "Gmail Native" showing "Hello from the renderer." Close it (Ctrl+C in the terminal also works).
WSL note: if the window fails to appear or Electron crashes with a sandbox error under WSLg, run `ELECTRON_DISABLE_SANDBOX=1 npm run dev` and keep using that prefix.

Run: `npm run typecheck`
Expected: no errors.

- [ ] **Step 7: Commit**

```bash
git add -- package.json package-lock.json tsconfig.json electron.vite.config.ts vitest.config.ts .gitignore README.md src tests
git commit -m "feat: scaffold electron-vite app with react and vitest"
```

---

### Task 2: SQLite store — schema and migrations

**Files:**
- Create: `src/main/store/db.ts`
- Test: `tests/db.test.ts`

**Interfaces:**
- Consumes: `better-sqlite3` (installed in Task 1).
- Produces: `openDb(path: string): DB` and `migrate(db: DB): void`, plus `export type DB`. Every later store module takes a `DB` as its first argument. Tables: `accounts`, `labels`, `threads`, `messages`, `outbox`, `sync_state`, `image_allowances`.

- [ ] **Step 1: Write the failing test**

`tests/db.test.ts`:

```ts
import { expect, test } from 'vitest'
import { migrate, openDb } from '../src/main/store/db'

test('openDb creates all tables', () => {
  const db = openDb(':memory:')
  const names = (
    db.prepare(`SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name`).all() as { name: string }[]
  ).map((r) => r.name)
  for (const t of ['accounts', 'labels', 'threads', 'messages', 'outbox', 'sync_state', 'image_allowances']) {
    expect(names).toContain(t)
  }
})

test('migrate is idempotent', () => {
  const db = openDb(':memory:')
  migrate(db) // second run must not throw or re-run migrations
  expect(db.pragma('user_version', { simple: true })).toBe(1)
})

test('foreign keys are enforced', () => {
  const db = openDb(':memory:')
  expect(() =>
    db.prepare(`INSERT INTO threads (account_id, id) VALUES (999, 't1')`).run(),
  ).toThrow(/FOREIGN KEY/)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/db.test.ts`
Expected: FAIL — `Cannot find module '../src/main/store/db'` (or similar resolution error).

- [ ] **Step 3: Write the implementation**

`src/main/store/db.ts`:

```ts
import Database from 'better-sqlite3'

export type DB = Database.Database

// Migration N brings user_version from N to N+1. Append only — never edit a
// shipped migration.
const MIGRATIONS: string[] = [
  `
  CREATE TABLE accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL UNIQUE,
    refresh_token_enc BLOB,
    connection_state TEXT NOT NULL DEFAULT 'connected',
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  CREATE TABLE labels (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    type TEXT NOT NULL DEFAULT 'user',
    PRIMARY KEY (account_id, id)
  );
  CREATE TABLE threads (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    snippet TEXT NOT NULL DEFAULT '',
    subject TEXT NOT NULL DEFAULT '',
    participants TEXT NOT NULL DEFAULT '',
    last_message_at INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    label_ids TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, id)
  );
  CREATE INDEX threads_by_date ON threads (account_id, last_message_at DESC);
  CREATE TABLE messages (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    from_addr TEXT NOT NULL DEFAULT '',
    to_addrs TEXT NOT NULL DEFAULT '',
    cc_addrs TEXT NOT NULL DEFAULT '',
    subject TEXT NOT NULL DEFAULT '',
    date INTEGER NOT NULL DEFAULT 0,
    message_id_header TEXT NOT NULL DEFAULT '',
    references_header TEXT NOT NULL DEFAULT '',
    body_html TEXT,
    body_text TEXT,
    attachments TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, id)
  );
  CREATE INDEX messages_by_thread ON messages (account_id, thread_id, date);
  CREATE TABLE outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    payload TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  CREATE TABLE sync_state (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    inbox_fetched_at INTEGER NOT NULL DEFAULT 0,
    history_id TEXT
  );
  CREATE TABLE image_allowances (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    sender_email TEXT NOT NULL,
    PRIMARY KEY (account_id, sender_email)
  );
  `,
]

export function openDb(path: string): DB {
  const db = new Database(path)
  db.pragma('journal_mode = WAL')
  db.pragma('foreign_keys = ON')
  migrate(db)
  return db
}

export function migrate(db: DB): void {
  const current = db.pragma('user_version', { simple: true }) as number
  for (let v = current; v < MIGRATIONS.length; v++) {
    db.transaction(() => {
      db.exec(MIGRATIONS[v])
      db.pragma(`user_version = ${v + 1}`)
    })()
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/db.test.ts`
Expected: 3 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/store/db.ts tests/db.test.ts
git commit -m "feat: add sqlite schema and migration runner"
```

---

### Task 3: Accounts store module

**Files:**
- Create: `src/main/store/accounts.ts`, `src/shared/types.ts`
- Test: `tests/accounts.test.ts`

**Interfaces:**
- Consumes: `DB` from `src/main/store/db.ts` (Task 2).
- Produces (used by auth, IPC, sync):
  - `src/shared/types.ts`: `interface AccountRow { id: number; email: string; connectionState: 'connected' | 'reconnect_needed' }`
  - `upsertAccount(db: DB, email: string, refreshTokenEnc: Buffer): AccountRow`
  - `listAccounts(db: DB): AccountRow[]`
  - `getAccountByEmail(db: DB, email: string): AccountRow | null`
  - `getRefreshTokenEnc(db: DB, accountId: number): Buffer | null`
  - `setConnectionState(db: DB, accountId: number, state: AccountRow['connectionState']): void`

- [ ] **Step 1: Write the failing test**

`tests/accounts.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import {
  getAccountByEmail,
  getRefreshTokenEnc,
  listAccounts,
  setConnectionState,
  upsertAccount,
} from '../src/main/store/accounts'

test('upsertAccount inserts and returns the row', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  expect(a.email).toBe('a@example.com')
  expect(a.connectionState).toBe('connected')
  expect(listAccounts(db)).toHaveLength(1)
  expect(getRefreshTokenEnc(db, a.id)?.toString()).toBe('tok-1')
})

test('upsertAccount on existing email replaces the token and reconnects', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  setConnectionState(db, a.id, 'reconnect_needed')
  const again = upsertAccount(db, 'a@example.com', Buffer.from('tok-2'))
  expect(again.id).toBe(a.id)
  expect(again.connectionState).toBe('connected')
  expect(getRefreshTokenEnc(db, a.id)?.toString()).toBe('tok-2')
  expect(listAccounts(db)).toHaveLength(1)
})

test('getAccountByEmail returns null for unknown email', () => {
  const db = openDb(':memory:')
  expect(getAccountByEmail(db, 'nobody@example.com')).toBeNull()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/accounts.test.ts`
Expected: FAIL — cannot find module `../src/main/store/accounts`.

- [ ] **Step 3: Write the implementation**

`src/shared/types.ts`:

```ts
export interface AccountRow {
  id: number
  email: string
  connectionState: 'connected' | 'reconnect_needed'
}
```

`src/main/store/accounts.ts`:

```ts
import type { DB } from './db'
import type { AccountRow } from '../../shared/types'

interface RawAccount {
  id: number
  email: string
  connection_state: string
}

function toAccount(r: RawAccount): AccountRow {
  return { id: r.id, email: r.email, connectionState: r.connection_state as AccountRow['connectionState'] }
}

export function upsertAccount(db: DB, email: string, refreshTokenEnc: Buffer): AccountRow {
  db.prepare(
    `INSERT INTO accounts (email, refresh_token_enc, connection_state)
     VALUES (?, ?, 'connected')
     ON CONFLICT(email) DO UPDATE SET
       refresh_token_enc = excluded.refresh_token_enc,
       connection_state = 'connected'`,
  ).run(email, refreshTokenEnc)
  return getAccountByEmail(db, email)!
}

export function listAccounts(db: DB): AccountRow[] {
  const rows = db.prepare(`SELECT id, email, connection_state FROM accounts ORDER BY id`).all() as RawAccount[]
  return rows.map(toAccount)
}

export function getAccountByEmail(db: DB, email: string): AccountRow | null {
  const r = db.prepare(`SELECT id, email, connection_state FROM accounts WHERE email = ?`).get(email) as
    | RawAccount
    | undefined
  return r ? toAccount(r) : null
}

export function getRefreshTokenEnc(db: DB, accountId: number): Buffer | null {
  const r = db.prepare(`SELECT refresh_token_enc FROM accounts WHERE id = ?`).get(accountId) as
    | { refresh_token_enc: Buffer | null }
    | undefined
  return r?.refresh_token_enc ?? null
}

export function setConnectionState(db: DB, accountId: number, state: AccountRow['connectionState']): void {
  db.prepare(`UPDATE accounts SET connection_state = ? WHERE id = ?`).run(state, accountId)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/accounts.test.ts`
Expected: 3 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/store/accounts.ts src/shared/types.ts tests/accounts.test.ts
git commit -m "feat: add accounts store module"
```

---

### Task 4: PKCE helpers and token cipher

**Files:**
- Create: `src/main/auth/pkce.ts`, `src/main/auth/token-cipher.ts`
- Test: `tests/pkce.test.ts`

**Interfaces:**
- Consumes: nothing project-internal (node:crypto, electron safeStorage).
- Produces (used by oauth.ts and token storage):
  - `generateVerifier(): string`
  - `challengeFromVerifier(verifier: string): string`
  - `buildAuthUrl(opts: { clientId: string; redirectUri: string; challenge: string; scope: string }): string`
  - `interface TokenCipher { encrypt(plain: string): Buffer; decrypt(blob: Buffer): string }`
  - `safeStorageCipher(): TokenCipher`

- [ ] **Step 1: Write the failing test**

`tests/pkce.test.ts`:

```ts
import { expect, test } from 'vitest'
import { buildAuthUrl, challengeFromVerifier, generateVerifier } from '../src/main/auth/pkce'

test('generateVerifier produces a 43+ char base64url string', () => {
  const v = generateVerifier()
  expect(v.length).toBeGreaterThanOrEqual(43)
  expect(v).toMatch(/^[A-Za-z0-9_-]+$/)
  expect(generateVerifier()).not.toBe(v)
})

test('challengeFromVerifier matches the RFC 7636 appendix B test vector', () => {
  expect(challengeFromVerifier('dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk')).toBe(
    'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
  )
})

test('buildAuthUrl contains all required OAuth parameters', () => {
  const url = new URL(
    buildAuthUrl({
      clientId: 'cid-123',
      redirectUri: 'http://127.0.0.1:9999/callback',
      challenge: 'chal',
      scope: 'https://www.googleapis.com/auth/gmail.modify',
    }),
  )
  expect(url.origin + url.pathname).toBe('https://accounts.google.com/o/oauth2/v2/auth')
  expect(url.searchParams.get('client_id')).toBe('cid-123')
  expect(url.searchParams.get('redirect_uri')).toBe('http://127.0.0.1:9999/callback')
  expect(url.searchParams.get('response_type')).toBe('code')
  expect(url.searchParams.get('code_challenge')).toBe('chal')
  expect(url.searchParams.get('code_challenge_method')).toBe('S256')
  expect(url.searchParams.get('access_type')).toBe('offline')
  expect(url.searchParams.get('prompt')).toBe('consent')
  expect(url.searchParams.get('scope')).toBe('https://www.googleapis.com/auth/gmail.modify')
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/pkce.test.ts`
Expected: FAIL — cannot find module `../src/main/auth/pkce`.

- [ ] **Step 3: Write the implementation**

`src/main/auth/pkce.ts`:

```ts
import { createHash, randomBytes } from 'node:crypto'

function base64url(buf: Buffer): string {
  return buf.toString('base64url')
}

export function generateVerifier(): string {
  return base64url(randomBytes(32))
}

export function challengeFromVerifier(verifier: string): string {
  return base64url(createHash('sha256').update(verifier).digest())
}

export function buildAuthUrl(opts: {
  clientId: string
  redirectUri: string
  challenge: string
  scope: string
}): string {
  const params = new URLSearchParams({
    client_id: opts.clientId,
    redirect_uri: opts.redirectUri,
    response_type: 'code',
    scope: opts.scope,
    code_challenge: opts.challenge,
    code_challenge_method: 'S256',
    access_type: 'offline',
    prompt: 'consent',
  })
  return `https://accounts.google.com/o/oauth2/v2/auth?${params.toString()}`
}
```

`src/main/auth/token-cipher.ts` (not unit-tested — it needs the Electron runtime; the interface lets everything downstream be tested with a fake):

```ts
import { safeStorage } from 'electron'

export interface TokenCipher {
  encrypt(plain: string): Buffer
  decrypt(blob: Buffer): string
}

export function safeStorageCipher(): TokenCipher {
  // safeStorage needs an OS keyring; some WSL/headless setups have none.
  if (!safeStorage.isEncryptionAvailable()) {
    console.warn('[auth] OS keychain unavailable — refresh tokens will be stored UNENCRYPTED')
    return {
      encrypt: (plain) => Buffer.from(plain, 'utf8'),
      decrypt: (blob) => blob.toString('utf8'),
    }
  }
  return {
    encrypt: (plain) => safeStorage.encryptString(plain),
    decrypt: (blob) => safeStorage.decryptString(blob),
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/pkce.test.ts`
Expected: 3 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/auth/pkce.ts src/main/auth/token-cipher.ts tests/pkce.test.ts
git commit -m "feat: add pkce helpers and token cipher"
```

---

### Task 5: OAuth flow — loopback capture, code exchange, token refresh

**Files:**
- Create: `src/main/auth/oauth.ts`, `src/main/auth/client-config.ts`
- Test: `tests/oauth.test.ts`

**Interfaces:**
- Consumes: `generateVerifier`, `challengeFromVerifier`, `buildAuthUrl` (Task 4).
- Produces (used by token provider and IPC):
  - `const GMAIL_SCOPE = 'https://www.googleapis.com/auth/gmail.modify'`
  - `interface OAuthClientConfig { clientId: string; clientSecret: string }`
  - `interface TokenResponse { access_token: string; refresh_token?: string; expires_in: number }`
  - `class InvalidGrantError extends Error`
  - `exchangeCode(cfg, code, verifier, redirectUri, fetchFn?): Promise<TokenResponse>`
  - `refreshAccessToken(cfg, refreshToken, fetchFn?): Promise<TokenResponse>` — throws `InvalidGrantError` on `invalid_grant`
  - `runAuthFlow(cfg): Promise<{ refreshToken: string; accessToken: string; expiresIn: number }>` — full interactive flow
  - `loadOAuthConfig(rootDir: string): OAuthClientConfig`

- [ ] **Step 1: One-time manual setup — Google Cloud console**

Do this once (it produces `oauth.client.json`; the code steps don't depend on it, but Task 6 verification does):

1. Go to https://console.cloud.google.com → create project `gmail-native`.
2. **APIs & Services → Library** → search "Gmail API" → Enable.
3. **APIs & Services → OAuth consent screen** (a.k.a. Google Auth Platform): user type **External**, publishing status **Testing**. App name `gmail-native`, your email for the contact fields.
4. Under **Test users**, add the personal Gmail address AND `luca.manuel@abovomaxlead.nl`.
5. **Credentials → Create credentials → OAuth client ID** → application type **Desktop app**, name `gmail-native-desktop`. Copy the client ID and client secret.
6. Create `oauth.client.json` in the repo root (it is gitignored):

```json
{
  "clientId": "PASTE-CLIENT-ID.apps.googleusercontent.com",
  "clientSecret": "GOCSPX-PASTE-SECRET"
}
```

Notes: the desktop-app client secret is not treated as confidential by Google, but we keep it out of git anyway. Testing mode means refresh tokens expire after 7 days — the app handles that as `reconnect_needed` (Task 6). If the work account refuses consent, the abovomaxlead.nl Workspace admin may need to allowlist the app (known risk in the spec).

- [ ] **Step 2: Write the failing test**

`tests/oauth.test.ts` (tests the token endpoint calls with a fake fetch — never live Google):

```ts
import { expect, test } from 'vitest'
import { exchangeCode, InvalidGrantError, refreshAccessToken } from '../src/main/auth/oauth'

const cfg = { clientId: 'cid', clientSecret: 'sec' }

function fakeFetch(status: number, body: unknown): { calls: { url: string; body: URLSearchParams }[]; fn: typeof fetch } {
  const calls: { url: string; body: URLSearchParams }[] = []
  const fn = (async (url: any, init: any) => {
    calls.push({ url: String(url), body: new URLSearchParams(String(init.body)) })
    return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })
  }) as typeof fetch
  return { calls, fn }
}

test('exchangeCode posts the code, verifier and client credentials', async () => {
  const { calls, fn } = fakeFetch(200, { access_token: 'at', refresh_token: 'rt', expires_in: 3599 })
  const tokens = await exchangeCode(cfg, 'the-code', 'the-verifier', 'http://127.0.0.1:1234/callback', fn)
  expect(tokens.access_token).toBe('at')
  expect(tokens.refresh_token).toBe('rt')
  expect(calls[0].url).toBe('https://oauth2.googleapis.com/token')
  expect(calls[0].body.get('grant_type')).toBe('authorization_code')
  expect(calls[0].body.get('code')).toBe('the-code')
  expect(calls[0].body.get('code_verifier')).toBe('the-verifier')
  expect(calls[0].body.get('redirect_uri')).toBe('http://127.0.0.1:1234/callback')
  expect(calls[0].body.get('client_id')).toBe('cid')
  expect(calls[0].body.get('client_secret')).toBe('sec')
})

test('refreshAccessToken posts the refresh token', async () => {
  const { calls, fn } = fakeFetch(200, { access_token: 'at2', expires_in: 3599 })
  const tokens = await refreshAccessToken(cfg, 'rt-1', fn)
  expect(tokens.access_token).toBe('at2')
  expect(calls[0].body.get('grant_type')).toBe('refresh_token')
  expect(calls[0].body.get('refresh_token')).toBe('rt-1')
})

test('refreshAccessToken throws InvalidGrantError on invalid_grant', async () => {
  const { fn } = fakeFetch(400, { error: 'invalid_grant' })
  await expect(refreshAccessToken(cfg, 'expired', fn)).rejects.toBeInstanceOf(InvalidGrantError)
})

test('other token errors throw a plain Error with the status', async () => {
  const { fn } = fakeFetch(500, { error: 'internal_failure' })
  await expect(refreshAccessToken(cfg, 'rt', fn)).rejects.toThrow(/500/)
})
```

- [ ] **Step 3: Run test to verify it fails**

Run: `npm test -- tests/oauth.test.ts`
Expected: FAIL — cannot find module `../src/main/auth/oauth`.

- [ ] **Step 4: Write the implementation**

`src/main/auth/oauth.ts`:

```ts
import http from 'node:http'
import type { AddressInfo } from 'node:net'
import { shell } from 'electron'
import { buildAuthUrl, challengeFromVerifier, generateVerifier } from './pkce'

export const GMAIL_SCOPE = 'https://www.googleapis.com/auth/gmail.modify'
const TOKEN_URL = 'https://oauth2.googleapis.com/token'
const FLOW_TIMEOUT_MS = 5 * 60_000

export interface OAuthClientConfig {
  clientId: string
  clientSecret: string
}

export interface TokenResponse {
  access_token: string
  refresh_token?: string
  expires_in: number
}

export class InvalidGrantError extends Error {}

export async function exchangeCode(
  cfg: OAuthClientConfig,
  code: string,
  verifier: string,
  redirectUri: string,
  fetchFn: typeof fetch = fetch,
): Promise<TokenResponse> {
  return tokenRequest(
    {
      grant_type: 'authorization_code',
      code,
      code_verifier: verifier,
      redirect_uri: redirectUri,
      client_id: cfg.clientId,
      client_secret: cfg.clientSecret,
    },
    fetchFn,
  )
}

export async function refreshAccessToken(
  cfg: OAuthClientConfig,
  refreshToken: string,
  fetchFn: typeof fetch = fetch,
): Promise<TokenResponse> {
  return tokenRequest(
    {
      grant_type: 'refresh_token',
      refresh_token: refreshToken,
      client_id: cfg.clientId,
      client_secret: cfg.clientSecret,
    },
    fetchFn,
  )
}

async function tokenRequest(params: Record<string, string>, fetchFn: typeof fetch): Promise<TokenResponse> {
  const res = await fetchFn(TOKEN_URL, {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams(params).toString(),
  })
  const body = (await res.json()) as TokenResponse & { error?: string }
  if (!res.ok) {
    if (body.error === 'invalid_grant') throw new InvalidGrantError('refresh token expired or revoked')
    throw new Error(`token endpoint returned ${res.status}: ${body.error ?? 'unknown error'}`)
  }
  return body
}

export async function runAuthFlow(
  cfg: OAuthClientConfig,
): Promise<{ refreshToken: string; accessToken: string; expiresIn: number }> {
  const verifier = generateVerifier()
  const { code, redirectUri } = await captureAuthCode(cfg.clientId, challengeFromVerifier(verifier))
  const tokens = await exchangeCode(cfg, code, verifier, redirectUri)
  if (!tokens.refresh_token) {
    throw new Error(
      'Google did not return a refresh token — remove the app at myaccount.google.com/permissions and retry',
    )
  }
  return { refreshToken: tokens.refresh_token, accessToken: tokens.access_token, expiresIn: tokens.expires_in }
}

function captureAuthCode(clientId: string, challenge: string): Promise<{ code: string; redirectUri: string }> {
  return new Promise((resolve, reject) => {
    let redirectUri = ''
    const server = http.createServer((req, res) => {
      const url = new URL(req.url ?? '/', 'http://127.0.0.1')
      if (url.pathname !== '/callback') {
        res.writeHead(404)
        res.end()
        return
      }
      const code = url.searchParams.get('code')
      const err = url.searchParams.get('error')
      res.writeHead(200, { 'Content-Type': 'text/html' })
      res.end('<h1>Signed in — you can close this tab and return to Gmail Native.</h1>')
      clearTimeout(timer)
      server.close()
      if (code) resolve({ code, redirectUri })
      else reject(new Error(`OAuth consent failed: ${err ?? 'no code returned'}`))
    })
    const timer = setTimeout(() => {
      server.close()
      reject(new Error('OAuth flow timed out after 5 minutes'))
    }, FLOW_TIMEOUT_MS)
    server.listen(0, '127.0.0.1', () => {
      const port = (server.address() as AddressInfo).port
      redirectUri = `http://127.0.0.1:${port}/callback`
      void shell.openExternal(buildAuthUrl({ clientId, redirectUri, challenge, scope: GMAIL_SCOPE }))
    })
  })
}
```

`src/main/auth/client-config.ts`:

```ts
import { readFileSync } from 'node:fs'
import path from 'node:path'
import type { OAuthClientConfig } from './oauth'

export function loadOAuthConfig(rootDir: string): OAuthClientConfig {
  const file = path.join(rootDir, 'oauth.client.json')
  let cfg: Partial<OAuthClientConfig>
  try {
    cfg = JSON.parse(readFileSync(file, 'utf8')) as Partial<OAuthClientConfig>
  } catch (e) {
    throw new Error(`Cannot read ${file} — create it with {"clientId": "...", "clientSecret": "..."} (${String(e)})`)
  }
  if (!cfg.clientId || !cfg.clientSecret) {
    throw new Error(`${file} must contain non-empty "clientId" and "clientSecret"`)
  }
  return { clientId: cfg.clientId, clientSecret: cfg.clientSecret }
}
```

Note: `oauth.ts` imports `electron` (for `shell`), which Vitest cannot load. If this test run (or any later test that transitively imports `oauth.ts`, e.g. `tests/token-provider.test.ts`) fails at import time with an error resolving `electron`, add this stub alias to `vitest.config.ts` under `test`: `alias: { electron: new URL('./tests/electron-stub.ts', import.meta.url).pathname }` and create `tests/electron-stub.ts` containing:

```ts
export const shell = { openExternal: async (_url: string) => {} }
export const safeStorage = {
  isEncryptionAvailable: () => false,
  encryptString: (s: string) => Buffer.from(s, 'utf8'),
  decryptString: (b: Buffer) => b.toString('utf8'),
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npm test -- tests/oauth.test.ts`
Expected: 4 passed (apply the electron-stub note above if module resolution fails).

- [ ] **Step 6: Commit**

```bash
git add -- src/main/auth/oauth.ts src/main/auth/client-config.ts tests/oauth.test.ts
git commit -m "feat: add oauth pkce flow with loopback redirect"
```

---

### Task 6: Token provider, accounts IPC, preload bridge, account UI — **Milestone 1: Auth**

**Files:**
- Create: `src/main/auth/token-provider.ts`, `src/main/context.ts`, `src/main/ipc.ts`, `src/renderer/src/api.ts`
- Modify: `src/shared/types.ts` (add `StoreChangedEvent`), `src/main/index.ts` (wire db/config/ipc), `src/preload/index.ts` (real bridge), `src/renderer/src/App.tsx` (account list + add button)
- Test: `tests/token-provider.test.ts`

**Interfaces:**
- Consumes: `openDb`, accounts store (Tasks 2–3), `TokenCipher` (Task 4), `refreshAccessToken`/`runAuthFlow`/`InvalidGrantError`/`OAuthClientConfig`/`loadOAuthConfig` (Task 5).
- Produces:
  - `src/shared/types.ts`: `interface StoreChangedEvent { scope: 'accounts' | 'threads' | 'outbox'; accountId?: number }`
  - `class AuthNeededError extends Error` (in token-provider.ts)
  - `class AccountTokenProvider { constructor(db, accountId, cfg, cipher, notify: () => void, fetchFn?); getAccessToken(force?: boolean): Promise<string>; seed(accessToken: string, expiresInSec: number): void }`
  - `interface AppContext { db: DB; cfg: OAuthClientConfig; cipher: TokenCipher; broadcast: (ev: StoreChangedEvent) => void }` (context.ts)
  - `registerIpc(ctx: AppContext): void` and `broadcast(ev: StoreChangedEvent): void` (ipc.ts); IPC channels `accounts:list`, `accounts:add`
  - Preload global: `window.gmailNative = { invoke(channel, ...args), onStoreChanged(cb): () => void }`
  - Renderer `api.listAccounts(): Promise<AccountRow[]>`, `api.addAccount(): Promise<AccountRow>`

- [ ] **Step 1: Write the failing test**

`tests/token-provider.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { listAccounts, upsertAccount } from '../src/main/store/accounts'
import { AccountTokenProvider, AuthNeededError } from '../src/main/auth/token-provider'
import type { TokenCipher } from '../src/main/auth/token-cipher'

const plainCipher: TokenCipher = {
  encrypt: (p) => Buffer.from(p, 'utf8'),
  decrypt: (b) => b.toString('utf8'),
}
const cfg = { clientId: 'cid', clientSecret: 'sec' }

function tokenEndpoint(status: number, body: unknown): typeof fetch {
  return (async () =>
    new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })) as typeof fetch
}

test('getAccessToken refreshes once and caches until expiry', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', plainCipher.encrypt('rt-1'))
  let calls = 0
  const fetchFn = (async (...args: Parameters<typeof fetch>) => {
    calls++
    return tokenEndpoint(200, { access_token: `at-${calls}`, expires_in: 3600 })(...args)
  }) as typeof fetch
  const p = new AccountTokenProvider(db, a.id, cfg, plainCipher, () => {}, fetchFn)
  expect(await p.getAccessToken()).toBe('at-1')
  expect(await p.getAccessToken()).toBe('at-1') // cached
  expect(calls).toBe(1)
  expect(await p.getAccessToken(true)).toBe('at-2') // force
  expect(calls).toBe(2)
})

test('invalid_grant marks the account reconnect_needed, notifies, throws AuthNeededError', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', plainCipher.encrypt('rt-expired'))
  let notified = 0
  const p = new AccountTokenProvider(db, a.id, cfg, plainCipher, () => notified++, tokenEndpoint(400, { error: 'invalid_grant' }))
  await expect(p.getAccessToken()).rejects.toBeInstanceOf(AuthNeededError)
  expect(listAccounts(db)[0].connectionState).toBe('reconnect_needed')
  expect(notified).toBe(1)
})

test('seed() primes the cache so no refresh call happens', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', plainCipher.encrypt('rt-1'))
  const p = new AccountTokenProvider(db, a.id, cfg, plainCipher, () => {}, tokenEndpoint(500, {}))
  p.seed('seeded-at', 3600)
  expect(await p.getAccessToken()).toBe('seeded-at')
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/token-provider.test.ts`
Expected: FAIL — cannot find module `../src/main/auth/token-provider`.

- [ ] **Step 3: Implement the token provider**

`src/main/auth/token-provider.ts`:

```ts
import type { DB } from '../store/db'
import { getRefreshTokenEnc, setConnectionState } from '../store/accounts'
import { InvalidGrantError, refreshAccessToken, type OAuthClientConfig } from './oauth'
import type { TokenCipher } from './token-cipher'

export class AuthNeededError extends Error {}

const EXPIRY_MARGIN_MS = 60_000

export class AccountTokenProvider {
  private cached: { token: string; expiresAt: number } | null = null

  constructor(
    private db: DB,
    private accountId: number,
    private cfg: OAuthClientConfig,
    private cipher: TokenCipher,
    private notify: () => void,
    private fetchFn: typeof fetch = fetch,
  ) {}

  seed(accessToken: string, expiresInSec: number): void {
    this.cached = { token: accessToken, expiresAt: Date.now() + expiresInSec * 1000 }
  }

  async getAccessToken(force = false): Promise<string> {
    if (!force && this.cached && Date.now() < this.cached.expiresAt - EXPIRY_MARGIN_MS) {
      return this.cached.token
    }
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
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/token-provider.test.ts`
Expected: 3 passed.

- [ ] **Step 5: Wire context, IPC, preload and the account UI**

Add to `src/shared/types.ts`:

```ts
export interface StoreChangedEvent {
  scope: 'accounts' | 'threads' | 'outbox'
  accountId?: number
}
```

`src/main/context.ts`:

```ts
import type { DB } from './store/db'
import type { OAuthClientConfig } from './auth/oauth'
import type { TokenCipher } from './auth/token-cipher'
import type { StoreChangedEvent } from '../shared/types'

export interface AppContext {
  db: DB
  cfg: OAuthClientConfig
  cipher: TokenCipher
  broadcast: (ev: StoreChangedEvent) => void
}
```

`src/main/ipc.ts`:

```ts
import { BrowserWindow, ipcMain } from 'electron'
import type { AppContext } from './context'
import type { StoreChangedEvent } from '../shared/types'
import { listAccounts, upsertAccount } from './store/accounts'
import { runAuthFlow } from './auth/oauth'

export function broadcast(ev: StoreChangedEvent): void {
  for (const w of BrowserWindow.getAllWindows()) w.webContents.send('store-changed', ev)
}

async function fetchProfileEmail(accessToken: string): Promise<string> {
  const res = await fetch('https://gmail.googleapis.com/gmail/v1/users/me/profile', {
    headers: { Authorization: `Bearer ${accessToken}` },
  })
  if (!res.ok) throw new Error(`profile fetch failed: ${res.status}`)
  return ((await res.json()) as { emailAddress: string }).emailAddress
}

export function registerIpc(ctx: AppContext): void {
  ipcMain.handle('accounts:list', () => listAccounts(ctx.db))

  // Also used for one-click reconnect: re-running the flow upserts by email.
  ipcMain.handle('accounts:add', async () => {
    const { refreshToken, accessToken } = await runAuthFlow(ctx.cfg)
    const email = await fetchProfileEmail(accessToken)
    const account = upsertAccount(ctx.db, email, ctx.cipher.encrypt(refreshToken))
    ctx.broadcast({ scope: 'accounts' })
    return account
  })
}
```

Replace `src/main/index.ts` with:

```ts
import { app, BrowserWindow, shell } from 'electron'
import path from 'node:path'
import { openDb } from './store/db'
import { loadOAuthConfig } from './auth/client-config'
import { safeStorageCipher } from './auth/token-cipher'
import { broadcast, registerIpc } from './ipc'
import type { AppContext } from './context'

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1200,
    height: 800,
    webPreferences: {
      preload: path.join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  })
  win.webContents.setWindowOpenHandler(({ url }) => {
    void shell.openExternal(url)
    return { action: 'deny' }
  })
  if (process.env['ELECTRON_RENDERER_URL']) {
    void win.loadURL(process.env['ELECTRON_RENDERER_URL'])
  } else {
    void win.loadFile(path.join(__dirname, '../renderer/index.html'))
  }
}

app.whenReady().then(() => {
  const ctx: AppContext = {
    db: openDb(path.join(app.getPath('userData'), 'gmail-native.db')),
    cfg: loadOAuthConfig(app.getAppPath()),
    cipher: safeStorageCipher(),
    broadcast,
  }
  registerIpc(ctx)
  createWindow()
})

app.on('window-all-closed', () => app.quit())
```

Replace `src/preload/index.ts` with:

```ts
import { contextBridge, ipcRenderer } from 'electron'
import type { StoreChangedEvent } from '../shared/types'

const api = {
  invoke: (channel: string, ...args: unknown[]): Promise<unknown> => ipcRenderer.invoke(channel, ...args),
  onStoreChanged: (cb: (ev: StoreChangedEvent) => void): (() => void) => {
    const listener = (_: unknown, ev: StoreChangedEvent) => cb(ev)
    ipcRenderer.on('store-changed', listener)
    return () => {
      ipcRenderer.removeListener('store-changed', listener)
    }
  },
}

contextBridge.exposeInMainWorld('gmailNative', api)

export type GmailNativeApi = typeof api
```

`src/renderer/src/api.ts`:

```ts
import type { AccountRow, StoreChangedEvent } from '../../shared/types'

declare global {
  interface Window {
    gmailNative: {
      invoke: (channel: string, ...args: unknown[]) => Promise<unknown>
      onStoreChanged: (cb: (ev: StoreChangedEvent) => void) => () => void
    }
  }
}

const invoke = <T>(channel: string, ...args: unknown[]): Promise<T> =>
  window.gmailNative.invoke(channel, ...args) as Promise<T>

export const onStoreChanged = (cb: (ev: StoreChangedEvent) => void): (() => void) =>
  window.gmailNative.onStoreChanged(cb)

export const api = {
  listAccounts: () => invoke<AccountRow[]>('accounts:list'),
  addAccount: () => invoke<AccountRow>('accounts:add'),
}
```

Replace `src/renderer/src/App.tsx` with:

```tsx
import { useEffect, useState } from 'react'
import type { AccountRow } from '../../shared/types'
import { api, onStoreChanged } from './api'

export default function App() {
  const [accounts, setAccounts] = useState<AccountRow[]>([])
  const [busy, setBusy] = useState(false)

  const reload = () => void api.listAccounts().then(setAccounts)

  useEffect(() => {
    reload()
    return onStoreChanged((ev) => {
      if (ev.scope === 'accounts') reload()
    })
  }, [])

  const addAccount = async () => {
    setBusy(true)
    try {
      await api.addAccount()
    } catch (e) {
      alert(`Adding account failed: ${String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div style={{ padding: 16, fontFamily: 'system-ui' }}>
      <h1>Gmail Native</h1>
      <button onClick={addAccount} disabled={busy}>
        {busy ? 'Waiting for browser consent…' : 'Add account'}
      </button>
      <ul>
        {accounts.map((a) => (
          <li key={a.id}>
            {a.email}
            {a.connectionState === 'reconnect_needed' && (
              <>
                {' '}
                — <button onClick={addAccount}>Reconnect</button>
              </>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}
```

- [ ] **Step 6: Verify Milestone 1 manually**

Run: `npm run typecheck` — expected: no errors.
Run: `npm test` — expected: all tests pass.
Run: `npm run dev`, then:

1. Click **Add account** → system browser opens Google consent → sign in with the personal Gmail → "Signed in" page → the email appears in the window.
2. Click **Add account** again → sign in with `luca.manuel@abovomaxlead.nl` (federates to Microsoft Entra in the browser — that is expected) → second email appears.
3. Quit and rerun `npm run dev` → both accounts still listed (tokens persisted).

If the work account cannot consent, note it and continue with the personal account (Workspace-admin allowlisting is a spec-documented risk, not a plan failure).

- [ ] **Step 7: Commit**

```bash
git add -- src/main src/preload src/renderer src/shared tests/token-provider.test.ts
git commit -m "feat: add multi-account oauth with encrypted token store"
```

**MILESTONE 1 (Auth) complete** — both accounts added, tokens persisted, profile emails shown.

---

### Task 7: Gmail REST client

**Files:**
- Create: `src/main/gmail/api-types.ts`, `src/main/gmail/client.ts`
- Test: `tests/gmail-client.test.ts`

**Interfaces:**
- Consumes: nothing project-internal at runtime; callers pass a token source (the `AccountTokenProvider` from Task 6 satisfies it structurally).
- Produces (used by sync, actions, sender):
  - `api-types.ts`: `GmailHeader`, `GmailPart`, `GmailApiMessage`, `GmailApiThread`, `GmailThreadStub`
  - `interface TokenSource { getAccessToken(force?: boolean): Promise<string> }`
  - `class GmailClient { constructor(tokens: TokenSource, fetchFn?, sleep?); getProfile(); listInboxThreads(maxResults?): Promise<GmailThreadStub[]>; getThreadMetadata(id): Promise<GmailApiThread>; getThreadFull(id): Promise<GmailApiThread>; modifyThread(id, addLabelIds, removeLabelIds); trashThread(id); sendMessage(raw, threadId?): Promise<{ id: string }>; getInboxLabel(): Promise<{ threadsUnread: number }> }`

- [ ] **Step 1: Write the failing test**

`tests/gmail-client.test.ts`:

```ts
import { expect, test } from 'vitest'
import { GmailClient } from '../src/main/gmail/client'

interface Call {
  url: string
  method: string
  auth: string | undefined
  body: string | undefined
}

function fakeGmail(responses: { status: number; body?: unknown }[]): { calls: Call[]; fn: typeof fetch } {
  const calls: Call[] = []
  const fn = (async (url: any, init: any) => {
    calls.push({
      url: String(url),
      method: init?.method ?? 'GET',
      auth: init?.headers?.Authorization,
      body: init?.body,
    })
    const r = responses[Math.min(calls.length - 1, responses.length - 1)]
    return new Response(JSON.stringify(r.body ?? {}), { status: r.status })
  }) as typeof fetch
  return { calls, fn }
}

const tokens = (list: string[]) => {
  let i = 0
  return { getAccessToken: async (force = false) => (force ? list[++i] : list[i]) }
}
const noSleep = async () => {}

test('requests carry the bearer token and hit the right URL', async () => {
  const { calls, fn } = fakeGmail([{ status: 200, body: { emailAddress: 'a@example.com' } }])
  const c = new GmailClient(tokens(['at-1']), fn, noSleep)
  expect((await c.getProfile()).emailAddress).toBe('a@example.com')
  expect(calls[0].url).toBe('https://gmail.googleapis.com/gmail/v1/users/me/profile')
  expect(calls[0].auth).toBe('Bearer at-1')
})

test('listInboxThreads returns [] when Gmail omits the threads key', async () => {
  const { calls, fn } = fakeGmail([{ status: 200, body: { resultSizeEstimate: 0 } }])
  const c = new GmailClient(tokens(['at-1']), fn, noSleep)
  expect(await c.listInboxThreads(25)).toEqual([])
  expect(calls[0].url).toContain('/threads?labelIds=INBOX&maxResults=25')
})

test('a 401 forces one token refresh and a retry', async () => {
  const { calls, fn } = fakeGmail([{ status: 401 }, { status: 200, body: { id: 't1' } }])
  const c = new GmailClient(tokens(['stale', 'fresh']), fn, noSleep)
  await c.getThreadFull('t1')
  expect(calls).toHaveLength(2)
  expect(calls[0].auth).toBe('Bearer stale')
  expect(calls[1].auth).toBe('Bearer fresh')
})

test('429 retries with backoff then succeeds', async () => {
  const { calls, fn } = fakeGmail([{ status: 429 }, { status: 429 }, { status: 200, body: { id: 't1' } }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await c.getThreadFull('t1')
  expect(calls).toHaveLength(3)
})

test('a persistent 500 eventually throws with the status in the message', async () => {
  const { fn } = fakeGmail([{ status: 500 }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await expect(c.getThreadFull('t1')).rejects.toThrow(/500/)
})

test('modifyThread and sendMessage POST the right JSON bodies', async () => {
  const { calls, fn } = fakeGmail([{ status: 200 }, { status: 200, body: { id: 'm-new' } }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await c.modifyThread('t1', ['UNREAD'], ['INBOX'])
  await c.sendMessage('RAW64', 't1')
  expect(calls[0].url).toContain('/threads/t1/modify')
  expect(JSON.parse(calls[0].body!)).toEqual({ addLabelIds: ['UNREAD'], removeLabelIds: ['INBOX'] })
  expect(calls[1].url).toContain('/messages/send')
  expect(JSON.parse(calls[1].body!)).toEqual({ raw: 'RAW64', threadId: 't1' })
})

test('getThreadMetadata asks for the display headers', async () => {
  const { calls, fn } = fakeGmail([{ status: 200, body: { id: 't1' } }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await c.getThreadMetadata('t1')
  expect(calls[0].url).toContain('format=metadata')
  for (const h of ['Subject', 'From', 'To', 'Date']) expect(calls[0].url).toContain(`metadataHeaders=${h}`)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/gmail-client.test.ts`
Expected: FAIL — cannot find module `../src/main/gmail/client`.

- [ ] **Step 3: Write the implementation**

`src/main/gmail/api-types.ts`:

```ts
export interface GmailHeader {
  name: string
  value: string
}

export interface GmailPart {
  mimeType: string
  filename?: string
  headers?: GmailHeader[]
  body?: { data?: string; attachmentId?: string; size?: number }
  parts?: GmailPart[]
}

export interface GmailApiMessage {
  id: string
  threadId: string
  labelIds?: string[]
  snippet?: string
  internalDate?: string
  payload?: GmailPart
}

export interface GmailApiThread {
  id: string
  messages?: GmailApiMessage[]
}

export interface GmailThreadStub {
  id: string
  snippet?: string
}
```

`src/main/gmail/client.ts`:

```ts
import type { GmailApiThread, GmailThreadStub } from './api-types'

const BASE = 'https://gmail.googleapis.com/gmail/v1/users/me'
const MAX_ATTEMPTS = 4
const RETRYABLE = new Set([429, 500, 502, 503])

export interface TokenSource {
  getAccessToken(force?: boolean): Promise<string>
}

export class GmailClient {
  constructor(
    private tokens: TokenSource,
    private fetchFn: typeof fetch = fetch,
    private sleep: (ms: number) => Promise<void> = (ms) => new Promise((r) => setTimeout(r, ms)),
  ) {}

  private async request<T>(method: string, path: string, body?: unknown): Promise<T> {
    let token = await this.tokens.getAccessToken()
    let refreshed = false
    for (let attempt = 0; ; attempt++) {
      const res = await this.fetchFn(`${BASE}${path}`, {
        method,
        headers: {
          Authorization: `Bearer ${token}`,
          ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
        },
        body: body !== undefined ? JSON.stringify(body) : undefined,
      })
      if (res.ok) {
        const text = await res.text()
        return (text ? JSON.parse(text) : undefined) as T
      }
      if (res.status === 401 && !refreshed) {
        refreshed = true
        token = await this.tokens.getAccessToken(true)
        continue
      }
      if (RETRYABLE.has(res.status) && attempt < MAX_ATTEMPTS - 1) {
        await this.sleep(500 * 2 ** attempt)
        continue
      }
      throw new Error(`Gmail API ${method} ${path} failed: ${res.status} ${await res.text()}`)
    }
  }

  getProfile(): Promise<{ emailAddress: string }> {
    return this.request('GET', '/profile')
  }

  async listInboxThreads(maxResults = 50): Promise<GmailThreadStub[]> {
    const r = await this.request<{ threads?: GmailThreadStub[] }>(
      'GET',
      `/threads?labelIds=INBOX&maxResults=${maxResults}`,
    )
    return r.threads ?? []
  }

  getThreadMetadata(id: string): Promise<GmailApiThread> {
    const headers = ['Subject', 'From', 'To', 'Date'].map((h) => `metadataHeaders=${h}`).join('&')
    return this.request('GET', `/threads/${id}?format=metadata&${headers}`)
  }

  getThreadFull(id: string): Promise<GmailApiThread> {
    return this.request('GET', `/threads/${id}?format=full`)
  }

  modifyThread(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown> {
    return this.request('POST', `/threads/${id}/modify`, { addLabelIds, removeLabelIds })
  }

  trashThread(id: string): Promise<unknown> {
    return this.request('POST', `/threads/${id}/trash`)
  }

  sendMessage(raw: string, threadId?: string): Promise<{ id: string }> {
    return this.request('POST', '/messages/send', threadId ? { raw, threadId } : { raw })
  }

  getInboxLabel(): Promise<{ threadsUnread: number }> {
    return this.request('GET', '/labels/INBOX')
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/gmail-client.test.ts`
Expected: 7 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/gmail/api-types.ts src/main/gmail/client.ts tests/gmail-client.test.ts
git commit -m "feat: add typed gmail rest client with retry and refresh"
```

---

### Task 8: Response mapping — Gmail JSON to store rows

**Files:**
- Create: `src/main/gmail/mapping.ts`, `src/shared/address.ts`, `tests/fixtures/thread-full.ts`, `tests/fixtures/thread-metadata.ts`
- Modify: `src/shared/types.ts` (add `AttachmentMeta`, `MessageRow`, `ThreadRow`)
- Test: `tests/mapping.test.ts`, `tests/address.test.ts`

**Interfaces:**
- Consumes: `GmailApiThread`, `GmailApiMessage`, `GmailPart`, `GmailHeader` (Task 7).
- Produces:
  - `src/shared/types.ts` additions:
    - `interface AttachmentMeta { filename: string; mimeType: string; sizeBytes: number; attachmentId: string }`
    - `interface MessageRow { id: string; threadId: string; from: string; to: string; cc: string; subject: string; date: number; messageIdHeader: string; referencesHeader: string; bodyHtml: string | null; bodyText: string | null; attachments: AttachmentMeta[] }`
    - `interface ThreadRow { id: string; snippet: string; subject: string; participants: string; lastMessageAt: number; unread: boolean; labelIds: string[] }`
  - `src/shared/address.ts`: `displayName(addr: string): string`, `emailOf(addr: string): string`, `splitAddresses(s: string): string[]`
  - `mapping.ts`: `decodeBase64Url(data: string): string`, `headerValue(headers, name): string`, `mapMessage(m: GmailApiMessage): MessageRow`, `mapThread(t: GmailApiThread): { thread: ThreadRow; messages: MessageRow[] }`

- [ ] **Step 1: Write the fixtures**

`tests/fixtures/thread-full.ts` (shape mirrors a real `threads.get?format=full` response; bodies are base64url like Gmail sends them):

```ts
import type { GmailApiThread } from '../../src/main/gmail/api-types'

const b64 = (s: string): string => Buffer.from(s, 'utf8').toString('base64url')

export const threadFull: GmailApiThread = {
  id: 't1',
  messages: [
    {
      id: 'm1',
      threadId: 't1',
      labelIds: ['INBOX'],
      snippet: 'First message',
      internalDate: '1720000000000',
      payload: {
        mimeType: 'multipart/alternative',
        headers: [
          { name: 'From', value: '"Ada Lovelace" <ada@example.com>' },
          { name: 'To', value: 'luca.manuel@abovomaxlead.nl' },
          { name: 'Subject', value: 'Quarterly numbers' },
          { name: 'Message-ID', value: '<msg-1@example.com>' },
        ],
        parts: [
          { mimeType: 'text/plain', body: { data: b64('Hello plain') } },
          { mimeType: 'text/html', body: { data: b64('<p>Hello <b>html</b></p>') } },
        ],
      },
    },
    {
      id: 'm2',
      threadId: 't1',
      labelIds: ['INBOX', 'UNREAD'],
      snippet: 'Latest reply',
      internalDate: '1720000100000',
      payload: {
        mimeType: 'multipart/mixed',
        headers: [
          { name: 'From', value: 'bob@example.com' },
          { name: 'To', value: '"Ada Lovelace" <ada@example.com>' },
          { name: 'Cc', value: 'luca.manuel@abovomaxlead.nl' },
          { name: 'Subject', value: 'Re: Quarterly numbers' },
          { name: 'Message-ID', value: '<msg-2@example.com>' },
          { name: 'References', value: '<msg-1@example.com>' },
        ],
        parts: [
          {
            mimeType: 'multipart/alternative',
            parts: [
              { mimeType: 'text/plain', body: { data: b64('Reply plain') } },
              { mimeType: 'text/html', body: { data: b64('<p>Reply html</p>') } },
            ],
          },
          {
            mimeType: 'application/pdf',
            filename: 'q3.pdf',
            body: { attachmentId: 'att-1', size: 12345 },
          },
        ],
      },
    },
  ],
}
```

`tests/fixtures/thread-metadata.ts` (shape of `threads.get?format=metadata` — headers only, no body parts):

```ts
import type { GmailApiThread } from '../../src/main/gmail/api-types'

export const threadMetadata: GmailApiThread = {
  id: 't1',
  messages: [
    {
      id: 'm1',
      threadId: 't1',
      labelIds: ['INBOX', 'UNREAD'],
      snippet: 'First message',
      internalDate: '1720000000000',
      payload: {
        mimeType: 'multipart/alternative',
        headers: [
          { name: 'From', value: '"Ada Lovelace" <ada@example.com>' },
          { name: 'To', value: 'luca.manuel@abovomaxlead.nl' },
          { name: 'Subject', value: 'Quarterly numbers' },
        ],
      },
    },
  ],
}
```

- [ ] **Step 2: Write the failing tests**

`tests/address.test.ts`:

```ts
import { expect, test } from 'vitest'
import { displayName, emailOf, splitAddresses } from '../src/shared/address'

test('displayName prefers the name part', () => {
  expect(displayName('"Ada Lovelace" <ada@example.com>')).toBe('Ada Lovelace')
  expect(displayName('Ada Lovelace <ada@example.com>')).toBe('Ada Lovelace')
  expect(displayName('ada@example.com')).toBe('ada@example.com')
})

test('emailOf extracts and lowercases the address', () => {
  expect(emailOf('"Ada" <ADA@Example.com>')).toBe('ada@example.com')
  expect(emailOf('ada@example.com')).toBe('ada@example.com')
})

test('splitAddresses splits a comma-separated header', () => {
  expect(splitAddresses('a@x.com, "B" <b@x.com>,c@x.com')).toEqual(['a@x.com', '"B" <b@x.com>', 'c@x.com'])
  expect(splitAddresses('')).toEqual([])
})
```

`tests/mapping.test.ts`:

```ts
import { expect, test } from 'vitest'
import { decodeBase64Url, headerValue, mapMessage, mapThread } from '../src/main/gmail/mapping'
import { threadFull } from './fixtures/thread-full'
import { threadMetadata } from './fixtures/thread-metadata'

test('decodeBase64Url round-trips utf8', () => {
  expect(decodeBase64Url(Buffer.from('héllo ✓', 'utf8').toString('base64url'))).toBe('héllo ✓')
})

test('headerValue is case-insensitive and defaults to empty', () => {
  const headers = [{ name: 'Message-ID', value: '<x@y>' }]
  expect(headerValue(headers, 'message-id')).toBe('<x@y>')
  expect(headerValue(headers, 'Subject')).toBe('')
  expect(headerValue(undefined, 'Subject')).toBe('')
})

test('mapMessage extracts headers, bodies and attachment metadata', () => {
  const m = mapMessage(threadFull.messages![1])
  expect(m.id).toBe('m2')
  expect(m.threadId).toBe('t1')
  expect(m.from).toBe('bob@example.com')
  expect(m.cc).toBe('luca.manuel@abovomaxlead.nl')
  expect(m.date).toBe(1720000100000)
  expect(m.messageIdHeader).toBe('<msg-2@example.com>')
  expect(m.referencesHeader).toBe('<msg-1@example.com>')
  expect(m.bodyText).toBe('Reply plain')
  expect(m.bodyHtml).toBe('<p>Reply html</p>')
  expect(m.attachments).toEqual([{ filename: 'q3.pdf', mimeType: 'application/pdf', sizeBytes: 12345, attachmentId: 'att-1' }])
})

test('mapThread aggregates subject, participants, unread and labels', () => {
  const { thread, messages } = mapThread(threadFull)
  expect(messages).toHaveLength(2)
  expect(thread.id).toBe('t1')
  expect(thread.subject).toBe('Quarterly numbers')
  expect(thread.snippet).toBe('Latest reply')
  expect(thread.lastMessageAt).toBe(1720000100000)
  expect(thread.unread).toBe(true)
  expect(thread.labelIds.sort()).toEqual(['INBOX', 'UNREAD'])
  expect(thread.participants).toBe('Ada Lovelace, bob@example.com')
})

test('mapThread works on metadata-format threads (no bodies)', () => {
  const { thread, messages } = mapThread(threadMetadata)
  expect(thread.subject).toBe('Quarterly numbers')
  expect(thread.unread).toBe(true)
  expect(messages[0].bodyHtml).toBeNull()
  expect(messages[0].bodyText).toBeNull()
})
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `npm test -- tests/mapping.test.ts tests/address.test.ts`
Expected: FAIL — cannot find modules `../src/main/gmail/mapping` and `../src/shared/address`.

- [ ] **Step 4: Write the implementation**

Add to `src/shared/types.ts`:

```ts
export interface AttachmentMeta {
  filename: string
  mimeType: string
  sizeBytes: number
  attachmentId: string
}

export interface MessageRow {
  id: string
  threadId: string
  from: string
  to: string
  cc: string
  subject: string
  date: number
  messageIdHeader: string
  referencesHeader: string
  bodyHtml: string | null
  bodyText: string | null
  attachments: AttachmentMeta[]
}

export interface ThreadRow {
  id: string
  snippet: string
  subject: string
  participants: string
  lastMessageAt: number
  unread: boolean
  labelIds: string[]
}
```

`src/shared/address.ts`:

```ts
// Minimal RFC 5322 handling — good enough for display and reply prefill.
// Known v1 limit: splitAddresses breaks on quoted names containing commas.

export function displayName(addr: string): string {
  const m = addr.match(/^\s*"?([^"<]*?)"?\s*<.*>\s*$/)
  const name = m?.[1]?.trim()
  return name || addr.replace(/[<>]/g, '').trim()
}

export function emailOf(addr: string): string {
  const m = addr.match(/<([^>]+)>/)
  return (m ? m[1] : addr).trim().toLowerCase()
}

export function splitAddresses(s: string): string[] {
  return s
    .split(',')
    .map((x) => x.trim())
    .filter(Boolean)
}
```

`src/main/gmail/mapping.ts`:

```ts
import type { GmailApiMessage, GmailApiThread, GmailHeader, GmailPart } from './api-types'
import type { MessageRow, ThreadRow, AttachmentMeta } from '../../shared/types'
import { displayName } from '../../shared/address'

export function decodeBase64Url(data: string): string {
  return Buffer.from(data, 'base64url').toString('utf8')
}

export function headerValue(headers: GmailHeader[] | undefined, name: string): string {
  return headers?.find((h) => h.name.toLowerCase() === name.toLowerCase())?.value ?? ''
}

function collectParts(part: GmailPart | undefined, out: GmailPart[]): void {
  if (!part) return
  out.push(part)
  for (const p of part.parts ?? []) collectParts(p, out)
}

export function mapMessage(m: GmailApiMessage): MessageRow {
  const headers = m.payload?.headers
  const parts: GmailPart[] = []
  collectParts(m.payload, parts)

  const bodyOf = (mime: string): string | null => {
    const p = parts.find((x) => x.mimeType === mime && x.body?.data && !x.filename)
    return p?.body?.data ? decodeBase64Url(p.body.data) : null
  }

  const attachments: AttachmentMeta[] = parts
    .filter((p) => p.filename && p.body?.attachmentId)
    .map((p) => ({
      filename: p.filename!,
      mimeType: p.mimeType,
      sizeBytes: p.body?.size ?? 0,
      attachmentId: p.body!.attachmentId!,
    }))

  return {
    id: m.id,
    threadId: m.threadId,
    from: headerValue(headers, 'From'),
    to: headerValue(headers, 'To'),
    cc: headerValue(headers, 'Cc'),
    subject: headerValue(headers, 'Subject'),
    date: Number(m.internalDate ?? 0),
    messageIdHeader: headerValue(headers, 'Message-ID'),
    referencesHeader: headerValue(headers, 'References'),
    bodyHtml: bodyOf('text/html'),
    bodyText: bodyOf('text/plain'),
    attachments,
  }
}

export function mapThread(t: GmailApiThread): { thread: ThreadRow; messages: MessageRow[] } {
  const apiMessages = t.messages ?? []
  const messages = apiMessages.map(mapMessage)
  const labelIds = [...new Set(apiMessages.flatMap((m) => m.labelIds ?? []))]
  const participants = [...new Set(messages.map((r) => displayName(r.from)).filter(Boolean))].join(', ')
  return {
    thread: {
      id: t.id,
      snippet: apiMessages[apiMessages.length - 1]?.snippet ?? '',
      subject: messages[0]?.subject ?? '',
      participants,
      lastMessageAt: Math.max(0, ...messages.map((r) => r.date)),
      unread: labelIds.includes('UNREAD'),
      labelIds,
    },
    messages,
  }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `npm test -- tests/mapping.test.ts tests/address.test.ts`
Expected: 8 passed.

- [ ] **Step 6: Commit**

```bash
git add -- src/main/gmail/mapping.ts src/shared/address.ts src/shared/types.ts tests/mapping.test.ts tests/address.test.ts tests/fixtures
git commit -m "feat: map gmail api responses to store rows"
```

---

### Task 9: Threads store module

**Files:**
- Create: `src/main/store/threads.ts`
- Test: `tests/threads-store.test.ts`

**Interfaces:**
- Consumes: `DB` (Task 2), `ThreadRow`/`MessageRow` (Task 8), test fixtures via `mapThread`.
- Produces (used by sync, actions, IPC):
  - `upsertThread(db, accountId: number, t: ThreadRow): void`
  - `upsertMessages(db, accountId: number, msgs: MessageRow[]): void`
  - `listThreads(db, accountId: number, limit?: number): ThreadRow[]` — INBOX threads, newest first
  - `getThread(db, accountId: number, threadId: string): ThreadRow | null`
  - `getMessages(db, accountId: number, threadId: string): MessageRow[]` — oldest first
  - `setThreadLabels(db, accountId, threadId, add: string[], remove: string[]): void` — also recomputes the `unread` flag from labels
  - `deleteThreadRows(db, accountId, threadId): void`
  - `inboxUnreadCount(db, accountId): number`

- [ ] **Step 1: Write the failing test**

`tests/threads-store.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import {
  deleteThreadRows,
  getMessages,
  getThread,
  inboxUnreadCount,
  listThreads,
  setThreadLabels,
  upsertMessages,
  upsertThread,
} from '../src/main/store/threads'
import { mapThread } from '../src/main/gmail/mapping'
import { threadFull } from './fixtures/thread-full'
import type { ThreadRow } from '../src/shared/types'

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  return { db, accountId: upsertAccount(db, 'a@example.com', Buffer.from('rt')).id }
}

const mkThread = (over: Partial<ThreadRow>): ThreadRow => ({
  id: 'tX',
  snippet: 's',
  subject: 'subj',
  participants: 'p',
  lastMessageAt: 1,
  unread: false,
  labelIds: ['INBOX'],
  ...over,
})

test('upsert + listThreads returns INBOX threads newest first', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't-old', lastMessageAt: 100 }))
  upsertThread(db, accountId, mkThread({ id: 't-new', lastMessageAt: 200 }))
  upsertThread(db, accountId, mkThread({ id: 't-archived', lastMessageAt: 300, labelIds: ['SENT'] }))
  expect(listThreads(db, accountId).map((t) => t.id)).toEqual(['t-new', 't-old'])
})

test('upsertThread twice keeps one row with updated fields', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', snippet: 'first' }))
  upsertThread(db, accountId, mkThread({ id: 't1', snippet: 'second', unread: true }))
  const t = getThread(db, accountId, 't1')!
  expect(t.snippet).toBe('second')
  expect(t.unread).toBe(true)
  expect(listThreads(db, accountId)).toHaveLength(1)
})

test('messages round-trip through the store', () => {
  const { db, accountId } = setup()
  const { thread, messages } = mapThread(threadFull)
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  const back = getMessages(db, accountId, 't1')
  expect(back).toHaveLength(2)
  expect(back[0].id).toBe('m1') // oldest first
  expect(back[1].bodyHtml).toBe('<p>Reply html</p>')
  expect(back[1].attachments[0].filename).toBe('q3.pdf')
})

test('setThreadLabels updates labels and derives unread', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', unread: true, labelIds: ['INBOX', 'UNREAD'] }))
  setThreadLabels(db, accountId, 't1', [], ['UNREAD'])
  expect(getThread(db, accountId, 't1')!.unread).toBe(false)
  setThreadLabels(db, accountId, 't1', ['UNREAD'], [])
  expect(getThread(db, accountId, 't1')!.unread).toBe(true)
  setThreadLabels(db, accountId, 't1', [], ['INBOX'])
  expect(listThreads(db, accountId)).toHaveLength(0) // archived → out of inbox
})

test('deleteThreadRows removes the thread and its messages', () => {
  const { db, accountId } = setup()
  const { thread, messages } = mapThread(threadFull)
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  deleteThreadRows(db, accountId, 't1')
  expect(getThread(db, accountId, 't1')).toBeNull()
  expect(getMessages(db, accountId, 't1')).toHaveLength(0)
})

test('inboxUnreadCount counts unread INBOX threads only', () => {
  const { db, accountId } = setup()
  upsertThread(db, accountId, mkThread({ id: 't1', unread: true, labelIds: ['INBOX', 'UNREAD'] }))
  upsertThread(db, accountId, mkThread({ id: 't2', unread: false }))
  upsertThread(db, accountId, mkThread({ id: 't3', unread: true, labelIds: ['UNREAD'] }))
  expect(inboxUnreadCount(db, accountId)).toBe(1)
})

test('accounts are isolated from each other', () => {
  const { db, accountId } = setup()
  const other = upsertAccount(db, 'b@example.com', Buffer.from('rt2')).id
  upsertThread(db, accountId, mkThread({ id: 't1' }))
  expect(listThreads(db, other)).toHaveLength(0)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/threads-store.test.ts`
Expected: FAIL — cannot find module `../src/main/store/threads`.

- [ ] **Step 3: Write the implementation**

`src/main/store/threads.ts`:

```ts
import type { DB } from './db'
import type { MessageRow, ThreadRow, AttachmentMeta } from '../../shared/types'

interface RawThread {
  id: string
  snippet: string
  subject: string
  participants: string
  last_message_at: number
  unread: number
  label_ids: string
}

interface RawMessage {
  id: string
  thread_id: string
  from_addr: string
  to_addrs: string
  cc_addrs: string
  subject: string
  date: number
  message_id_header: string
  references_header: string
  body_html: string | null
  body_text: string | null
  attachments: string
}

const THREAD_COLS = 'id, snippet, subject, participants, last_message_at, unread, label_ids'
const MESSAGE_COLS =
  'id, thread_id, from_addr, to_addrs, cc_addrs, subject, date, message_id_header, references_header, body_html, body_text, attachments'

function toThread(r: RawThread): ThreadRow {
  return {
    id: r.id,
    snippet: r.snippet,
    subject: r.subject,
    participants: r.participants,
    lastMessageAt: r.last_message_at,
    unread: r.unread === 1,
    labelIds: JSON.parse(r.label_ids) as string[],
  }
}

function toMessage(r: RawMessage): MessageRow {
  return {
    id: r.id,
    threadId: r.thread_id,
    from: r.from_addr,
    to: r.to_addrs,
    cc: r.cc_addrs,
    subject: r.subject,
    date: r.date,
    messageIdHeader: r.message_id_header,
    referencesHeader: r.references_header,
    bodyHtml: r.body_html,
    bodyText: r.body_text,
    attachments: JSON.parse(r.attachments) as AttachmentMeta[],
  }
}

export function upsertThread(db: DB, accountId: number, t: ThreadRow): void {
  db.prepare(
    `INSERT INTO threads (account_id, ${THREAD_COLS})
     VALUES (?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET
       snippet = excluded.snippet, subject = excluded.subject, participants = excluded.participants,
       last_message_at = excluded.last_message_at, unread = excluded.unread, label_ids = excluded.label_ids`,
  ).run(accountId, t.id, t.snippet, t.subject, t.participants, t.lastMessageAt, t.unread ? 1 : 0, JSON.stringify(t.labelIds))
}

export function upsertMessages(db: DB, accountId: number, msgs: MessageRow[]): void {
  const stmt = db.prepare(
    `INSERT INTO messages (account_id, ${MESSAGE_COLS})
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET
       thread_id = excluded.thread_id, from_addr = excluded.from_addr, to_addrs = excluded.to_addrs,
       cc_addrs = excluded.cc_addrs, subject = excluded.subject, date = excluded.date,
       message_id_header = excluded.message_id_header, references_header = excluded.references_header,
       body_html = excluded.body_html, body_text = excluded.body_text, attachments = excluded.attachments`,
  )
  db.transaction(() => {
    for (const m of msgs) {
      stmt.run(
        accountId, m.id, m.threadId, m.from, m.to, m.cc, m.subject, m.date,
        m.messageIdHeader, m.referencesHeader, m.bodyHtml, m.bodyText, JSON.stringify(m.attachments),
      )
    }
  })()
}

export function listThreads(db: DB, accountId: number, limit = 50): ThreadRow[] {
  const rows = db
    .prepare(
      `SELECT ${THREAD_COLS} FROM threads
       WHERE account_id = ?
         AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'INBOX')
       ORDER BY last_message_at DESC
       LIMIT ?`,
    )
    .all(accountId, limit) as RawThread[]
  return rows.map(toThread)
}

export function getThread(db: DB, accountId: number, threadId: string): ThreadRow | null {
  const r = db.prepare(`SELECT ${THREAD_COLS} FROM threads WHERE account_id = ? AND id = ?`).get(accountId, threadId) as
    | RawThread
    | undefined
  return r ? toThread(r) : null
}

export function getMessages(db: DB, accountId: number, threadId: string): MessageRow[] {
  const rows = db
    .prepare(`SELECT ${MESSAGE_COLS} FROM messages WHERE account_id = ? AND thread_id = ? ORDER BY date ASC`)
    .all(accountId, threadId) as RawMessage[]
  return rows.map(toMessage)
}

export function setThreadLabels(db: DB, accountId: number, threadId: string, add: string[], remove: string[]): void {
  const t = getThread(db, accountId, threadId)
  if (!t) return
  const labels = new Set(t.labelIds)
  for (const l of add) labels.add(l)
  for (const l of remove) labels.delete(l)
  db.prepare(`UPDATE threads SET label_ids = ?, unread = ? WHERE account_id = ? AND id = ?`).run(
    JSON.stringify([...labels]),
    labels.has('UNREAD') ? 1 : 0,
    accountId,
    threadId,
  )
}

export function deleteThreadRows(db: DB, accountId: number, threadId: string): void {
  db.transaction(() => {
    db.prepare(`DELETE FROM messages WHERE account_id = ? AND thread_id = ?`).run(accountId, threadId)
    db.prepare(`DELETE FROM threads WHERE account_id = ? AND id = ?`).run(accountId, threadId)
  })()
}

export function inboxUnreadCount(db: DB, accountId: number): number {
  const r = db
    .prepare(
      `SELECT COUNT(*) AS n FROM threads
       WHERE account_id = ? AND unread = 1
         AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'INBOX')`,
    )
    .get(accountId) as { n: number }
  return r.n
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/threads-store.test.ts`
Expected: 7 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/store/threads.ts tests/threads-store.test.ts
git commit -m "feat: add threads and messages store module"
```

---

### Task 10: Fetch-on-demand inbox sync

**Files:**
- Create: `src/main/sync/inbox.ts`
- Test: `tests/inbox-sync.test.ts`

**Interfaces:**
- Consumes: `DB`, threads store (Task 9), `mapThread` (Task 8), `GmailApiThread`/`GmailThreadStub` (Task 7).
- Produces (used by IPC and the poller):
  - `interface ThreadFetcher { listInboxThreads(maxResults?: number): Promise<GmailThreadStub[]>; getThreadMetadata(id: string): Promise<GmailApiThread>; getThreadFull(id: string): Promise<GmailApiThread> }` — `GmailClient` satisfies this structurally
  - `refreshInbox(db, accountId, client: ThreadFetcher, notify: () => void): Promise<void>`
  - `openThread(db, accountId, threadId, client: ThreadFetcher, notify: () => void): Promise<void>`

- [ ] **Step 1: Write the failing test**

`tests/inbox-sync.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getMessages, getThread, listThreads } from '../src/main/store/threads'
import { openThread, refreshInbox, type ThreadFetcher } from '../src/main/sync/inbox'
import { threadFull } from './fixtures/thread-full'
import { threadMetadata } from './fixtures/thread-metadata'

function fakeFetcher(): ThreadFetcher {
  return {
    listInboxThreads: async () => [{ id: 't1', snippet: 'First message' }],
    getThreadMetadata: async () => threadMetadata,
    getThreadFull: async () => threadFull,
  }
}

test('refreshInbox upserts thread rows and notifies', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  let notified = 0
  await refreshInbox(db, accountId, fakeFetcher(), () => notified++)
  const threads = listThreads(db, accountId)
  expect(threads).toHaveLength(1)
  expect(threads[0].subject).toBe('Quarterly numbers')
  expect(notified).toBe(1)
  const state = db.prepare(`SELECT inbox_fetched_at FROM sync_state WHERE account_id = ?`).get(accountId) as {
    inbox_fetched_at: number
  }
  expect(state.inbox_fetched_at).toBeGreaterThan(0)
})

test('refreshInbox does NOT overwrite full message bodies already stored', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  await openThread(db, accountId, 't1', fakeFetcher(), () => {})
  await refreshInbox(db, accountId, fakeFetcher(), () => {})
  expect(getMessages(db, accountId, 't1')[1].bodyHtml).toBe('<p>Reply html</p>')
})

test('openThread stores full bodies and the thread row', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  let notified = 0
  await openThread(db, accountId, 't1', fakeFetcher(), () => notified++)
  expect(getThread(db, accountId, 't1')!.snippet).toBe('Latest reply')
  expect(getMessages(db, accountId, 't1')).toHaveLength(2)
  expect(notified).toBe(1)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/inbox-sync.test.ts`
Expected: FAIL — cannot find module `../src/main/sync/inbox`.

- [ ] **Step 3: Write the implementation**

`src/main/sync/inbox.ts`:

```ts
import type { DB } from '../store/db'
import type { GmailApiThread, GmailThreadStub } from '../gmail/api-types'
import { mapThread } from '../gmail/mapping'
import { upsertMessages, upsertThread } from '../store/threads'

export interface ThreadFetcher {
  listInboxThreads(maxResults?: number): Promise<GmailThreadStub[]>
  getThreadMetadata(id: string): Promise<GmailApiThread>
  getThreadFull(id: string): Promise<GmailApiThread>
}

const INBOX_PAGE_SIZE = 50

// Metadata-format responses carry no bodies, so refreshInbox only writes
// thread rows — message rows (with bodies) are only written by openThread.
export async function refreshInbox(db: DB, accountId: number, client: ThreadFetcher, notify: () => void): Promise<void> {
  const stubs = await client.listInboxThreads(INBOX_PAGE_SIZE)
  for (const stub of stubs) {
    const { thread } = mapThread(await client.getThreadMetadata(stub.id))
    upsertThread(db, accountId, thread)
  }
  db.prepare(
    `INSERT INTO sync_state (account_id, inbox_fetched_at) VALUES (?, unixepoch())
     ON CONFLICT(account_id) DO UPDATE SET inbox_fetched_at = unixepoch()`,
  ).run(accountId)
  notify()
}

export async function openThread(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadFetcher,
  notify: () => void,
): Promise<void> {
  const { thread, messages } = mapThread(await client.getThreadFull(threadId))
  upsertThread(db, accountId, thread)
  upsertMessages(db, accountId, messages)
  notify()
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/inbox-sync.test.ts`
Expected: 3 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/sync/inbox.ts tests/inbox-sync.test.ts
git commit -m "feat: add fetch-on-demand inbox sync"
```

---

### Task 11: Read UI — thread list, thread reader, sandboxed message body — **Milestone 2: Read**

**Files:**
- Create: `src/main/store/images.ts`, `src/renderer/src/components/AccountSwitcher.tsx`, `src/renderer/src/components/ThreadList.tsx`, `src/renderer/src/components/ThreadReader.tsx`
- Modify: `src/main/ipc.ts` (clientFor + read-path handlers), `src/renderer/src/api.ts`, `src/renderer/src/App.tsx`
- Test: `tests/images-store.test.ts`

**Interfaces:**
- Consumes: threads store (Task 9), sync (Task 10), `GmailClient` (Task 7), `AccountTokenProvider` (Task 6), `emailOf` (Task 8).
- Produces:
  - `images.ts`: `isImageAllowed(db, accountId: number, senderEmail: string): boolean`, `allowImages(db, accountId: number, senderEmail: string): void`
  - `ipc.ts` export: `clientFor(ctx: AppContext, accountId: number): GmailClient` (cached per account; on auth failure the provider flips the account to `reconnect_needed` and broadcasts)
  - New IPC channels: `inbox:refresh(accountId)`, `threads:list(accountId) → ThreadRow[]`, `thread:open(accountId, threadId) → { thread: ThreadRow; messages: MessageRow[] }`, `images:isAllowed(accountId, senderEmail) → boolean`, `images:allow(accountId, senderEmail)`
  - Renderer components with the props shown in Step 4 (later tasks extend them).

- [ ] **Step 1: Write the failing test for the images store**

`tests/images-store.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { allowImages, isImageAllowed } from '../src/main/store/images'

test('image allowance is per account and per sender, and idempotent', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@example.com', Buffer.from('rt')).id
  expect(isImageAllowed(db, a, 'news@shop.com')).toBe(false)
  allowImages(db, a, 'news@shop.com')
  allowImages(db, a, 'news@shop.com') // second call must not throw
  expect(isImageAllowed(db, a, 'news@shop.com')).toBe(true)
  expect(isImageAllowed(db, b, 'news@shop.com')).toBe(false)
})
```

- [ ] **Step 2: Run test to verify it fails, then implement the images store**

Run: `npm test -- tests/images-store.test.ts` — expected FAIL (module not found).

`src/main/store/images.ts`:

```ts
import type { DB } from './db'

export function isImageAllowed(db: DB, accountId: number, senderEmail: string): boolean {
  return (
    db
      .prepare(`SELECT 1 FROM image_allowances WHERE account_id = ? AND sender_email = ?`)
      .get(accountId, senderEmail.toLowerCase()) !== undefined
  )
}

export function allowImages(db: DB, accountId: number, senderEmail: string): void {
  db.prepare(`INSERT OR IGNORE INTO image_allowances (account_id, sender_email) VALUES (?, ?)`).run(
    accountId,
    senderEmail.toLowerCase(),
  )
}
```

Run: `npm test -- tests/images-store.test.ts` — expected: 1 passed.

- [ ] **Step 3: Add clientFor and the read-path IPC handlers**

In `src/main/ipc.ts`, add these imports at the top:

```ts
import { GmailClient } from './gmail/client'
import { AccountTokenProvider } from './auth/token-provider'
import { openThread, refreshInbox } from './sync/inbox'
import { getMessages, getThread, listThreads } from './store/threads'
import { allowImages, isImageAllowed } from './store/images'
```

Add above `registerIpc`:

```ts
const clients = new Map<number, GmailClient>()

export function clientFor(ctx: AppContext, accountId: number): GmailClient {
  let client = clients.get(accountId)
  if (!client) {
    const provider = new AccountTokenProvider(ctx.db, accountId, ctx.cfg, ctx.cipher, () =>
      ctx.broadcast({ scope: 'accounts' }),
    )
    client = new GmailClient(provider)
    clients.set(accountId, client)
  }
  return client
}
```

Add inside `registerIpc(ctx)`, after the existing handlers:

```ts
  ipcMain.handle('inbox:refresh', (_e, accountId: number) =>
    refreshInbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  ipcMain.handle('threads:list', (_e, accountId: number) => listThreads(ctx.db, accountId))

  ipcMain.handle('thread:open', async (_e, accountId: number, threadId: string) => {
    await openThread(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    )
    return { thread: getThread(ctx.db, accountId, threadId), messages: getMessages(ctx.db, accountId, threadId) }
  })

  ipcMain.handle('images:isAllowed', (_e, accountId: number, senderEmail: string) =>
    isImageAllowed(ctx.db, accountId, senderEmail),
  )

  ipcMain.handle('images:allow', (_e, accountId: number, senderEmail: string) => {
    allowImages(ctx.db, accountId, senderEmail)
  })
```

Extend the `api` object in `src/renderer/src/api.ts` (and its type imports):

```ts
import type { AccountRow, MessageRow, StoreChangedEvent, ThreadRow } from '../../shared/types'
```

```ts
  refreshInbox: (accountId: number) => invoke<void>('inbox:refresh', accountId),
  listThreads: (accountId: number) => invoke<ThreadRow[]>('threads:list', accountId),
  openThread: (accountId: number, threadId: string) =>
    invoke<{ thread: ThreadRow; messages: MessageRow[] }>('thread:open', accountId, threadId),
  isImageAllowed: (accountId: number, senderEmail: string) => invoke<boolean>('images:isAllowed', accountId, senderEmail),
  allowImages: (accountId: number, senderEmail: string) => invoke<void>('images:allow', accountId, senderEmail),
```

- [ ] **Step 4: Build the read UI**

`src/renderer/src/components/AccountSwitcher.tsx`:

```tsx
import type { AccountRow } from '../../../shared/types'

export function AccountSwitcher({
  accounts,
  selectedId,
  unreadCounts,
  busy,
  onSelect,
  onAdd,
}: {
  accounts: AccountRow[]
  selectedId: number | null
  unreadCounts: Record<number, number>
  busy: boolean
  onSelect: (id: number) => void
  onAdd: () => void
}) {
  return (
    <div style={{ borderBottom: '1px solid #ddd', padding: 8, display: 'flex', gap: 8, alignItems: 'center' }}>
      {accounts.map((a) => (
        <button
          key={a.id}
          onClick={() => onSelect(a.id)}
          style={{ fontWeight: a.id === selectedId ? 'bold' : 'normal' }}
        >
          {a.email}
          {(unreadCounts[a.id] ?? 0) > 0 && ` (${unreadCounts[a.id]})`}
          {a.connectionState === 'reconnect_needed' && ' ⚠ reconnect'}
        </button>
      ))}
      <button onClick={onAdd} disabled={busy}>
        {busy ? 'Waiting for consent…' : '+ Add account'}
      </button>
    </div>
  )
}
```

`src/renderer/src/components/ThreadList.tsx`:

```tsx
import type { ThreadRow } from '../../../shared/types'

export function ThreadList({
  threads,
  selectedId,
  onSelect,
  onRefresh,
  onArchive,
  onTrash,
  onToggleRead,
}: {
  threads: ThreadRow[]
  selectedId: string | null
  onSelect: (id: string) => void
  onRefresh: () => void
  onArchive?: (id: string) => void
  onTrash?: (id: string) => void
  onToggleRead?: (t: ThreadRow) => void
}) {
  return (
    <div style={{ width: 380, borderRight: '1px solid #ddd', overflowY: 'auto', flexShrink: 0 }}>
      <div style={{ padding: 8 }}>
        <button onClick={onRefresh}>↻ Refresh</button>
      </div>
      {threads.length === 0 && <p style={{ padding: 8, color: '#888' }}>No threads — hit Refresh.</p>}
      {threads.map((t) => (
        <div
          key={t.id}
          onClick={() => onSelect(t.id)}
          style={{
            padding: 8,
            borderBottom: '1px solid #eee',
            cursor: 'pointer',
            background: t.id === selectedId ? '#e8f0fe' : undefined,
            fontWeight: t.unread ? 'bold' : 'normal',
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8 }}>
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{t.participants}</span>
            <span style={{ color: '#888', fontSize: 12, flexShrink: 0 }}>
              {new Date(t.lastMessageAt).toLocaleDateString()}
            </span>
          </div>
          <div style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{t.subject}</div>
          <div style={{ color: '#888', fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
            {t.snippet}
          </div>
          {(onArchive || onTrash || onToggleRead) && (
            <div style={{ display: 'flex', gap: 6, marginTop: 4 }} onClick={(e) => e.stopPropagation()}>
              {onArchive && <button onClick={() => onArchive(t.id)}>Archive</button>}
              {onTrash && <button onClick={() => onTrash(t.id)}>Delete</button>}
              {onToggleRead && (
                <button onClick={() => onToggleRead(t)}>{t.unread ? 'Mark read' : 'Mark unread'}</button>
              )}
            </div>
          )}
        </div>
      ))}
    </div>
  )
}
```

`src/renderer/src/components/ThreadReader.tsx`:

```tsx
import { useEffect, useState } from 'react'
import type { MessageRow, ThreadRow } from '../../../shared/types'
import { displayName, emailOf } from '../../../shared/address'
import { api } from '../api'

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

function MessageBody({ html, text, imagesAllowed }: { html: string | null; text: string | null; imagesAllowed: boolean }) {
  // Remote images are blocked by CSP unless the sender is allowed. Scripts
  // are always blocked by the sandbox attribute (no allow-scripts).
  const imgSrc = imagesAllowed ? "img-src * data:" : "img-src data:"
  const doc = [
    '<!doctype html><html><head>',
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; ${imgSrc}; style-src 'unsafe-inline'">`,
    '<base target="_blank">',
    '</head><body style="font-family: system-ui; margin: 8px">',
    html ?? `<pre style="white-space: pre-wrap">${escapeHtml(text ?? '')}</pre>`,
    '</body></html>',
  ].join('')
  return (
    <iframe
      sandbox="allow-popups allow-popups-to-escape-sandbox"
      srcDoc={doc}
      style={{ width: '100%', height: 420, border: '1px solid #eee', background: 'white' }}
    />
  )
}

function MessageView({
  accountId,
  msg,
  onReply,
}: {
  accountId: number
  msg: MessageRow
  onReply?: (msg: MessageRow, all: boolean) => void
}) {
  const [imagesAllowed, setImagesAllowed] = useState(false)
  const sender = emailOf(msg.from)

  useEffect(() => {
    setImagesAllowed(false)
    void api.isImageAllowed(accountId, sender).then(setImagesAllowed)
  }, [accountId, msg.id, sender])

  const allowSender = () => void api.allowImages(accountId, sender).then(() => setImagesAllowed(true))

  return (
    <div style={{ marginBottom: 16 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline', gap: 8 }}>
        <div>
          <b>{displayName(msg.from)}</b> <span style={{ color: '#888' }}>&lt;{sender}&gt;</span>
          <div style={{ color: '#888', fontSize: 13 }}>to {msg.to}{msg.cc && `, cc ${msg.cc}`}</div>
        </div>
        <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexShrink: 0 }}>
          <span style={{ color: '#888', fontSize: 13 }}>{new Date(msg.date).toLocaleString()}</span>
          {onReply && <button onClick={() => onReply(msg, false)}>Reply</button>}
          {onReply && <button onClick={() => onReply(msg, true)}>Reply all</button>}
        </div>
      </div>
      {!imagesAllowed && msg.bodyHtml && (
        <button style={{ margin: '4px 0' }} onClick={allowSender}>
          Load remote images from {sender}
        </button>
      )}
      <MessageBody html={msg.bodyHtml} text={msg.bodyText} imagesAllowed={imagesAllowed} />
      {msg.attachments.length > 0 && (
        <div style={{ fontSize: 13, color: '#555' }}>
          📎 {msg.attachments.map((a) => `${a.filename} (${Math.round(a.sizeBytes / 1024)} KB)`).join(', ')}
        </div>
      )}
    </div>
  )
}

export function ThreadReader({
  accountId,
  thread,
  messages,
  onReply,
}: {
  accountId: number
  thread: ThreadRow
  messages: MessageRow[]
  onReply?: (msg: MessageRow, all: boolean) => void
}) {
  return (
    <div style={{ flex: 1, overflowY: 'auto', padding: 16 }}>
      <h2 style={{ marginTop: 0 }}>{thread.subject || '(no subject)'}</h2>
      {messages.map((m) => (
        <MessageView key={m.id} accountId={accountId} msg={m} onReply={onReply} />
      ))}
    </div>
  )
}
```

Replace `src/renderer/src/App.tsx` with:

```tsx
import { useCallback, useEffect, useState } from 'react'
import type { AccountRow, MessageRow, ThreadRow } from '../../shared/types'
import { api, onStoreChanged } from './api'
import { AccountSwitcher } from './components/AccountSwitcher'
import { ThreadList } from './components/ThreadList'
import { ThreadReader } from './components/ThreadReader'

export default function App() {
  const [accounts, setAccounts] = useState<AccountRow[]>([])
  const [selectedAccountId, setSelectedAccountId] = useState<number | null>(null)
  const [threads, setThreads] = useState<ThreadRow[]>([])
  const [openedThread, setOpenedThread] = useState<{ thread: ThreadRow; messages: MessageRow[] } | null>(null)
  const [busy, setBusy] = useState(false)

  const reloadAccounts = useCallback(() => {
    void api.listAccounts().then((list) => {
      setAccounts(list)
      setSelectedAccountId((cur) => cur ?? list[0]?.id ?? null)
    })
  }, [])

  const reloadThreads = useCallback((accountId: number) => {
    void api.listThreads(accountId).then(setThreads)
  }, [])

  useEffect(() => {
    reloadAccounts()
    return onStoreChanged((ev) => {
      if (ev.scope === 'accounts') reloadAccounts()
      if (ev.scope === 'threads') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) reloadThreads(cur)
          return cur
        })
      }
    })
  }, [reloadAccounts, reloadThreads])

  useEffect(() => {
    setThreads([])
    setOpenedThread(null)
    if (selectedAccountId !== null) {
      reloadThreads(selectedAccountId)
      void api.refreshInbox(selectedAccountId).catch((e) => console.error('refresh failed', e))
    }
  }, [selectedAccountId, reloadThreads])

  const addAccount = async () => {
    setBusy(true)
    try {
      await api.addAccount()
    } catch (e) {
      alert(`Adding account failed: ${String(e)}`)
    } finally {
      setBusy(false)
    }
  }

  const openThread = (threadId: string) => {
    if (selectedAccountId === null) return
    void api
      .openThread(selectedAccountId, threadId)
      .then(setOpenedThread)
      .catch((e) => console.error('open failed', e))
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100vh', fontFamily: 'system-ui' }}>
      <AccountSwitcher
        accounts={accounts}
        selectedId={selectedAccountId}
        unreadCounts={{}}
        busy={busy}
        onSelect={setSelectedAccountId}
        onAdd={addAccount}
      />
      <div style={{ display: 'flex', flex: 1, minHeight: 0 }}>
        <ThreadList
          threads={threads}
          selectedId={openedThread?.thread.id ?? null}
          onSelect={openThread}
          onRefresh={() => selectedAccountId !== null && void api.refreshInbox(selectedAccountId)}
        />
        {openedThread && selectedAccountId !== null ? (
          <ThreadReader accountId={selectedAccountId} thread={openedThread.thread} messages={openedThread.messages} />
        ) : (
          <div style={{ flex: 1, display: 'grid', placeItems: 'center', color: '#888' }}>Select a thread</div>
        )}
      </div>
    </div>
  )
}
```

- [ ] **Step 5: Verify Milestone 2 manually**

Run: `npm run typecheck` and `npm test` — expected: clean.
Run: `npm run dev`, then:

1. Select an account → inbox fills with ~50 threads (subjects, senders, dates, unread in bold).
2. Click a thread → messages render; HTML mail displays inside the iframe; remote images do NOT load; the "Load remote images from …" button appears for HTML messages, and clicking it loads images for that sender (persists across restarts).
3. Switch accounts → the other inbox loads.
4. Links in a message open in the system browser, not in the app.

- [ ] **Step 6: Commit**

```bash
git add -- src/main/store/images.ts src/main/ipc.ts src/renderer tests/images-store.test.ts
git commit -m "feat: add inbox list and thread reader with sandboxed html"
```

**MILESTONE 2 (Read) complete** — inbox + reader per account, fetch-on-demand into SQLite.

---

### Task 12: Thread actions — archive, delete, mark read/unread — **Milestone 3: Act**

**Files:**
- Create: `src/main/sync/actions.ts`
- Modify: `src/main/ipc.ts` (action handlers), `src/renderer/src/api.ts`, `src/renderer/src/App.tsx` (wire action props)
- Test: `tests/actions.test.ts`

**Interfaces:**
- Consumes: threads store (Task 9), `GmailClient.modifyThread`/`trashThread` (Task 7).
- Produces:
  - `interface ThreadActor { modifyThread(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown>; trashThread(id: string): Promise<unknown> }`
  - `archiveThread(db, accountId, threadId, client: ThreadActor, notify): Promise<void>`
  - `trashThreadAction(db, accountId, threadId, client: ThreadActor, notify): Promise<void>`
  - `setThreadReadAction(db, accountId, threadId, read: boolean, client: ThreadActor, notify): Promise<void>`
  - IPC channels: `thread:archive`, `thread:trash`, `thread:setRead`

- [ ] **Step 1: Write the failing test**

`tests/actions.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, listThreads, upsertThread } from '../src/main/store/threads'
import { archiveThread, setThreadReadAction, trashThreadAction, type ThreadActor } from '../src/main/sync/actions'

function setup(): { db: DB; accountId: number; actor: ThreadActor; calls: string[] } {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  upsertThread(db, accountId, {
    id: 't1',
    snippet: 's',
    subject: 'subj',
    participants: 'p',
    lastMessageAt: 1,
    unread: true,
    labelIds: ['INBOX', 'UNREAD'],
  })
  const calls: string[] = []
  const actor: ThreadActor = {
    modifyThread: async (id, add, remove) => calls.push(`modify ${id} +${add.join()} -${remove.join()}`),
    trashThread: async (id) => calls.push(`trash ${id}`),
  }
  return { db, accountId, actor, calls }
}

test('archiveThread calls the API then removes INBOX locally', async () => {
  const { db, accountId, actor, calls } = setup()
  await archiveThread(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['modify t1 + -INBOX'])
  expect(listThreads(db, accountId)).toHaveLength(0)
  expect(getThread(db, accountId, 't1')).not.toBeNull() // row kept, just no longer in inbox
})

test('trashThreadAction calls the API then deletes local rows', async () => {
  const { db, accountId, actor, calls } = setup()
  await trashThreadAction(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['trash t1'])
  expect(getThread(db, accountId, 't1')).toBeNull()
})

test('setThreadReadAction toggles UNREAD both remotely and locally', async () => {
  const { db, accountId, actor, calls } = setup()
  await setThreadReadAction(db, accountId, 't1', true, actor, () => {})
  expect(calls).toEqual(['modify t1 + -UNREAD'])
  expect(getThread(db, accountId, 't1')!.unread).toBe(false)
  await setThreadReadAction(db, accountId, 't1', false, actor, () => {})
  expect(getThread(db, accountId, 't1')!.unread).toBe(true)
})

test('a failing API call leaves the store untouched', async () => {
  const { db, accountId } = setup()
  const failing: ThreadActor = {
    modifyThread: async () => {
      throw new Error('boom')
    },
    trashThread: async () => {
      throw new Error('boom')
    },
  }
  await expect(archiveThread(db, accountId, 't1', failing, () => {})).rejects.toThrow('boom')
  expect(listThreads(db, accountId)).toHaveLength(1)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/actions.test.ts`
Expected: FAIL — cannot find module `../src/main/sync/actions`.

- [ ] **Step 3: Write the implementation**

`src/main/sync/actions.ts`:

```ts
import type { DB } from '../store/db'
import { deleteThreadRows, setThreadLabels } from '../store/threads'

export interface ThreadActor {
  modifyThread(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown>
  trashThread(id: string): Promise<unknown>
}

// Server-first: the store only changes after Google accepted the action, so
// a failure never leaves the local state ahead of reality.
export async function archiveThread(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await client.modifyThread(threadId, [], ['INBOX'])
  setThreadLabels(db, accountId, threadId, [], ['INBOX'])
  notify()
}

export async function trashThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  await client.trashThread(threadId)
  deleteThreadRows(db, accountId, threadId)
  notify()
}

export async function setThreadReadAction(
  db: DB,
  accountId: number,
  threadId: string,
  read: boolean,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  const add = read ? [] : ['UNREAD']
  const remove = read ? ['UNREAD'] : []
  await client.modifyThread(threadId, add, remove)
  setThreadLabels(db, accountId, threadId, add, remove)
  notify()
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/actions.test.ts`
Expected: 4 passed.

- [ ] **Step 5: Wire IPC and UI**

In `src/main/ipc.ts`, add the import:

```ts
import { archiveThread, setThreadReadAction, trashThreadAction } from './sync/actions'
```

Add inside `registerIpc(ctx)`:

```ts
  ipcMain.handle('thread:archive', (_e, accountId: number, threadId: string) =>
    archiveThread(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  ipcMain.handle('thread:trash', (_e, accountId: number, threadId: string) =>
    trashThreadAction(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  ipcMain.handle('thread:setRead', (_e, accountId: number, threadId: string, read: boolean) =>
    setThreadReadAction(ctx.db, accountId, threadId, read, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )
```

Add to the `api` object in `src/renderer/src/api.ts`:

```ts
  archiveThread: (accountId: number, threadId: string) => invoke<void>('thread:archive', accountId, threadId),
  trashThread: (accountId: number, threadId: string) => invoke<void>('thread:trash', accountId, threadId),
  setThreadRead: (accountId: number, threadId: string, read: boolean) =>
    invoke<void>('thread:setRead', accountId, threadId, read),
```

In `src/renderer/src/App.tsx`:

1. Add these handlers inside `App` (below `openThread`):

```tsx
  const withAccount = (fn: (accountId: number) => Promise<void>) => {
    if (selectedAccountId === null) return
    void fn(selectedAccountId).catch((e) => alert(`Action failed: ${String(e)}`))
  }

  const archive = (threadId: string) =>
    withAccount(async (accountId) => {
      await api.archiveThread(accountId, threadId)
      setOpenedThread((cur) => (cur?.thread.id === threadId ? null : cur))
    })

  const trash = (threadId: string) =>
    withAccount(async (accountId) => {
      await api.trashThread(accountId, threadId)
      setOpenedThread((cur) => (cur?.thread.id === threadId ? null : cur))
    })

  const toggleRead = (t: ThreadRow) => withAccount((accountId) => api.setThreadRead(accountId, t.id, t.unread))
```

2. Pass them to `ThreadList`:

```tsx
        <ThreadList
          threads={threads}
          selectedId={openedThread?.thread.id ?? null}
          onSelect={openThread}
          onRefresh={() => selectedAccountId !== null && void api.refreshInbox(selectedAccountId)}
          onArchive={archive}
          onTrash={trash}
          onToggleRead={toggleRead}
        />
```

3. Auto-mark-read on open — extend the `openThread` handler:

```tsx
  const openThread = (threadId: string) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    void api
      .openThread(accountId, threadId)
      .then((result) => {
        setOpenedThread(result)
        if (result.thread.unread) void api.setThreadRead(accountId, threadId, true)
      })
      .catch((e) => console.error('open failed', e))
  }
```

- [ ] **Step 6: Verify Milestone 3 manually**

Run: `npm run typecheck` and `npm test` — expected: clean.
Run: `npm run dev`, then per action: Archive removes the thread from the list (and from Gmail's inbox — check on another device/web if handy); Delete moves it to Gmail's trash; opening an unread thread un-bolds it; Mark unread re-bolds it. Refresh afterwards — the server state must agree (the thread does not reappear).

- [ ] **Step 7: Commit**

```bash
git add -- src/main/sync/actions.ts src/main/ipc.ts src/renderer tests/actions.test.ts
git commit -m "feat: add archive delete and read state actions"
```

**MILESTONE 3 (Act) complete** — archive / delete / mark read-unread work against the real mailbox.

---

### Task 13: MIME builder

**Files:**
- Create: `src/main/gmail/mime.ts`
- Modify: `src/shared/types.ts` (add `ComposeAttachment`, `ComposePayload`)
- Test: `tests/mime.test.ts`

**Interfaces:**
- Consumes: nothing project-internal.
- Produces (used by the outbox sender and composer):
  - `src/shared/types.ts` additions:
    - `interface ComposeAttachment { filename: string; mimeType: string; contentBase64: string }`
    - `interface ComposePayload { from: string; to: string[]; cc: string[]; subject: string; text: string; html: string; attachments: ComposeAttachment[]; threadId?: string; inReplyTo?: string; references?: string }`
  - `buildMime(p: ComposePayload): string` — full RFC 2822 message, CRLF line endings
  - `toRawBase64Url(mime: string): string` — the `raw` value for `messages.send`

- [ ] **Step 1: Write the failing test**

`tests/mime.test.ts`:

```ts
import { expect, test } from 'vitest'
import { buildMime, toRawBase64Url } from '../src/main/gmail/mime'
import type { ComposePayload } from '../src/shared/types'

const base: ComposePayload = {
  from: 'me@example.com',
  to: ['a@x.com', 'b@x.com'],
  cc: [],
  subject: 'Hello world',
  text: 'plain body',
  html: '<p>html body</p>',
  attachments: [],
}

test('a simple message is multipart/alternative with both bodies', () => {
  const mime = buildMime(base)
  expect(mime).toContain('From: me@example.com\r\n')
  expect(mime).toContain('To: a@x.com, b@x.com\r\n')
  expect(mime).toContain('Subject: Hello world\r\n')
  expect(mime).toContain('MIME-Version: 1.0\r\n')
  expect(mime).toContain('Content-Type: multipart/alternative')
  expect(mime).not.toContain('Cc:')
  expect(mime).toContain('Content-Type: text/plain; charset=UTF-8')
  expect(mime).toContain('Content-Type: text/html; charset=UTF-8')
  expect(mime).toContain(Buffer.from('plain body', 'utf8').toString('base64'))
  expect(mime).toContain(Buffer.from('<p>html body</p>', 'utf8').toString('base64'))
  // exactly one blank line separates headers from body
  expect(mime.split('\r\n\r\n')[0]).toContain('MIME-Version: 1.0')
})

test('cc and reply headers appear when set', () => {
  const mime = buildMime({
    ...base,
    cc: ['c@x.com'],
    inReplyTo: '<msg-1@example.com>',
    references: '<msg-0@example.com> <msg-1@example.com>',
  })
  expect(mime).toContain('Cc: c@x.com\r\n')
  expect(mime).toContain('In-Reply-To: <msg-1@example.com>\r\n')
  expect(mime).toContain('References: <msg-0@example.com> <msg-1@example.com>\r\n')
})

test('non-ascii subjects are RFC 2047 encoded', () => {
  const mime = buildMime({ ...base, subject: 'Héllo ✓' })
  expect(mime).toContain(`Subject: =?UTF-8?B?${Buffer.from('Héllo ✓', 'utf8').toString('base64')}?=\r\n`)
})

test('attachments switch the message to multipart/mixed', () => {
  const pdf = Buffer.from('fake-pdf-bytes').toString('base64')
  const mime = buildMime({
    ...base,
    attachments: [{ filename: 'q3.pdf', mimeType: 'application/pdf', contentBase64: pdf }],
  })
  expect(mime).toContain('Content-Type: multipart/mixed')
  expect(mime).toContain('Content-Type: multipart/alternative')
  expect(mime).toContain('Content-Type: application/pdf; name="q3.pdf"')
  expect(mime).toContain('Content-Disposition: attachment; filename="q3.pdf"')
  expect(mime).toContain(pdf)
  // mixed wrapper must close after the attachment
  expect(mime.trimEnd().endsWith('--')).toBe(true)
})

test('toRawBase64Url produces url-safe base64 that decodes back', () => {
  const raw = toRawBase64Url(buildMime(base))
  expect(raw).toMatch(/^[A-Za-z0-9_-]+$/)
  expect(Buffer.from(raw, 'base64url').toString('utf8')).toBe(buildMime(base))
})

test('long bodies are wrapped to 76-char base64 lines', () => {
  const mime = buildMime({ ...base, text: 'x'.repeat(5000) })
  const bodyLines = mime.split('\r\n\r\n').slice(1).join('\r\n\r\n').split('\r\n')
  for (const line of bodyLines) expect(line.length).toBeLessThanOrEqual(76)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/mime.test.ts`
Expected: FAIL — cannot find module `../src/main/gmail/mime` (and TS errors about the missing `ComposePayload` type until Step 3).

- [ ] **Step 3: Write the implementation**

Add to `src/shared/types.ts`:

```ts
export interface ComposeAttachment {
  filename: string
  mimeType: string
  contentBase64: string
}

export interface ComposePayload {
  from: string
  to: string[]
  cc: string[]
  subject: string
  text: string
  html: string
  attachments: ComposeAttachment[]
  threadId?: string
  inReplyTo?: string
  references?: string
}
```

`src/main/gmail/mime.ts`:

```ts
import type { ComposePayload } from '../../shared/types'

const CRLF = '\r\n'
// Fixed boundaries are safe: every body part is base64-encoded, so the
// boundary string cannot occur inside part content.
const ALT = 'gmn-alt-0000000000'
const MIX = 'gmn-mix-0000000000'

function base64Lines(buf: Buffer): string {
  const b64 = buf.toString('base64')
  const lines: string[] = []
  for (let i = 0; i < b64.length; i += 76) lines.push(b64.slice(i, i + 76))
  return lines.join(CRLF)
}

function encodeHeaderValue(value: string): string {
  if (/^[\x20-\x7e]*$/.test(value)) return value
  return `=?UTF-8?B?${Buffer.from(value, 'utf8').toString('base64')}?=`
}

function textPart(mimeType: string, content: string): string {
  return [
    `Content-Type: ${mimeType}; charset=UTF-8`,
    'Content-Transfer-Encoding: base64',
    '',
    base64Lines(Buffer.from(content, 'utf8')),
  ].join(CRLF)
}

export function buildMime(p: ComposePayload): string {
  const headers = [
    `From: ${p.from}`,
    `To: ${p.to.join(', ')}`,
    ...(p.cc.length > 0 ? [`Cc: ${p.cc.join(', ')}`] : []),
    `Subject: ${encodeHeaderValue(p.subject)}`,
    ...(p.inReplyTo ? [`In-Reply-To: ${p.inReplyTo}`] : []),
    ...(p.references ? [`References: ${p.references}`] : []),
    'MIME-Version: 1.0',
  ]

  const alternative = [
    `--${ALT}`,
    textPart('text/plain', p.text),
    `--${ALT}`,
    textPart('text/html', p.html),
    `--${ALT}--`,
  ].join(CRLF)

  if (p.attachments.length === 0) {
    return [...headers, `Content-Type: multipart/alternative; boundary="${ALT}"`, '', alternative].join(CRLF)
  }

  const attachmentParts = p.attachments.map((a) =>
    [
      `--${MIX}`,
      `Content-Type: ${a.mimeType}; name="${a.filename}"`,
      'Content-Transfer-Encoding: base64',
      `Content-Disposition: attachment; filename="${a.filename}"`,
      '',
      base64Lines(Buffer.from(a.contentBase64, 'base64')),
    ].join(CRLF),
  )

  return [
    ...headers,
    `Content-Type: multipart/mixed; boundary="${MIX}"`,
    '',
    `--${MIX}`,
    `Content-Type: multipart/alternative; boundary="${ALT}"`,
    '',
    alternative,
    ...attachmentParts,
    `--${MIX}--`,
  ].join(CRLF)
}

export function toRawBase64Url(mime: string): string {
  return Buffer.from(mime, 'utf8').toString('base64url')
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/mime.test.ts`
Expected: 6 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/gmail/mime.ts src/shared/types.ts tests/mime.test.ts
git commit -m "feat: add rfc 2822 mime builder"
```

---

### Task 14: Outbox store and state machine

**Files:**
- Create: `src/main/store/outbox.ts`
- Modify: `src/shared/types.ts` (add `OutboxState`, `OutboxRow`)
- Test: `tests/outbox.test.ts`

**Interfaces:**
- Consumes: `DB` (Task 2), `ComposePayload` (Task 13).
- Produces (used by the sender and IPC):
  - `src/shared/types.ts` additions:
    - `type OutboxState = 'pending' | 'sending' | 'sent' | 'failed'`
    - `interface OutboxRow { id: number; accountId: number; payload: ComposePayload; state: OutboxState; attempts: number; nextAttemptAt: number; lastError: string | null }`
  - `const MAX_ATTEMPTS = 5`, `const BACKOFF_BASE_MS = 30_000`
  - `enqueue(db, accountId: number, payload: ComposePayload): number`
  - `claimNext(db, accountId: number, now: number): OutboxRow | null` — atomically flips the oldest due `pending` row to `sending` and increments `attempts`
  - `markSent(db, id: number): void`
  - `markFailed(db, id: number, error: string, now: number): void` — back to `pending` with exponential backoff, or `failed` after `MAX_ATTEMPTS`
  - `retryOutboxItem(db, id: number): void` — `failed` → `pending`, attempts reset
  - `listOutbox(db, accountId: number): OutboxRow[]` — newest first, excluding `sent`

- [ ] **Step 1: Write the failing test**

`tests/outbox.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import {
  BACKOFF_BASE_MS,
  claimNext,
  enqueue,
  listOutbox,
  markFailed,
  markSent,
  MAX_ATTEMPTS,
  retryOutboxItem,
} from '../src/main/store/outbox'
import type { ComposePayload } from '../src/shared/types'

const payload: ComposePayload = {
  from: 'me@example.com',
  to: ['a@x.com'],
  cc: [],
  subject: 's',
  text: 't',
  html: '<p>t</p>',
  attachments: [],
}

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  return { db, accountId: upsertAccount(db, 'a@example.com', Buffer.from('rt')).id }
}

test('enqueue → claim → markSent lifecycle', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  const claimed = claimNext(db, accountId, 1000)!
  expect(claimed.id).toBe(id)
  expect(claimed.state).toBe('sending')
  expect(claimed.attempts).toBe(1)
  expect(claimed.payload).toEqual(payload)
  expect(claimNext(db, accountId, 1000)).toBeNull() // nothing else pending
  markSent(db, id)
  expect(listOutbox(db, accountId)).toHaveLength(0) // sent rows are hidden
})

test('markFailed schedules an exponential-backoff retry', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  claimNext(db, accountId, 1000)
  markFailed(db, id, 'network down', 1000)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('pending')
  expect(row.lastError).toBe('network down')
  expect(row.nextAttemptAt).toBe(1000 + BACKOFF_BASE_MS) // attempt 1 → base * 2^0
  expect(claimNext(db, accountId, 1000)).toBeNull() // not due yet
  expect(claimNext(db, accountId, 1000 + BACKOFF_BASE_MS)?.id).toBe(id) // due now
})

test('after MAX_ATTEMPTS the item goes to failed and stays claimable-free', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  let now = 0
  for (let i = 0; i < MAX_ATTEMPTS; i++) {
    now += BACKOFF_BASE_MS * 2 ** MAX_ATTEMPTS
    expect(claimNext(db, accountId, now)).not.toBeNull()
    markFailed(db, id, `fail ${i + 1}`, now)
  }
  expect(listOutbox(db, accountId)[0].state).toBe('failed')
  expect(claimNext(db, accountId, now + BACKOFF_BASE_MS * 1000)).toBeNull()
})

test('retryOutboxItem revives a failed item', () => {
  const { db, accountId } = setup()
  const id = enqueue(db, accountId, payload)
  let now = 0
  for (let i = 0; i < MAX_ATTEMPTS; i++) {
    now += BACKOFF_BASE_MS * 2 ** MAX_ATTEMPTS
    claimNext(db, accountId, now)
    markFailed(db, id, 'fail', now)
  }
  retryOutboxItem(db, id)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('pending')
  expect(row.attempts).toBe(0)
  expect(claimNext(db, accountId, now)?.id).toBe(id)
})

test('claims are per account and oldest-first', () => {
  const { db, accountId } = setup()
  const other = upsertAccount(db, 'b@example.com', Buffer.from('rt')).id
  const first = enqueue(db, accountId, payload)
  enqueue(db, accountId, { ...payload, subject: 'second' })
  expect(claimNext(db, other, 1000)).toBeNull()
  expect(claimNext(db, accountId, 1000)?.id).toBe(first)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/outbox.test.ts`
Expected: FAIL — cannot find module `../src/main/store/outbox`.

- [ ] **Step 3: Write the implementation**

Add to `src/shared/types.ts`:

```ts
export type OutboxState = 'pending' | 'sending' | 'sent' | 'failed'

export interface OutboxRow {
  id: number
  accountId: number
  payload: ComposePayload
  state: OutboxState
  attempts: number
  nextAttemptAt: number
  lastError: string | null
}
```

`src/main/store/outbox.ts`:

```ts
import type { DB } from './db'
import type { ComposePayload, OutboxRow, OutboxState } from '../../shared/types'

export const MAX_ATTEMPTS = 5
export const BACKOFF_BASE_MS = 30_000

interface RawOutbox {
  id: number
  account_id: number
  payload: string
  state: string
  attempts: number
  next_attempt_at: number
  last_error: string | null
}

const COLS = 'id, account_id, payload, state, attempts, next_attempt_at, last_error'

function toRow(r: RawOutbox): OutboxRow {
  return {
    id: r.id,
    accountId: r.account_id,
    payload: JSON.parse(r.payload) as ComposePayload,
    state: r.state as OutboxState,
    attempts: r.attempts,
    nextAttemptAt: r.next_attempt_at,
    lastError: r.last_error,
  }
}

export function enqueue(db: DB, accountId: number, payload: ComposePayload): number {
  const res = db
    .prepare(`INSERT INTO outbox (account_id, payload, state) VALUES (?, ?, 'pending')`)
    .run(accountId, JSON.stringify(payload))
  return Number(res.lastInsertRowid)
}

export function claimNext(db: DB, accountId: number, now: number): OutboxRow | null {
  const r = db
    .prepare(
      `UPDATE outbox SET state = 'sending', attempts = attempts + 1
       WHERE id = (
         SELECT id FROM outbox
         WHERE account_id = ? AND state = 'pending' AND next_attempt_at <= ?
         ORDER BY id LIMIT 1
       )
       RETURNING ${COLS}`,
    )
    .get(accountId, now) as RawOutbox | undefined
  return r ? toRow(r) : null
}

export function markSent(db: DB, id: number): void {
  db.prepare(`UPDATE outbox SET state = 'sent', last_error = NULL WHERE id = ?`).run(id)
}

export function markFailed(db: DB, id: number, error: string, now: number): void {
  const r = db.prepare(`SELECT attempts FROM outbox WHERE id = ?`).get(id) as { attempts: number } | undefined
  if (!r) return
  if (r.attempts >= MAX_ATTEMPTS) {
    db.prepare(`UPDATE outbox SET state = 'failed', last_error = ? WHERE id = ?`).run(error, id)
  } else {
    db.prepare(`UPDATE outbox SET state = 'pending', last_error = ?, next_attempt_at = ? WHERE id = ?`).run(
      error,
      now + BACKOFF_BASE_MS * 2 ** (r.attempts - 1),
      id,
    )
  }
}

export function retryOutboxItem(db: DB, id: number): void {
  db.prepare(`UPDATE outbox SET state = 'pending', attempts = 0, next_attempt_at = 0 WHERE id = ? AND state = 'failed'`).run(id)
}

export function listOutbox(db: DB, accountId: number): OutboxRow[] {
  const rows = db
    .prepare(`SELECT ${COLS} FROM outbox WHERE account_id = ? AND state != 'sent' ORDER BY id DESC`)
    .all(accountId) as RawOutbox[]
  return rows.map(toRow)
}
```

Note on the `markFailed` state test expectation: with `MAX_ATTEMPTS = 5`, the fifth `markFailed` sees `attempts = 5 >= MAX_ATTEMPTS` and marks the row `failed` — i.e. the message gets 5 total attempts.

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/outbox.test.ts`
Expected: 5 passed.

- [ ] **Step 5: Commit**

```bash
git add -- src/main/store/outbox.ts src/shared/types.ts tests/outbox.test.ts
git commit -m "feat: add outbox store with retry state machine"
```

---

### Task 15: Background sender and send IPC

**Files:**
- Create: `src/main/sync/sender.ts`
- Modify: `src/main/ipc.ts` (compose/outbox handlers), `src/renderer/src/api.ts`
- Test: `tests/sender.test.ts`

**Interfaces:**
- Consumes: outbox store (Task 14), `buildMime`/`toRawBase64Url` (Task 13), `GmailClient.sendMessage` (Task 7), `listAccounts` (Task 3), `clientFor` (Task 11).
- Produces:
  - `interface MessageSender { sendMessage(raw: string, threadId?: string): Promise<{ id: string }> }`
  - `processOutbox(db, accountId, client: MessageSender, notify: () => void, now?: number): Promise<void>` — drains all due pending items
  - `startSenderLoop(ctx: AppContext, clientForAccount: (accountId: number) => MessageSender, intervalMs?): NodeJS.Timeout`
  - IPC channels: `compose:send(accountId, payload)`, `outbox:list(accountId) → OutboxRow[]`, `outbox:retry(accountId, id)`

- [ ] **Step 1: Write the failing test**

`tests/sender.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { enqueue, listOutbox } from '../src/main/store/outbox'
import { processOutbox, type MessageSender } from '../src/main/sync/sender'
import type { ComposePayload } from '../src/shared/types'

const payload: ComposePayload = {
  from: 'me@example.com',
  to: ['a@x.com'],
  cc: [],
  subject: 'hi',
  text: 'body',
  html: '<p>body</p>',
  attachments: [],
  threadId: 'thread-9',
}

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  return { db, accountId: upsertAccount(db, 'a@example.com', Buffer.from('rt')).id }
}

test('processOutbox sends the mime raw with the threadId and marks sent', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  const sent: { raw: string; threadId?: string }[] = []
  const sender: MessageSender = {
    sendMessage: async (raw, threadId) => {
      sent.push({ raw, threadId })
      return { id: 'm-new' }
    },
  }
  let notified = 0
  await processOutbox(db, accountId, sender, () => notified++, 1000)
  expect(sent).toHaveLength(1)
  expect(sent[0].threadId).toBe('thread-9')
  const mime = Buffer.from(sent[0].raw, 'base64url').toString('utf8')
  expect(mime).toContain('Subject: hi')
  expect(listOutbox(db, accountId)).toHaveLength(0) // sent → hidden
  expect(notified).toBeGreaterThanOrEqual(2) // sending + sent transitions
})

test('a send failure surfaces as a pending retry with the error recorded', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  const sender: MessageSender = {
    sendMessage: async () => {
      throw new Error('quota exceeded')
    },
  }
  await processOutbox(db, accountId, sender, () => {}, 1000)
  const row = listOutbox(db, accountId)[0]
  expect(row.state).toBe('pending')
  expect(row.lastError).toContain('quota exceeded')
  expect(row.nextAttemptAt).toBeGreaterThan(1000)
})

test('processOutbox drains multiple due items in one run', async () => {
  const { db, accountId } = setup()
  enqueue(db, accountId, payload)
  enqueue(db, accountId, { ...payload, subject: 'second' })
  let count = 0
  const sender: MessageSender = { sendMessage: async () => ({ id: `m-${++count}` }) }
  await processOutbox(db, accountId, sender, () => {}, 1000)
  expect(count).toBe(2)
  expect(listOutbox(db, accountId)).toHaveLength(0)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/sender.test.ts`
Expected: FAIL — cannot find module `../src/main/sync/sender`.

- [ ] **Step 3: Write the implementation**

`src/main/sync/sender.ts`:

```ts
import type { DB } from '../store/db'
import type { AppContext } from '../context'
import { claimNext, markFailed, markSent } from '../store/outbox'
import { buildMime, toRawBase64Url } from '../gmail/mime'
import { listAccounts } from '../store/accounts'

export interface MessageSender {
  sendMessage(raw: string, threadId?: string): Promise<{ id: string }>
}

export async function processOutbox(
  db: DB,
  accountId: number,
  client: MessageSender,
  notify: () => void,
  now: number = Date.now(),
): Promise<void> {
  for (;;) {
    const item = claimNext(db, accountId, now)
    if (!item) return
    notify()
    try {
      await client.sendMessage(toRawBase64Url(buildMime(item.payload)), item.payload.threadId)
      markSent(db, item.id)
    } catch (e) {
      markFailed(db, item.id, String(e), now)
    }
    notify()
  }
}

export function startSenderLoop(
  ctx: AppContext,
  clientForAccount: (accountId: number) => MessageSender,
  intervalMs = 15_000,
): NodeJS.Timeout {
  const tick = (): void => {
    for (const a of listAccounts(ctx.db).filter((a) => a.connectionState === 'connected')) {
      processOutbox(ctx.db, a.id, clientForAccount(a.id), () =>
        ctx.broadcast({ scope: 'outbox', accountId: a.id }),
      ).catch((e) => console.warn(`[sender] account ${a.email}:`, e))
    }
  }
  return setInterval(tick, intervalMs)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/sender.test.ts`
Expected: 3 passed.

- [ ] **Step 5: Wire the send IPC**

In `src/main/ipc.ts`, add the imports:

```ts
import { enqueue, listOutbox, retryOutboxItem } from './store/outbox'
import { processOutbox } from './sync/sender'
import type { ComposePayload } from '../shared/types'
```

Add inside `registerIpc(ctx)`:

```ts
  ipcMain.handle('compose:send', (_e, accountId: number, payload: ComposePayload) => {
    enqueue(ctx.db, accountId, payload)
    ctx.broadcast({ scope: 'outbox', accountId })
    // Kick an immediate attempt; the 15s sender loop is the safety net.
    void processOutbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'outbox', accountId }),
    ).catch((e) => console.warn('[sender] immediate send:', e))
  })

  ipcMain.handle('outbox:list', (_e, accountId: number) => listOutbox(ctx.db, accountId))

  ipcMain.handle('outbox:retry', (_e, accountId: number, id: number) => {
    retryOutboxItem(ctx.db, id)
    ctx.broadcast({ scope: 'outbox', accountId })
    void processOutbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'outbox', accountId }),
    ).catch((e) => console.warn('[sender] retry send:', e))
  })
```

Add to the `api` object in `src/renderer/src/api.ts` (and import `ComposePayload`, `OutboxRow` from shared types):

```ts
  send: (accountId: number, payload: ComposePayload) => invoke<void>('compose:send', accountId, payload),
  listOutbox: (accountId: number) => invoke<OutboxRow[]>('outbox:list', accountId),
  retryOutbox: (accountId: number, id: number) => invoke<void>('outbox:retry', accountId, id),
```

Run: `npm run typecheck` — expected: no errors.

- [ ] **Step 6: Commit**

```bash
git add -- src/main/sync/sender.ts src/main/ipc.ts src/renderer/src/api.ts tests/sender.test.ts
git commit -m "feat: add background outbox sender with send ipc"
```

---

### Task 16: Composer UI — new mail, reply, reply-all, attachments — **Milestone 4: Write**

**Files:**
- Create: `src/shared/reply.ts`, `src/renderer/src/components/Composer.tsx`
- Modify: `src/renderer/src/App.tsx` (composer state, reply wiring, outbox status strip)
- Test: `tests/reply.test.ts`

**Interfaces:**
- Consumes: `MessageRow`/`ThreadRow`/`ComposePayload`/`OutboxRow` (Tasks 8/13/14), `emailOf`/`splitAddresses` (Task 8), `api.send`/`api.listOutbox`/`api.retryOutbox` (Task 15).
- Produces:
  - `src/shared/reply.ts`: `interface ReplySeed { to: string; cc: string; subject: string; threadId: string; inReplyTo: string; references: string }` and `replyDraft(msg: MessageRow, thread: ThreadRow, selfEmail: string, all: boolean): ReplySeed`
  - `Composer` component with props `{ fromEmail: string; seed: ReplySeed | null; onSend: (p: ComposePayload) => void; onClose: () => void }`

- [ ] **Step 1: Write the failing test**

`tests/reply.test.ts`:

```ts
import { expect, test } from 'vitest'
import { replyDraft } from '../src/shared/reply'
import type { MessageRow, ThreadRow } from '../src/shared/types'

const msg: MessageRow = {
  id: 'm2',
  threadId: 't1',
  from: '"Ada Lovelace" <ada@example.com>',
  to: 'me@mine.com, bob@example.com',
  cc: 'carol@example.com, me@mine.com',
  subject: 'Re: Quarterly numbers',
  date: 1720000100000,
  messageIdHeader: '<msg-2@example.com>',
  referencesHeader: '<msg-1@example.com>',
  bodyHtml: null,
  bodyText: null,
  attachments: [],
}

const thread: ThreadRow = {
  id: 't1',
  snippet: '',
  subject: 'Quarterly numbers',
  participants: '',
  lastMessageAt: 0,
  unread: false,
  labelIds: ['INBOX'],
}

test('plain reply targets only the sender and threads correctly', () => {
  const d = replyDraft(msg, thread, 'me@mine.com', false)
  expect(d.to).toBe('"Ada Lovelace" <ada@example.com>')
  expect(d.cc).toBe('')
  expect(d.subject).toBe('Re: Quarterly numbers')
  expect(d.threadId).toBe('t1')
  expect(d.inReplyTo).toBe('<msg-2@example.com>')
  expect(d.references).toBe('<msg-1@example.com> <msg-2@example.com>')
})

test('reply-all includes To and Cc minus self', () => {
  const d = replyDraft(msg, thread, 'me@mine.com', true)
  expect(d.to).toBe('"Ada Lovelace" <ada@example.com>, bob@example.com')
  expect(d.cc).toBe('carol@example.com')
})

test('subject gains a single Re: prefix', () => {
  const d = replyDraft({ ...msg, subject: 'Quarterly numbers' }, { ...thread, subject: 'Quarterly numbers' }, 'me@mine.com', false)
  expect(d.subject).toBe('Re: Quarterly numbers')
  const d2 = replyDraft(msg, { ...thread, subject: 'Re: Quarterly numbers' }, 'me@mine.com', false)
  expect(d2.subject).toBe('Re: Quarterly numbers')
})

test('references falls back to just the message id when there is no chain', () => {
  const d = replyDraft({ ...msg, referencesHeader: '' }, thread, 'me@mine.com', false)
  expect(d.references).toBe('<msg-2@example.com>')
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/reply.test.ts`
Expected: FAIL — cannot find module `../src/shared/reply`.

- [ ] **Step 3: Write the implementation**

`src/shared/reply.ts`:

```ts
import type { MessageRow, ThreadRow } from './types'
import { emailOf, splitAddresses } from './address'

export interface ReplySeed {
  to: string
  cc: string
  subject: string
  threadId: string
  inReplyTo: string
  references: string
}

export function replyDraft(msg: MessageRow, thread: ThreadRow, selfEmail: string, all: boolean): ReplySeed {
  const self = selfEmail.toLowerCase()
  const notSelf = (addr: string): boolean => emailOf(addr) !== self

  const to = all ? dedupe([msg.from, ...splitAddresses(msg.to)].filter(notSelf)) : [msg.from]
  const cc = all ? dedupe(splitAddresses(msg.cc).filter(notSelf)).filter((a) => !to.includes(a)) : []

  return {
    to: to.join(', '),
    cc: cc.join(', '),
    subject: /^re:/i.test(thread.subject) ? thread.subject : `Re: ${thread.subject}`,
    threadId: thread.id,
    inReplyTo: msg.messageIdHeader,
    references: [msg.referencesHeader, msg.messageIdHeader].filter(Boolean).join(' '),
  }
}

function dedupe(addrs: string[]): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const a of addrs) {
    const key = emailOf(a)
    if (!seen.has(key)) {
      seen.add(key)
      out.push(a)
    }
  }
  return out
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/reply.test.ts`
Expected: 4 passed.

- [ ] **Step 5: Build the Composer component**

`src/renderer/src/components/Composer.tsx`:

```tsx
import { useRef, useState } from 'react'
import type { ComposeAttachment, ComposePayload } from '../../../shared/types'
import type { ReplySeed } from '../../../shared/reply'
import { splitAddresses } from '../../../shared/address'

function fileToBase64(f: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve((r.result as string).split(',')[1] ?? '')
    r.onerror = () => reject(r.error)
    r.readAsDataURL(f)
  })
}

// document.execCommand is deprecated but still the pragmatic choice for a
// v1 contentEditable toolbar; no external editor dependency.
function format(command: string, value?: string): void {
  document.execCommand(command, false, value)
}

export function Composer({
  fromEmail,
  seed,
  onSend,
  onClose,
}: {
  fromEmail: string
  seed: ReplySeed | null
  onSend: (p: ComposePayload) => void
  onClose: () => void
}) {
  const [to, setTo] = useState(seed?.to ?? '')
  const [cc, setCc] = useState(seed?.cc ?? '')
  const [subject, setSubject] = useState(seed?.subject ?? '')
  const [attachments, setAttachments] = useState<ComposeAttachment[]>([])
  const bodyRef = useRef<HTMLDivElement>(null)

  const addFiles = async (files: FileList | null): Promise<void> => {
    if (!files) return
    const added = await Promise.all(
      [...files].map(async (f) => ({
        filename: f.name,
        mimeType: f.type || 'application/octet-stream',
        contentBase64: await fileToBase64(f),
      })),
    )
    setAttachments((cur) => [...cur, ...added])
  }

  const send = (): void => {
    const toList = splitAddresses(to)
    if (toList.length === 0) {
      alert('Add at least one recipient')
      return
    }
    onSend({
      from: fromEmail,
      to: toList,
      cc: splitAddresses(cc),
      subject,
      html: bodyRef.current?.innerHTML ?? '',
      text: bodyRef.current?.innerText ?? '',
      attachments,
      threadId: seed?.threadId,
      inReplyTo: seed?.inReplyTo || undefined,
      references: seed?.references || undefined,
    })
    onClose()
  }

  const field = { display: 'block', width: '100%', marginBottom: 6, padding: 4 } as const

  return (
    <div
      style={{
        position: 'fixed',
        right: 24,
        bottom: 24,
        width: 560,
        background: 'white',
        border: '1px solid #bbb',
        borderRadius: 8,
        boxShadow: '0 4px 24px rgba(0,0,0,.2)',
        padding: 12,
        zIndex: 10,
      }}
    >
      <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 8 }}>
        <b>{seed ? seed.subject : 'New message'}</b>
        <button onClick={onClose}>✕</button>
      </div>
      <input style={field} placeholder="To (comma-separated)" value={to} onChange={(e) => setTo(e.target.value)} />
      <input style={field} placeholder="Cc" value={cc} onChange={(e) => setCc(e.target.value)} />
      <input style={field} placeholder="Subject" value={subject} onChange={(e) => setSubject(e.target.value)} />
      <div style={{ display: 'flex', gap: 4, marginBottom: 4 }}>
        <button onMouseDown={(e) => e.preventDefault()} onClick={() => format('bold')}>
          <b>B</b>
        </button>
        <button onMouseDown={(e) => e.preventDefault()} onClick={() => format('italic')}>
          <i>I</i>
        </button>
        <button onMouseDown={(e) => e.preventDefault()} onClick={() => format('insertUnorderedList')}>
          • List
        </button>
        <button
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            const url = prompt('Link URL')
            if (url) format('createLink', url)
          }}
        >
          🔗 Link
        </button>
      </div>
      <div
        ref={bodyRef}
        contentEditable
        style={{ minHeight: 160, border: '1px solid #ddd', borderRadius: 4, padding: 8, marginBottom: 8, outline: 'none' }}
      />
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <div>
          <input type="file" multiple onChange={(e) => void addFiles(e.target.files)} />
          {attachments.length > 0 && (
            <div style={{ fontSize: 13, color: '#555' }}>
              📎 {attachments.map((a) => a.filename).join(', ')}{' '}
              <button onClick={() => setAttachments([])}>clear</button>
            </div>
          )}
        </div>
        <button onClick={send} style={{ fontWeight: 'bold' }}>
          Send
        </button>
      </div>
    </div>
  )
}
```

- [ ] **Step 6: Wire the composer and the outbox status strip into App**

In `src/renderer/src/App.tsx`:

1. Add imports:

```tsx
import type { OutboxRow } from '../../shared/types'
import { replyDraft, type ReplySeed } from '../../shared/reply'
import { Composer } from './components/Composer'
```

2. Add state inside `App`:

```tsx
  const [composer, setComposer] = useState<{ seed: ReplySeed | null } | null>(null)
  const [outbox, setOutbox] = useState<OutboxRow[]>([])
```

3. Load the outbox alongside threads — extend the `onStoreChanged` subscription with an `outbox` branch and load it when the account changes:

```tsx
      if (ev.scope === 'outbox') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) void api.listOutbox(cur).then(setOutbox)
          return cur
        })
      }
```

and inside the `selectedAccountId` effect (next to `reloadThreads`):

```tsx
      void api.listOutbox(selectedAccountId).then(setOutbox)
```

4. Add handlers (below `toggleRead`):

```tsx
  const selectedAccount = accounts.find((a) => a.id === selectedAccountId) ?? null

  const reply = (msg: MessageRow, all: boolean) => {
    if (!openedThread || !selectedAccount) return
    setComposer({ seed: replyDraft(msg, openedThread.thread, selectedAccount.email, all) })
  }

  const sendMail = (payload: ComposePayload) =>
    withAccount((accountId) => api.send(accountId, payload))
```

(`ComposePayload` joins the type-only imports from `../../shared/types`.)

5. Add a compose button to `AccountSwitcher` — in `src/renderer/src/components/AccountSwitcher.tsx`, add `onCompose: () => void` to the props type:

```tsx
  onSelect: (id: number) => void
  onAdd: () => void
  onCompose: () => void
```

(the first two lines already exist — add the third) and render it after the add-account button:

```tsx
      <button onClick={onAdd} disabled={busy}>
        {busy ? 'Waiting for consent…' : '+ Add account'}
      </button>
      <button onClick={onCompose}>✎ Compose</button>
```

6. In `App.tsx`'s JSX: pass `onCompose={() => setComposer({ seed: null })}` to `AccountSwitcher`, pass `onReply={reply}` to `ThreadReader`, and render the outbox strip and composer at the end, just before the closing `</div>` of the root:

```tsx
      {outbox.some((o) => o.state === 'failed' || o.state === 'pending' || o.state === 'sending') && (
        <div style={{ borderTop: '1px solid #ddd', padding: 8, fontSize: 13 }}>
          {outbox.map((o) => (
            <div key={o.id}>
              {o.state === 'failed' ? '✗' : '…'} “{o.payload.subject}” — {o.state}
              {o.lastError && ` (${o.lastError})`}{' '}
              {o.state === 'failed' && selectedAccountId !== null && (
                <button onClick={() => void api.retryOutbox(selectedAccountId, o.id)}>Retry</button>
              )}
            </div>
          ))}
        </div>
      )}
      {composer && selectedAccount && (
        <Composer
          fromEmail={selectedAccount.email}
          seed={composer.seed}
          onSend={sendMail}
          onClose={() => setComposer(null)}
        />
      )}
```

- [ ] **Step 7: Verify Milestone 4 manually**

Run: `npm run typecheck` and `npm test` — expected: clean.
Run: `npm run dev`, then:

1. **Compose** → write a mail (bold something, add an attachment) to your other account → Send → it arrives with formatting and the attachment intact.
2. Open a received thread → **Reply** → the To/Subject prefill correctly → Send → in the Gmail web UI the reply appears **inside the same thread** (threading headers work).
3. **Reply all** on a multi-recipient mail → your own address is absent from To/Cc.
4. Failure path: temporarily kill networking (or send while offline), Send → the outbox strip shows the pending/failed item with the error and a working Retry button. Nothing is silently lost.

- [ ] **Step 8: Commit**

```bash
git add -- src/shared/reply.ts src/renderer tests/reply.test.ts
git commit -m "feat: add composer with reply threading and attachments"
```

**MILESTONE 4 (Write) complete** — composer + outbox send; replies thread correctly.

---

### Task 17: Polling, unread counts, sender loop startup — **Milestone 5: Fresh**

**Files:**
- Create: `src/main/sync/poller.ts`
- Modify: `src/main/ipc.ts` (unread-counts handler), `src/main/index.ts` (start loops), `src/renderer/src/api.ts`, `src/renderer/src/App.tsx` (show counts)
- Test: `tests/poller.test.ts`

**Interfaces:**
- Consumes: `refreshInbox`/`ThreadFetcher` (Task 10), `listAccounts` (Task 3), `inboxUnreadCount` (Task 9), `startSenderLoop` (Task 15), `clientFor` (Task 11).
- Produces:
  - `pollOnce(db, clientForAccount: (accountId: number) => ThreadFetcher, notify: (accountId: number) => void): Promise<void>` — refreshes every connected account, isolating failures
  - `startPolling(ctx: AppContext, clientForAccount: (accountId: number) => ThreadFetcher, intervalMs?): NodeJS.Timeout` — 2-minute interval, fires once immediately
  - IPC channel: `unread:counts → Record<number, number>` (accountId → unread INBOX threads)

- [ ] **Step 1: Write the failing test**

`tests/poller.test.ts`:

```ts
import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { setConnectionState, upsertAccount } from '../src/main/store/accounts'
import { listThreads } from '../src/main/store/threads'
import { pollOnce } from '../src/main/sync/poller'
import type { ThreadFetcher } from '../src/main/sync/inbox'
import { threadMetadata } from './fixtures/thread-metadata'

const fetcher: ThreadFetcher = {
  listInboxThreads: async () => [{ id: 't1' }],
  getThreadMetadata: async () => threadMetadata,
  getThreadFull: async () => threadMetadata,
}

test('pollOnce refreshes every connected account and skips reconnect_needed', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@example.com', Buffer.from('rt')).id
  setConnectionState(db, b, 'reconnect_needed')
  const notified: number[] = []
  await pollOnce(db, () => fetcher, (accountId) => notified.push(accountId))
  expect(listThreads(db, a)).toHaveLength(1)
  expect(listThreads(db, b)).toHaveLength(0)
  expect(notified).toEqual([a])
})

test('one failing account does not stop the others', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@example.com', Buffer.from('rt')).id
  const failing: ThreadFetcher = {
    listInboxThreads: async () => {
      throw new Error('boom')
    },
    getThreadMetadata: async () => threadMetadata,
    getThreadFull: async () => threadMetadata,
  }
  await pollOnce(db, (accountId) => (accountId === a ? failing : fetcher), () => {})
  expect(listThreads(db, b)).toHaveLength(1) // b still refreshed
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- tests/poller.test.ts`
Expected: FAIL — cannot find module `../src/main/sync/poller`.

- [ ] **Step 3: Write the implementation**

`src/main/sync/poller.ts`:

```ts
import type { DB } from '../store/db'
import type { AppContext } from '../context'
import { listAccounts } from '../store/accounts'
import { refreshInbox, type ThreadFetcher } from './inbox'

export async function pollOnce(
  db: DB,
  clientForAccount: (accountId: number) => ThreadFetcher,
  notify: (accountId: number) => void,
): Promise<void> {
  for (const a of listAccounts(db).filter((a) => a.connectionState === 'connected')) {
    try {
      await refreshInbox(db, a.id, clientForAccount(a.id), () => notify(a.id))
    } catch (e) {
      console.warn(`[poller] refresh failed for ${a.email}:`, e)
    }
  }
}

export function startPolling(
  ctx: AppContext,
  clientForAccount: (accountId: number) => ThreadFetcher,
  intervalMs = 120_000,
): NodeJS.Timeout {
  const tick = (): void => {
    void pollOnce(ctx.db, clientForAccount, (accountId) => ctx.broadcast({ scope: 'threads', accountId }))
  }
  tick()
  return setInterval(tick, intervalMs)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- tests/poller.test.ts`
Expected: 2 passed.

- [ ] **Step 5: Wire unread counts and start the loops**

In `src/main/ipc.ts`, add the import:

```ts
import { inboxUnreadCount } from './store/threads'
```

(merge with the existing `./store/threads` import) and add inside `registerIpc(ctx)`:

```ts
  ipcMain.handle('unread:counts', () => {
    const counts: Record<number, number> = {}
    for (const a of listAccounts(ctx.db)) counts[a.id] = inboxUnreadCount(ctx.db, a.id)
    return counts
  })
```

In `src/main/index.ts`, add the imports:

```ts
import { clientFor } from './ipc'
import { startPolling } from './sync/poller'
import { startSenderLoop } from './sync/sender'
```

(merge `clientFor` into the existing `./ipc` import) and extend the ready handler after `registerIpc(ctx)`:

```ts
  startPolling(ctx, (accountId) => clientFor(ctx, accountId))
  startSenderLoop(ctx, (accountId) => clientFor(ctx, accountId))
```

Add to the `api` object in `src/renderer/src/api.ts`:

```ts
  unreadCounts: () => invoke<Record<number, number>>('unread:counts'),
```

In `src/renderer/src/App.tsx`:

1. Add state and a loader:

```tsx
  const [unreadCounts, setUnreadCounts] = useState<Record<number, number>>({})
  const reloadUnread = useCallback(() => void api.unreadCounts().then(setUnreadCounts), [])
```

2. Call `reloadUnread()` in the mount effect (next to `reloadAccounts()`) and inside the `threads` branch of the `onStoreChanged` handler (unconditionally — any account's thread change may move a count):

```tsx
      if (ev.scope === 'threads') {
        reloadUnread()
        // …existing reloadThreads logic stays…
      }
```

(add `reloadUnread` to both effects' dependency arrays).

3. Replace `unreadCounts={{}}` with `unreadCounts={unreadCounts}` on `AccountSwitcher`.

- [ ] **Step 6: Verify Milestone 5 manually**

Run: `npm run typecheck` and `npm test` — expected: everything green.
Run: `npm run dev`, then:

1. Unread counts show next to each account in the switcher and update when you read/unread threads.
2. Send yourself a mail from the other account → within ~2 minutes the inbox updates by itself and the unread count ticks up, without touching Refresh.
3. The Refresh button still forces an immediate update.
4. Leave the app running past token expiry simulation is impractical — instead verify the reconnect path: revoke the app at https://myaccount.google.com/permissions for one account, wait for the next poll → the account shows "⚠ reconnect" instead of crashing; clicking it and re-consenting restores it.

- [ ] **Step 7: Commit**

```bash
git add -- src/main src/renderer tests/poller.test.ts
git commit -m "feat: add inbox polling and unread counts"
```

**MILESTONE 5 (Fresh) complete — the daily-usable line.** Run the full suite one last time (`npm test && npm run typecheck`) and use the app for real mail.

---

## Spec coverage checklist

| Spec requirement | Task(s) |
|---|---|
| Electron + React + Vite + TS + Vitest + better-sqlite3 | 1 |
| SQLite tables: accounts, labels, threads, messages, outbox, sync_state | 2 (labels table created for v2; image_allowances added for the iframe rule) |
| OAuth PKCE, system browser, loopback redirect, gmail.modify scope | 4, 5 |
| Multi-account, tokens encrypted via safeStorage, add = rerun flow | 3, 4, 6 |
| 7-day expiry → "reconnect needed" + one-click re-auth, never a hard error | 6 (provider + UI badge), 17 (verification) |
| Renderer never sees the Gmail API; store-changed IPC push | 6, 11 (all Google calls behind ipc.ts in main) |
| Typed Gmail client, rate limiting/retries | 7 |
| Inbox `threads.list` (~50) → upsert → re-render; `threads.get` on open | 10, 11 |
| Sandboxed iframe, remote images blocked, per-sender allowance | 11 |
| Archive / delete / mark read-unread | 12 |
| RFC 2822 MIME, base64url, outbox queue, retry/backoff, visible failure | 13, 14, 15, 16 |
| Replies set threadId + In-Reply-To/References | 13, 16 |
| Manual refresh + 2-minute poll + unread counts | 11 (refresh), 17 |
| Tests: MIME, upsert/merge, outbox state machine, API mapping, fixtures | 8, 9, 13, 14 (+ 5, 7, 10, 12, 15, 16, 17) |

Out of scope (per spec): search, labels UI, drafts sync, offline backfill, notifications, unified inbox, delegated mailboxes, packaging. The history-API sync loop is v2 — the `sync_state.history_id` column and the store-first layering are already in place for it.





