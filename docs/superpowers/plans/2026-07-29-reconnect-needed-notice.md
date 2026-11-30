# Reconnect-Needed Notice Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make it impossible to miss that a Google account has been disconnected, and make the reconnect action either fix the intended account or fail visibly.

**Architecture:** Detection already works (`token-provider.ts` flags `reconnect_needed` on `invalid_grant`). This plan adds the missing visibility — a blocking modal plus a permanent bar — and replaces the untargeted `accounts:add`-as-reconnect with a `login_hint`-targeted `accounts:reconnect` handler that refuses to write anything when the user signs in as a different address.

**Tech Stack:** Electron + TypeScript, React renderer, better-sqlite3, vitest.

Spec: `docs/superpowers/specs/2026-07-29-reconnect-needed-notice-design.md`

## Global Constraints

- **No DOM test library in this repo.** There is no `@testing-library` or jsdom dependency. React components are never unit-tested here; all testable logic lives in pure modules under `src/renderer/src/lib/` or `src/main/`, tested from flat files in `tests/*.test.ts`. Component tasks are verified with `npm run typecheck` and `npm run build`.
- **Test file naming:** flat `tests/<kebab-name>.test.ts`. Every test file starts with a one-line `// Tests: <what> — <detail>.` comment (see `tests/pkce.test.ts`).
- **Every new source file needs a header comment** saying what it is and what it does — see the `documenting-files` skill and any existing file in `src/`.
- **Every user-visible string must be localized** via `useT()` / `t('key')` with keys added to **both** `src/renderer/src/i18n/en.ts` and `src/renderer/src/i18n/nl.ts`. `nl` is typed as `Record<keyof typeof en, string>`, so a missing NL key is a **typecheck failure**, not a runtime warning. See the `localizing-ui-strings` skill.
- **Interpolation** uses `{name}` placeholders filled by `t(key, vars)` (`src/renderer/src/i18n/index.ts`).
- **Brand names and email addresses are never translated.**
- **Commands:** `npm test` (vitest run), `npm run typecheck` (tsc --noEmit), `npm run build` (electron-vite build). Run a single file with `npx vitest run tests/<file>.test.ts`.
- **Do not touch** `src/main/auth/token-provider.ts`, the sync loop, or the existing `reconnect.message` i18n key (that one is about a missing `gmail.settings.basic` scope, a different feature).
- **Amber accent for the disconnected state is `#b06000`** — the value already used in `AccountSwitcher.tsx` and the paused `connectionPill.ts`.

---

### Task 1: Targeted sign-in via `login_hint`

Without `login_hint`, Google shows its account chooser and the user can land on the wrong account. This task threads an optional hint from `runAuthFlow` down into the authorization URL.

**Files:**
- Modify: `src/main/auth/pkce.ts:21-38` (`buildAuthUrl`)
- Modify: `src/main/auth/oauth.ts:101-113` (`runAuthFlow`) and `src/main/auth/oauth.ts:115-153` (`captureAuthCode`)
- Test: `tests/pkce.test.ts` (append)

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces:
  - `buildAuthUrl(opts: { clientId: string; redirectUri: string; challenge: string; scope: string; loginHint?: string }): string`
  - `runAuthFlow(cfg: OAuthClientConfig, loginHint?: string): Promise<{ refreshToken: string; accessToken: string; expiresIn: number }>`

- [ ] **Step 1: Write the failing tests**

Append to `tests/pkce.test.ts`:

```ts
test('buildAuthUrl includes login_hint when a hint is given', () => {
  const url = new URL(
    buildAuthUrl({
      clientId: 'cid-123',
      redirectUri: 'http://127.0.0.1:9999/callback',
      challenge: 'chal',
      scope: 'https://www.googleapis.com/auth/gmail.modify',
      loginHint: 'a@example.com',
    }),
  )
  expect(url.searchParams.get('login_hint')).toBe('a@example.com')
  // prompt=consent must survive: it is what makes Google mint a new refresh token.
  expect(url.searchParams.get('prompt')).toBe('consent')
})

test('buildAuthUrl omits login_hint when no hint is given', () => {
  const url = new URL(
    buildAuthUrl({
      clientId: 'cid-123',
      redirectUri: 'http://127.0.0.1:9999/callback',
      challenge: 'chal',
      scope: 'https://www.googleapis.com/auth/gmail.modify',
    }),
  )
  expect(url.searchParams.has('login_hint')).toBe(false)
})
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/pkce.test.ts`
Expected: FAIL — the first new test gets `null` for `login_hint` (the second already passes).

- [ ] **Step 3: Add `loginHint` to `buildAuthUrl`**

In `src/main/auth/pkce.ts`, replace `buildAuthUrl` with:

```ts
export function buildAuthUrl(opts: {
  clientId: string
  redirectUri: string
  challenge: string
  scope: string
  loginHint?: string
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
  // Pre-selects the account on Google's side so a reconnect lands on the right
  // one instead of the account chooser. Advisory only — the user can still pick
  // another account, which is why the reconnect handler verifies the result.
  if (opts.loginHint) params.set('login_hint', opts.loginHint)
  return `https://accounts.google.com/o/oauth2/v2/auth?${params.toString()}`
}
```

Also update the file's header comment (line 2-5) to mention the optional login hint.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npx vitest run tests/pkce.test.ts`
Expected: PASS (all tests in the file).

- [ ] **Step 5: Thread the hint through `runAuthFlow`**

In `src/main/auth/oauth.ts`, change the two signatures:

```ts
export async function runAuthFlow(
  cfg: OAuthClientConfig,
  loginHint?: string,
): Promise<{ refreshToken: string; accessToken: string; expiresIn: number }> {
  const verifier = generateVerifier()
  const { code, redirectUri } = await captureAuthCode(cfg.clientId, challengeFromVerifier(verifier), loginHint)
  const tokens = await exchangeCode(cfg, code, verifier, redirectUri)
  if (!tokens.refresh_token) {
    throw new Error(
      'Google did not return a refresh token — remove the app at myaccount.google.com/permissions and retry',
    )
  }
  return { refreshToken: tokens.refresh_token, accessToken: tokens.access_token, expiresIn: tokens.expires_in }
}
```

and:

```ts
function captureAuthCode(
  clientId: string,
  challenge: string,
  loginHint?: string,
): Promise<{ code: string; redirectUri: string }> {
```

Inside `captureAuthCode`, in the `server.listen` callback, pass the hint through:

```ts
      shell
        .openExternal(buildAuthUrl({ clientId, redirectUri, challenge, scope: GMAIL_SCOPE, loginHint }))
        .catch((err) => {
          clearTimeout(timer)
          server.close()
          reject(new Error(`Could not open the system browser: ${String(err)}`))
        })
```

The existing `accounts:add` call site passes no second argument, so it keeps the account chooser — correct, since adding an account has no expected address.

- [ ] **Step 6: Verify nothing else broke**

Run: `npm run typecheck && npx vitest run tests/pkce.test.ts tests/oauth.test.ts`
Expected: no type errors, all tests PASS.

- [ ] **Step 7: Commit**

```bash
git add src/main/auth/pkce.ts src/main/auth/oauth.ts tests/pkce.test.ts
git commit -m "feat: support login_hint in the OAuth flow"
```

---

### Task 2: Reconnect orchestration that refuses to write on the wrong account

The bug today: `accounts:add` calls `upsertAccount` with whatever email Google returns, so picking the wrong account silently adds a second account and leaves the broken one broken. This task puts the decision in a pure, dependency-injected module so it can be tested without Electron or `ipcMain`.

**Files:**
- Modify: `src/shared/types.ts` (add `ReconnectResult` next to the other shared IPC result types)
- Create: `src/main/auth/reconnect.ts`
- Test: `tests/reconnect.test.ts`

**Interfaces:**
- Consumes: `runAuthFlow(cfg, loginHint?)` from Task 1 (injected, not imported).
- Produces:
  - `type ReconnectResult = { ok: true; email: string } | { ok: false; reason: 'wrong_account'; expected: string; actual: string } | { ok: false; reason: 'failed'; message: string }` (exported from `src/shared/types.ts`)
  - `sameEmail(a: string, b: string): boolean`
  - `performReconnect(deps: ReconnectDeps): Promise<ReconnectResult>`
  - `interface ReconnectDeps { expectedEmail: string; runFlow: (loginHint: string) => Promise<{ refreshToken: string; accessToken: string }>; fetchEmail: (accessToken: string) => Promise<string>; persist: (email: string, refreshToken: string) => void }`

- [ ] **Step 1: Add the shared result type**

In `src/shared/types.ts`, add:

```ts
/**
 * Outcome of a targeted account reconnect (`accounts:reconnect`). `wrong_account`
 * means the user signed in as a different address than the one that needed
 * reconnecting — nothing was written, so the broken account stays broken rather
 * than a second account silently appearing.
 */
export type ReconnectResult =
  | { ok: true; email: string }
  | { ok: false; reason: 'wrong_account'; expected: string; actual: string }
  | { ok: false; reason: 'failed'; message: string }
```

- [ ] **Step 2: Write the failing tests**

Create `tests/reconnect.test.ts`:

```ts
// Tests: Targeted account reconnect — email verification, no-write on mismatch, failure paths.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { listAccounts, setConnectionState, upsertAccount } from '../src/main/store/accounts'
import { performReconnect, sameEmail } from '../src/main/auth/reconnect'

function tokens(accessToken = 'at-1', refreshToken = 'rt-new') {
  return { accessToken, refreshToken }
}

test('sameEmail ignores case and surrounding whitespace', () => {
  expect(sameEmail('A@Example.com', 'a@example.com')).toBe(true)
  expect(sameEmail(' a@example.com ', 'a@example.com')).toBe(true)
  expect(sameEmail('a@example.com', 'b@example.com')).toBe(false)
})

test('a matching email persists the new refresh token and reports ok', async () => {
  const persisted: Array<[string, string]> = []
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'a@example.com',
    persist: (email, refreshToken) => persisted.push([email, refreshToken]),
  })
  expect(result).toEqual({ ok: true, email: 'a@example.com' })
  expect(persisted).toEqual([['a@example.com', 'rt-new']])
})

test('the login hint passed to the flow is the expected email', async () => {
  const hints: string[] = []
  await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async (hint) => {
      hints.push(hint)
      return tokens()
    },
    fetchEmail: async () => 'a@example.com',
    persist: () => {},
  })
  expect(hints).toEqual(['a@example.com'])
})

test('a case-different email still counts as a match', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'A@Example.COM',
    persist: () => persistCalls++,
  })
  expect(result.ok).toBe(true)
  expect(persistCalls).toBe(1)
})

test('a different email reports wrong_account and persists nothing', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'other@example.com',
    persist: () => persistCalls++,
  })
  expect(result).toEqual({
    ok: false,
    reason: 'wrong_account',
    expected: 'a@example.com',
    actual: 'other@example.com',
  })
  expect(persistCalls).toBe(0)
})

test('an aborted or failed auth flow reports failed and persists nothing', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => {
      throw new Error('OAuth flow timed out after 5 minutes')
    },
    fetchEmail: async () => 'a@example.com',
    persist: () => persistCalls++,
  })
  expect(result.ok).toBe(false)
  if (result.ok) throw new Error('unreachable')
  expect(result.reason).toBe('failed')
  expect(result.message).toContain('timed out')
  expect(persistCalls).toBe(0)
})

test('a failing profile lookup reports failed and persists nothing', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => {
      throw new Error('profile fetch failed: 500')
    },
    persist: () => persistCalls++,
  })
  expect(result.ok).toBe(false)
  if (result.ok) throw new Error('unreachable')
  expect(result.reason).toBe('failed')
  expect(persistCalls).toBe(0)
})

test('wrong_account leaves the store untouched: no new row, still reconnect_needed', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt-old'))
  setConnectionState(db, a.id, 'reconnect_needed')

  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'other@example.com',
    persist: (email, refreshToken) => {
      upsertAccount(db, email, Buffer.from(refreshToken))
    },
  })

  expect(result.ok).toBe(false)
  const rows = listAccounts(db)
  expect(rows).toHaveLength(1)
  expect(rows[0].email).toBe('a@example.com')
  expect(rows[0].connectionState).toBe('reconnect_needed')
})

test('a match through the real store flips the account back to connected', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt-old'))
  setConnectionState(db, a.id, 'reconnect_needed')

  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'a@example.com',
    persist: (email, refreshToken) => {
      upsertAccount(db, email, Buffer.from(refreshToken))
    },
  })

  expect(result.ok).toBe(true)
  const rows = listAccounts(db)
  expect(rows).toHaveLength(1)
  expect(rows[0].id).toBe(a.id)
  expect(rows[0].connectionState).toBe('connected')
})
```

- [ ] **Step 3: Run the tests to verify they fail**

Run: `npx vitest run tests/reconnect.test.ts`
Expected: FAIL — cannot resolve `../src/main/auth/reconnect`.

- [ ] **Step 4: Write the implementation**

Create `src/main/auth/reconnect.ts`:

```ts
/**
 * Targeted account reconnect: re-runs the OAuth consent flow with the broken
 * account's address as `login_hint`, then verifies that the account Google
 * actually signed in as is the one that needed reconnecting. On a mismatch it
 * persists nothing — otherwise picking the wrong account in Google's chooser
 * would silently add a second account and leave the broken one broken. Every
 * side effect is injected so the decision logic is testable without Electron.
 */

import type { ReconnectResult } from '../../shared/types'

export interface ReconnectDeps {
  /** Address of the account that needs reconnecting; also used as the login hint. */
  expectedEmail: string
  runFlow: (loginHint: string) => Promise<{ refreshToken: string; accessToken: string }>
  fetchEmail: (accessToken: string) => Promise<string>
  /** Only called on a verified match. */
  persist: (email: string, refreshToken: string) => void
}

export function sameEmail(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}

export async function performReconnect(deps: ReconnectDeps): Promise<ReconnectResult> {
  let refreshToken: string
  let accessToken: string
  try {
    ;({ refreshToken, accessToken } = await deps.runFlow(deps.expectedEmail))
  } catch (e) {
    // Covers the user closing the browser tab, the 5-minute loopback timeout,
    // and Google returning an error — all leave the store untouched.
    return { ok: false, reason: 'failed', message: String(e) }
  }

  let actual: string
  try {
    actual = await deps.fetchEmail(accessToken)
  } catch (e) {
    return { ok: false, reason: 'failed', message: String(e) }
  }

  if (!sameEmail(actual, deps.expectedEmail)) {
    return { ok: false, reason: 'wrong_account', expected: deps.expectedEmail, actual }
  }

  deps.persist(actual, refreshToken)
  return { ok: true, email: actual }
}
```

- [ ] **Step 5: Run the tests to verify they pass**

Run: `npx vitest run tests/reconnect.test.ts && npm run typecheck`
Expected: all PASS, no type errors.

- [ ] **Step 6: Commit**

```bash
git add src/shared/types.ts src/main/auth/reconnect.ts tests/reconnect.test.ts
git commit -m "feat: verify the signed-in account on reconnect"
```

---

### Task 3: Wire the `accounts:reconnect` IPC channel

**Files:**
- Modify: `src/main/ipc.ts` — add the handler after `accounts:add` (currently `src/main/ipc.ts:189-205`), and extend the imports
- Modify: `src/renderer/src/api.ts` — add `reconnectAccount` next to `addAccount` (currently `src/renderer/src/api.ts:82`), and extend the type imports

**Interfaces:**
- Consumes: `performReconnect`, `ReconnectDeps`, `ReconnectResult` (Task 2); `runAuthFlow(cfg, loginHint?)` (Task 1).
- Produces: `api.reconnectAccount(accountId: number): Promise<ReconnectResult>` for the renderer.

**Note on testing:** there is no `tests/ipc.test.ts` — `ipcMain` handlers are not unit-tested in this repo. The decision logic is already covered by Task 2; this task is verified by `npm run typecheck` and `npm run build`.

- [ ] **Step 1: Add the main-process handler**

In `src/main/ipc.ts`, add to the existing import of `./auth/oauth`-adjacent modules:

```ts
import { performReconnect } from './auth/reconnect'
```

and add `ReconnectResult` to the existing `import type { ... } from '../shared/types'` list.

Insert this handler immediately after the `accounts:add` handler:

```ts
  // Targeted reconnect for an account Google has disconnected. Unlike
  // accounts:add this passes the account's own address as login_hint and
  // verifies the result, so signing in as somebody else cannot quietly add a
  // second account while the broken one stays broken.
  ipcMain.handle('accounts:reconnect', async (_e, accountId: number): Promise<ReconnectResult> => {
    const account = listAccounts(ctx.db).find((a) => a.id === accountId)
    if (!account) return { ok: false, reason: 'failed', message: `unknown account ${accountId}` }
    const result = await performReconnect({
      expectedEmail: account.email,
      runFlow: (loginHint) => runAuthFlow(ctx.cfg, loginHint),
      fetchEmail: fetchProfileEmail,
      persist: (email, refreshToken) => {
        const row = upsertAccount(ctx.db, email, ctx.cipher.encrypt(refreshToken))
        // Same eviction as accounts:add: the cached provider still holds the
        // pre-reconnect access token, so drop all four caches and let the next
        // call rebuild from the freshly stored refresh token.
        clients.delete(row.id)
        settingsClients.delete(row.id)
        providers.delete(row.id)
        evictDirectoryCache(row.id)
      },
    })
    if (result.ok) ctx.broadcast({ scope: 'accounts' })
    return result
  })
```

- [ ] **Step 2: Expose it on the renderer api**

In `src/renderer/src/api.ts`, add `ReconnectResult` to the `import type { ... } from '../../shared/types'` list, and add this line directly below `addAccount`:

```ts
  reconnectAccount: (accountId: number) => invoke<ReconnectResult>('accounts:reconnect', accountId),
```

No preload change is needed: `src/preload/index.ts` exposes a generic `invoke(channel, ...args)` passthrough.

- [ ] **Step 3: Verify**

Run: `npm run typecheck && npm run build`
Expected: no type errors, build succeeds.

- [ ] **Step 4: Commit**

```bash
git add src/main/ipc.ts src/renderer/src/api.ts
git commit -m "feat: add accounts:reconnect IPC channel"
```

---

### Task 4: Pure state helpers for the modal and bar

Keeps the once-per-run prompt logic out of `App.tsx` and testable without a DOM.

**Files:**
- Create: `src/renderer/src/lib/reconnectState.ts`
- Test: `tests/reconnect-state.test.ts`

**Interfaces:**
- Consumes: `AccountRow` from `src/shared/types.ts`.
- Produces:
  - `type ConnectionAccount = Pick<AccountRow, 'id' | 'email' | 'connectionState'>`
  - `disconnectedAccounts<T extends ConnectionAccount>(accounts: T[]): T[]`
  - `unpromptedDisconnected<T extends ConnectionAccount>(accounts: T[], promptedIds: ReadonlySet<number>): T[]`
  - `shouldPromptReconnect(accounts: ConnectionAccount[], promptedIds: ReadonlySet<number>): boolean`

- [ ] **Step 1: Write the failing tests**

Create `tests/reconnect-state.test.ts`:

```ts
// Tests: Reconnect prompt state — which accounts are disconnected and when the modal should open.

import { expect, test } from 'vitest'
import {
  disconnectedAccounts,
  shouldPromptReconnect,
  unpromptedDisconnected,
} from '../src/renderer/src/lib/reconnectState'

const connected = (id: number) => ({ id, email: `a${id}@example.com`, connectionState: 'connected' as const })
const broken = (id: number) => ({ id, email: `a${id}@example.com`, connectionState: 'reconnect_needed' as const })

test('disconnectedAccounts keeps only reconnect_needed accounts, in order', () => {
  expect(disconnectedAccounts([connected(1), broken(2), connected(3), broken(4)]).map((a) => a.id)).toEqual([2, 4])
})

test('disconnectedAccounts returns an empty list when everything is connected', () => {
  expect(disconnectedAccounts([connected(1), connected(2)])).toEqual([])
  expect(disconnectedAccounts([])).toEqual([])
})

test('shouldPromptReconnect is false when no account is disconnected', () => {
  expect(shouldPromptReconnect([connected(1), connected(2)], new Set())).toBe(false)
  expect(shouldPromptReconnect([], new Set())).toBe(false)
})

test('shouldPromptReconnect is true for a disconnected account not yet prompted', () => {
  expect(shouldPromptReconnect([connected(1), broken(2)], new Set())).toBe(true)
})

test('shouldPromptReconnect is false once every disconnected account was prompted', () => {
  // The user clicked "Later": ids 2 and 3 went into the prompted set.
  expect(shouldPromptReconnect([broken(2), broken(3)], new Set([2, 3]))).toBe(false)
})

test('shouldPromptReconnect is true again when a NEW account disconnects after Later', () => {
  expect(shouldPromptReconnect([broken(2), broken(3)], new Set([2]))).toBe(true)
})

test('a prompted account that reconnected does not keep the prompt open', () => {
  // id 2 was prompted and is now connected again; nothing else is broken.
  expect(shouldPromptReconnect([connected(2)], new Set([2]))).toBe(false)
})

test('unpromptedDisconnected lists exactly the accounts still needing a prompt', () => {
  expect(unpromptedDisconnected([connected(1), broken(2), broken(3)], new Set([2])).map((a) => a.id)).toEqual([3])
})
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/reconnect-state.test.ts`
Expected: FAIL — cannot resolve `../src/renderer/src/lib/reconnectState`.

- [ ] **Step 3: Write the implementation**

Create `src/renderer/src/lib/reconnectState.ts`:

```ts
/**
 * Derives the reconnect UI's state from the account list: which accounts Google
 * has disconnected, and whether the blocking modal should open. The modal is
 * shown once per account per app run — "Later" records the currently broken
 * accounts, so it reappears only when a different account drops out. Pure
 * functions so this is testable without a DOM.
 */

import type { AccountRow } from '../../../shared/types'

export type ConnectionAccount = Pick<AccountRow, 'id' | 'email' | 'connectionState'>

export function disconnectedAccounts<T extends ConnectionAccount>(accounts: T[]): T[] {
  return accounts.filter((a) => a.connectionState === 'reconnect_needed')
}

export function unpromptedDisconnected<T extends ConnectionAccount>(
  accounts: T[],
  promptedIds: ReadonlySet<number>,
): T[] {
  return disconnectedAccounts(accounts).filter((a) => !promptedIds.has(a.id))
}

export function shouldPromptReconnect(accounts: ConnectionAccount[], promptedIds: ReadonlySet<number>): boolean {
  return unpromptedDisconnected(accounts, promptedIds).length > 0
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npx vitest run tests/reconnect-state.test.ts && npm run typecheck`
Expected: all PASS, no type errors.

- [ ] **Step 5: Commit**

```bash
git add src/renderer/src/lib/reconnectState.ts tests/reconnect-state.test.ts
git commit -m "feat: add reconnect prompt state helpers"
```

---

### Task 5: Localized strings for the notice

Both the bar and the modal consume these, so they land before either component. `nl` is typed `Record<keyof typeof en, string>`, so forgetting a Dutch key fails `npm run typecheck`.

**Files:**
- Modify: `src/renderer/src/i18n/en.ts` (insert after `'reconnect.message'`, currently line 531)
- Modify: `src/renderer/src/i18n/nl.ts` (insert after `'reconnect.message'`, currently line 536)

**Interfaces:**
- Produces the keys consumed by Tasks 6, 7 and 8: `reconnect.dialogTitle`, `reconnect.dialogBody`, `reconnect.later`, `reconnect.bar.one`, `reconnect.bar.many`, `reconnect.bar.review`, `reconnect.wrongAccount`, `reconnect.failed`, `reconnect.retry`, `reconnect.working`. `common.reconnect` (`'Reconnect'` / `'Opnieuw verbinden'`) already exists and is reused.

- [ ] **Step 1: Add the English keys**

In `src/renderer/src/i18n/en.ts`, directly below the existing `'reconnect.message'` line, add:

```ts
  // Blocking modal + permanent bar shown when Google has disconnected an
  // account. Distinct from 'reconnect.message' above, which is about a missing
  // gmail.settings.basic scope on an otherwise-connected account.
  'reconnect.dialogTitle': 'Account no longer connected',
  'reconnect.dialogBody':
    'Google has disconnected this account. Mail is no longer being updated and sending will fail until you reconnect.',
  'reconnect.later': 'Later',
  'reconnect.working': 'Reconnecting…',
  'reconnect.retry': 'Try again',
  'reconnect.wrongAccount':
    'You signed in as {actual}, but {expected} is the account that needs reconnecting. Nothing was changed.',
  'reconnect.failed': 'Reconnecting failed: {error}',
  'reconnect.bar.one': '{email} is no longer connected — mail is not being updated.',
  'reconnect.bar.many': '{count} accounts are no longer connected — mail is not being updated.',
  'reconnect.bar.review': 'Review',
```

- [ ] **Step 2: Add the Dutch keys**

In `src/renderer/src/i18n/nl.ts`, directly below the existing `'reconnect.message'` line, add:

```ts
  'reconnect.dialogTitle': 'Account niet meer verbonden',
  'reconnect.dialogBody':
    'Google heeft dit account losgekoppeld. Mail wordt niet meer bijgewerkt en verzenden mislukt totdat je opnieuw verbindt.',
  'reconnect.later': 'Later',
  'reconnect.working': 'Opnieuw verbinden…',
  'reconnect.retry': 'Opnieuw proberen',
  'reconnect.wrongAccount':
    'Je bent ingelogd als {actual}, maar {expected} moest opnieuw verbonden worden. Er is niets gewijzigd.',
  'reconnect.failed': 'Opnieuw verbinden mislukt: {error}',
  'reconnect.bar.one': '{email} is niet meer verbonden — mail wordt niet bijgewerkt.',
  'reconnect.bar.many': '{count} accounts zijn niet meer verbonden — mail wordt niet bijgewerkt.',
  'reconnect.bar.review': 'Bekijken',
```

- [ ] **Step 3: Verify key parity**

Run: `npm run typecheck && npm test`
Expected: no type errors (parity holds), full suite still green.

- [ ] **Step 4: Commit**

```bash
git add src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: add reconnect notice strings"
```

---

### Task 6: `ReconnectBar` — the permanent strip

Modelled on `PaneFallbackBanner` (`src/renderer/src/App.tsx:1881`) but in normal document flow rather than `fixed`, so it pushes content down instead of covering the header. Deliberately has **no dismiss button**.

**Files:**
- Create: `src/renderer/src/components/ReconnectBar.tsx`

**Interfaces:**
- Consumes: `ConnectionAccount` (Task 4); i18n keys `reconnect.bar.one`, `reconnect.bar.many`, `reconnect.bar.review`, `common.reconnect` (Task 5); the `Warning` icon from `src/renderer/src/components/icons.tsx`.
- Produces: `ReconnectBar({ accounts, onReconnect, onReview }: { accounts: ConnectionAccount[]; onReconnect: (accountId: number) => void; onReview: () => void })` — renders `null` when `accounts` is empty.

- [ ] **Step 1: Write the component**

Create `src/renderer/src/components/ReconnectBar.tsx`:

```tsx
/**
 * Permanent amber strip shown while Google has disconnected one or more
 * accounts. Sits in normal document flow above the account switcher so it
 * pushes the app down instead of covering it, and has no dismiss button: it
 * disappears only once every account is connected again. With a single broken
 * account it reconnects directly; with several it reopens the reconnect modal.
 */

import type { ConnectionAccount } from '../lib/reconnectState'
import { useT } from '../i18n'
import { Warning } from './icons'

const AMBER = '#b06000'

export function ReconnectBar({
  accounts,
  onReconnect,
  onReview,
}: {
  accounts: ConnectionAccount[]
  onReconnect: (accountId: number) => void
  onReview: () => void
}) {
  const t = useT()
  if (accounts.length === 0) return null
  const single = accounts.length === 1 ? accounts[0] : null

  return (
    <div
      role="status"
      className="flex items-center gap-3 px-4 py-2 text-[13px]"
      style={{ background: 'rgba(176,96,0,.12)', color: 'var(--text-1)', borderBottom: `1px solid ${AMBER}` }}
    >
      <Warning size={16} />
      <span className="flex-1">
        {single
          ? t('reconnect.bar.one', { email: single.email })
          : t('reconnect.bar.many', { count: accounts.length })}
      </span>
      <button
        type="button"
        className="rounded px-2 py-1 font-medium"
        style={{ color: AMBER }}
        onClick={() => (single ? onReconnect(single.id) : onReview())}
      >
        {single ? t('common.reconnect') : t('reconnect.bar.review')}
      </button>
    </div>
  )
}
```

- [ ] **Step 2: Verify it compiles**

Run: `npm run typecheck`
Expected: no type errors. (If `Warning` does not accept a `size` prop, check its `IconProps` in `src/renderer/src/components/icons.tsx:219` and match how `App.tsx` already calls it.)

- [ ] **Step 3: Commit**

```bash
git add src/renderer/src/components/ReconnectBar.tsx
git commit -m "feat: add reconnect bar component"
```

---

### Task 7: `ReconnectDialog` — the blocking modal

Same overlay shell as `ShortcutSettingsModal` (`src/renderer/src/components/ShortcutSettingsModal.tsx:154`): fixed backdrop, click-outside, capture-phase Escape so `App.tsx`'s bubble-phase keyboard router never sees the key.

**Files:**
- Create: `src/renderer/src/components/ReconnectDialog.tsx`

**Interfaces:**
- Consumes: `ConnectionAccount` (Task 4); `ReconnectResult` from `src/shared/types.ts` (Task 2); i18n keys `reconnect.dialogTitle`, `reconnect.dialogBody`, `reconnect.later`, `reconnect.working`, `reconnect.retry`, `reconnect.wrongAccount`, `reconnect.failed`, `common.reconnect` (Task 5).
- Produces: `ReconnectDialog({ accounts, onReconnect, onClose }: { accounts: ConnectionAccount[]; onReconnect: (accountId: number) => Promise<ReconnectResult>; onClose: () => void })`.

`onReconnect` resolves with the outcome so the dialog can render a per-account error and stay open. The dialog never closes itself on failure; `App.tsx` closes it when `accounts` becomes empty.

- [ ] **Step 1: Write the component**

Create `src/renderer/src/components/ReconnectDialog.tsx`:

```tsx
/**
 * Blocking modal shown when Google has disconnected one or more accounts. Lists
 * a row per account with its own reconnect button, explains that mail has
 * stopped syncing, and offers "Later" to dismiss (the permanent ReconnectBar
 * stays behind). A failed attempt — wrong Google account, aborted consent — is
 * reported inline on that row and leaves the modal open, because nothing was
 * changed and the account still needs reconnecting.
 */

import { useEffect, useState } from 'react'
import type { ReconnectResult } from '../../../shared/types'
import type { ConnectionAccount } from '../lib/reconnectState'
import { useT } from '../i18n'
import { Warning } from './icons'

const AMBER = '#b06000'

export function ReconnectDialog({
  accounts,
  onReconnect,
  onClose,
}: {
  accounts: ConnectionAccount[]
  onReconnect: (accountId: number) => Promise<ReconnectResult>
  onClose: () => void
}) {
  const t = useT()
  const [busyId, setBusyId] = useState<number | null>(null)
  const [errors, setErrors] = useState<Record<number, string>>({})

  // Capture-phase so App's bubble-phase shortcut router never sees the key.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  const attempt = async (accountId: number) => {
    setBusyId(accountId)
    setErrors((prev) => {
      const next = { ...prev }
      delete next[accountId]
      return next
    })
    try {
      const result = await onReconnect(accountId)
      if (!result.ok) {
        const message =
          result.reason === 'wrong_account'
            ? t('reconnect.wrongAccount', { actual: result.actual, expected: result.expected })
            : t('reconnect.failed', { error: result.message })
        setErrors((prev) => ({ ...prev, [accountId]: message }))
      }
    } finally {
      setBusyId(null)
    }
  }

  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('reconnect.dialogTitle')}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[80vh] w-[520px] overflow-y-auto rounded-2xl p-6"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <div className="mb-3 flex items-center gap-2" style={{ color: AMBER }}>
          <Warning size={18} />
          <h2 style={{ fontSize: 16, fontWeight: 600 }}>{t('reconnect.dialogTitle')}</h2>
        </div>
        <p className="mb-4" style={{ fontSize: 13, color: 'var(--text-2)' }}>
          {t('reconnect.dialogBody')}
        </p>

        {accounts.map((a) => (
          <div key={a.id} className="py-2.5" style={{ borderTop: '1px solid var(--hairline)' }}>
            <div className="flex items-center justify-between gap-3">
              <span className="min-w-0 flex-1 truncate" style={{ fontSize: 13 }}>
                {a.email}
              </span>
              <button
                type="button"
                disabled={busyId !== null}
                onClick={() => void attempt(a.id)}
                className="shrink-0 rounded-full px-3 py-1.5 text-xs font-medium disabled:opacity-60"
                style={{ background: AMBER, color: '#fff' }}
              >
                {busyId === a.id
                  ? t('reconnect.working')
                  : errors[a.id]
                    ? t('reconnect.retry')
                    : t('common.reconnect')}
              </button>
            </div>
            {errors[a.id] && (
              <p className="mt-1.5" style={{ fontSize: 12, color: AMBER }}>
                {errors[a.id]}
              </p>
            )}
          </div>
        ))}

        <div className="mt-4 flex justify-end" style={{ borderTop: '1px solid var(--hairline)', paddingTop: 12 }}>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full px-3 py-1.5 text-xs font-medium"
            style={{ color: 'var(--text-2)' }}
          >
            {t('reconnect.later')}
          </button>
        </div>
      </div>
    </div>
  )
}
```

- [ ] **Step 2: Verify it compiles**

Run: `npm run typecheck`
Expected: no type errors.

- [ ] **Step 3: Commit**

```bash
git add src/renderer/src/components/ReconnectDialog.tsx
git commit -m "feat: add reconnect dialog component"
```

---

### Task 8: Wire the bar and modal into `App.tsx`

**Files:**
- Modify: `src/renderer/src/App.tsx` — imports (near `src/renderer/src/App.tsx:43-58`), new state near the other `useState` calls (around `src/renderer/src/App.tsx:170`), the reconnect callbacks near `addAccount` (`src/renderer/src/App.tsx:673`), the bar mount above `<AccountSwitcher>` (`src/renderer/src/App.tsx:1553`), and the modal mount beside the other modals (after the `ShortcutSettingsModal` block, `src/renderer/src/App.tsx:1856-1864`)
- Modify: `src/renderer/src/components/AccountSwitcher.tsx:40,52,224-235` — new `onReconnect` prop

**Interfaces:**
- Consumes: `ReconnectBar` (Task 6), `ReconnectDialog` (Task 7), `disconnectedAccounts` / `shouldPromptReconnect` (Task 4), `api.reconnectAccount` (Task 3), plus `setToast` and `t` which already exist in `App.tsx`.
- Produces: nothing for later tasks — this is the last task.

- [ ] **Step 1: Add the imports**

In `src/renderer/src/App.tsx`, alongside the other component imports:

```ts
import { ReconnectBar } from './components/ReconnectBar'
import { ReconnectDialog } from './components/ReconnectDialog'
import { disconnectedAccounts, shouldPromptReconnect } from './lib/reconnectState'
```

- [ ] **Step 2: Add the state**

Near the other `useState` declarations:

```ts
  // Accounts already shown in the reconnect modal this app run. Deliberately
  // in-memory: "Later" silences the modal for the accounts that are broken
  // right now, a newly broken account still raises it, and a restart shows it
  // again. The ReconnectBar is unaffected and stays until every account is back.
  const [promptedReconnect, setPromptedReconnect] = useState<ReadonlySet<number>>(new Set())
  const [reconnectDialogOpen, setReconnectDialogOpen] = useState(false)
```

- [ ] **Step 3: Derive the disconnected list and auto-open the modal**

After `accounts` is available (below the other derived values / effects):

```ts
  const brokenAccounts = disconnectedAccounts(accounts)

  // Raise the modal as soon as an account we have not prompted for goes bad.
  useEffect(() => {
    if (shouldPromptReconnect(accounts, promptedReconnect)) setReconnectDialogOpen(true)
  }, [accounts, promptedReconnect])

  // Everything is connected again — close the modal and forget the prompt set so
  // a future disconnect prompts afresh.
  useEffect(() => {
    if (brokenAccounts.length === 0) {
      setReconnectDialogOpen(false)
      setPromptedReconnect((prev) => (prev.size === 0 ? prev : new Set()))
    }
  }, [brokenAccounts.length])

  const dismissReconnectDialog = useCallback(() => {
    setPromptedReconnect((prev) => {
      const next = new Set(prev)
      for (const a of disconnectedAccounts(accounts)) next.add(a.id)
      return next
    })
    setReconnectDialogOpen(false)
  }, [accounts])

  // Raw attempt: resolves with the outcome so ReconnectDialog can render the
  // failure inline on the offending row and stay open.
  const reconnectAccount = useCallback((accountId: number) => api.reconnectAccount(accountId), [])

  // Same attempt from the bar or the account switcher, where there is no row to
  // put an error on — report the failure as a toast instead of swallowing it.
  const reconnectAccountWithToast = useCallback(
    async (accountId: number) => {
      const result = await api.reconnectAccount(accountId)
      if (result.ok) return
      setToast(
        result.reason === 'wrong_account'
          ? t('reconnect.wrongAccount', { actual: result.actual, expected: result.expected })
          : t('reconnect.failed', { error: result.message }),
      )
    },
    [t],
  )
```

- [ ] **Step 4: Mount the bar**

In the returned JSX, insert directly above `<AccountSwitcher`:

```tsx
      <ReconnectBar
        accounts={brokenAccounts}
        onReconnect={(id) => void reconnectAccountWithToast(id)}
        onReview={() => setReconnectDialogOpen(true)}
      />
```

- [ ] **Step 5: Mount the modal**

After the `{shortcutEditorOpen && ( ... )}` block:

```tsx
      {reconnectDialogOpen && brokenAccounts.length > 0 && (
        <ReconnectDialog
          accounts={brokenAccounts}
          onReconnect={reconnectAccount}
          onClose={dismissReconnectDialog}
        />
      )}
```

- [ ] **Step 6: Point the account switcher at the targeted flow**

The switcher's per-account Reconnect button still calls `onAdd()` — the untargeted flow this feature exists to replace. Give it its own prop.

In `src/renderer/src/components/AccountSwitcher.tsx`, add `onReconnect` to the destructured parameter list (after `onAdd,` on line 40) and to the type (after `onAdd: () => void` on line 52):

```ts
  onReconnect,
```

```ts
  onReconnect: (accountId: number) => void
```

Then change the per-account Reconnect button (currently `src/renderer/src/components/AccountSwitcher.tsx:224-235`) so its `onClick` targets that account:

```tsx
                  {a.connectionState === 'reconnect_needed' && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation()
                        onReconnect(a.id)
                      }}
                      className="shrink-0 rounded-full px-2 py-1 text-xs font-medium text-[#b06000] hover:bg-[var(--hover)]"
                    >
                      {t('common.reconnect')}
                    </button>
                  )}
```

Leave the "Add account" button at the bottom of the menu (line 254) on `onAdd` — adding an account has no expected address, so it correctly keeps Google's account chooser.

Finally, in `src/renderer/src/App.tsx`, pass the new prop on the `<AccountSwitcher>` element, directly below `onAdd={addAccount}`:

```tsx
        onReconnect={(id) => void reconnectAccountWithToast(id)}
```

- [ ] **Step 7: Verify the whole thing**

Run: `npm test && npm run typecheck && npm run build`
Expected: full suite green (previous count plus the ~20 new tests), no type errors, build succeeds.

- [ ] **Step 8: Commit**

```bash
git add src/renderer/src/App.tsx src/renderer/src/components/AccountSwitcher.tsx
git commit -m "feat: show a blocking notice when an account needs reconnecting"
```

---

## Manual verification (native Windows)

Automated tests cannot exercise the real Google consent flow. After Task 8, use the `deploy-to-windows` skill to sync this branch to `C:\dev\gmail-native` and check:

1. Revoke the app's access for one account at `myaccount.google.com/permissions`, then let the app sync (or restart it). Within seconds the modal should appear and the amber bar should be present behind it.
2. Click **Later** — the modal closes, the bar stays.
3. Click **Reconnect** in the bar and sign in with the **correct** account: bar and modal disappear, mail resumes syncing.
4. Repeat the revoke, then click **Reconnect** and deliberately sign in with a **different** Google account: the dialog must show the wrong-account message, no second account may appear in the switcher, and the original account must still be flagged.
5. Restart the app while an account is still disconnected: the modal appears once more.

## Self-Review Notes

Spec coverage check — every section maps to a task:

| Spec section | Task |
|---|---|
| 1. Detectie — onveranderd | none needed (explicitly out of scope; Global Constraints forbid touching `token-provider.ts`) |
| 2. Blokkerende modal | 7 (component), 8 (mount, once-per-run behaviour), 4 (prompt logic), 5 (strings) |
| 2. Herhaalgedrag / "Later" | 4 (tests for the Later-then-new-account case), 8 (`dismissReconnectDialog`) |
| 3. Permanente balk | 6 (component), 8 (mount above `AccountSwitcher`) |
| 3. Balk hangt aan accountstate, niet aan modal | 8 (bar is driven by `brokenAccounts`, not `reconnectDialogOpen`) |
| 4. `login_hint` | 1 |
| 4. `accounts:reconnect`, verify, no-write on mismatch | 2 (logic + tests), 3 (wiring) |
| 4. Cache eviction on success | 3 |
| 4. Aborted/failed flow leaves db untouched | 2 (test), 7 (inline error, modal stays open) |
| 4. Multiple broken accounts: one recovers, modal stays for the rest | 7 (row list), 8 (`brokenAccounts` drives both) |
| 5. Pure helpers | 4 |
| 6. Localisatie (en + nl) | 5 |
| 7. Tests | 1, 2, 4 |

Two decisions beyond the letter of the spec, both required to make section 4 actually hold:

- **Task 8 Step 6** retargets the account switcher's existing Reconnect button at `accounts:reconnect`. Leaving it on `onAdd` would keep one untargeted path alive — exactly the bug section 4 removes.
- **`reconnectAccountWithToast`** exists because the bar and the switcher have no row to print an inline error on. Without it, a wrong-account reconnect started from the bar would fail silently, which defeats the point of the feature.
