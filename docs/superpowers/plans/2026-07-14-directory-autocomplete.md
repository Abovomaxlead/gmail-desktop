# Directory Autocomplete Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement the approved spec `docs/superpowers/specs/2026-07-14-directory-autocomplete-design.md`: recipient autocomplete (composer To/Cc) gains the Google Workspace domain directory as a second suggestion source via the People API (`people:searchDirectoryPeople`), so colleagues the user never corresponded with become findable while composing. Local mail-history suggestions keep their existing ranking and always appear first; directory-only hits are appended below, deduplicated case-insensitively by email. Any directory failure (missing scope pre-reconnect, consumer account, People API disabled, network trouble, 3 s timeout) silently degrades to local-only suggestions.

**Architecture:** A new People API module (`src/main/google/people.ts`) pairs a fully unit-tested pure response mapper with a thin 3 s-AbortController fetch wrapper; a new `contacts:searchDirectory` IPC handler beside `contacts:suggest` wraps it with a per-account 60 s-TTL LRU query cache, a <2-char guard, and the silent-degradation policy, reusing the same `AccountTokenProvider` the Gmail client uses. In the renderer, `RecipientField` fires the existing local suggest and the new directory search in parallel from 2 typed characters; a tested pure `mergeSuggestions` appends deduped directory-only hits below local history and the dropdown rendering stays untouched. The new `directory.readonly` OAuth scope rides the existing reconnect machinery (gmail.settings.basic precedent): pre-reconnect tokens simply 403 and the handler degrades to `[]`.

**Tech Stack:** Electron 42.6.1 + React + TypeScript (electron-vite), vitest 4 (node environment, pure-function tests only — no DOM/jsdom), native `fetch` + `AbortController` in the main process, existing preload `invoke` passthrough (no preload changes needed).

## Global Constraints

- **TDD strictly** for all pure logic: write the failing test first, run it and watch it fail for the right reason, then implement, then watch it pass. IPC/fetch/component wiring that vitest-node cannot exercise is verified manually in Task 6, exactly as the spec's Testing section prescribes.
- **Commit style:** type-only Conventional Commits (`feat:`, `fix:`, `test:`, `chore:`, …) with no scope, imperative mood, summary under 72 chars, **NO Co-authored-by trailer**.
- **`npm run typecheck` and `npm test` (full suite, baseline 504 tests) must be green at every commit.** Expected counts after each task are listed in the steps; if the baseline moved, expect baseline + the same delta.
- **Composing must never break on directory failure:** 3 s timeout on the People API call, `[]` returned on ANY error, at most one log line per account per session. The renderer additionally `.catch`es the directory promise so even an IPC-level failure cannot suppress local suggestions.
- **Directory results never outrank local-history suggestions:** local ranking is untouched and all local rows precede all directory-only rows — enforced by `mergeSuggestions` and pinned by its tests.
- **No new user-facing strings** are expected (names and emails are data, not UI copy; the failure log is a dev-facing `console.warn`, not user-facing). If any task ends up adding a user-visible label, it MUST go through `src/renderer/src/i18n/en.ts` AND `nl.ts` per `.claude/skills/localizing-ui-strings/SKILL.md` (real informal-"je" Dutch, matching section comments in both files).
- Out of scope (do not build): Admin SDK directory, profile photos, org-unit/job-title display, offline directory sync.

---

### Task 1: OAuth scope + shared `DirectoryPerson` type

Append `https://www.googleapis.com/auth/directory.readonly` to `GMAIL_SCOPES`, extending the existing scope-list comment the same way the gmail.settings.basic precedent did (existing tokens keep working for mail; the new API 403s until reconnect). Add the `DirectoryPerson` wire shape to shared types — it is deliberately NOT a `ContactSuggestion` (directory hits carry no local usage stats).

**Files:**
- Modify: `/home/developer/projects/gmail-native/src/main/auth/oauth.ts` (GMAIL_SCOPES, line ~10)
- Modify: `/home/developer/projects/gmail-native/src/shared/types.ts` (next to `ContactSuggestion`, line ~233)
- Test: `/home/developer/projects/gmail-native/tests/oauth.test.ts` (append one test)

**Interfaces:**
- Consumes: nothing new.
- Produces:
  ```ts
  // src/main/auth/oauth.ts — extended constant (existing exports, new entry)
  export const GMAIL_SCOPES: string[] // now 3 entries, directory.readonly last
  export const GMAIL_SCOPE: string    // unchanged join(' ')

  // src/shared/types.ts
  export interface DirectoryPerson {
    name: string | null
    email: string
  }
  ```

**Steps:**

- [ ] Append the failing scope-pin test to `/home/developer/projects/gmail-native/tests/oauth.test.ts`. First widen its import line (currently line 2):

  ```ts
  import { exchangeCode, GMAIL_SCOPE, GMAIL_SCOPES, InvalidGrantError, refreshAccessToken } from '../src/main/auth/oauth'
  ```

  then add at the end of the file:

  ```ts
  test('GMAIL_SCOPES requests mail, settings and directory access', () => {
    expect(GMAIL_SCOPES).toEqual([
      'https://www.googleapis.com/auth/gmail.modify',
      'https://www.googleapis.com/auth/gmail.settings.basic',
      'https://www.googleapis.com/auth/directory.readonly',
    ])
    expect(GMAIL_SCOPE).toBe(GMAIL_SCOPES.join(' '))
  })
  ```

- [ ] Run `npm test -- tests/oauth.test.ts` — expect the new test to FAIL: `toEqual` mismatch, actual array has only the two existing scopes (the other oauth tests stay green).
- [ ] In `/home/developer/projects/gmail-native/src/main/auth/oauth.ts`, replace the scope comment + constant (lines 5–13) with:

  ```ts
  // Space-delimited OAuth scope list. gmail.modify drives all mail features;
  // gmail.settings.basic unlocks the Gmail settings tabs (vacation, filters,
  // signature, imap/pop, language); directory.readonly powers Workspace
  // directory autocomplete while composing. Existing account tokens predate
  // the later scopes — settings calls 403 until the user reconnects
  // (per-account banner), and directory search silently degrades to no
  // directory results until then.
  export const GMAIL_SCOPES = [
    'https://www.googleapis.com/auth/gmail.modify',
    'https://www.googleapis.com/auth/gmail.settings.basic',
    'https://www.googleapis.com/auth/directory.readonly',
  ]
  ```

- [ ] Run `npm test -- tests/oauth.test.ts` — expect all green.
- [ ] In `/home/developer/projects/gmail-native/src/shared/types.ts`, add directly below the `ContactSuggestion` interface (end of file):

  ```ts
  // One organisation-directory hit from the Google People API
  // (people:searchDirectoryPeople), mapped in src/main/google/people.ts.
  // Deliberately NOT a ContactSuggestion: directory hits carry no local usage
  // stats — the renderer merges them BELOW local history via mergeSuggestions.
  export interface DirectoryPerson {
    name: string | null
    email: string
  }
  ```

- [ ] Run `npm run typecheck` and `npm test` (full suite) — expect both green, 505 tests (baseline 504 + 1).
- [ ] Commit:

  ```bash
  git add src/main/auth/oauth.ts src/shared/types.ts tests/oauth.test.ts
  git commit -m "feat: add directory.readonly scope and DirectoryPerson type"
  ```

---

### Task 2: People API module — pure mapper + 3 s fetch wrapper

New `src/main/google/people.ts` (new `google/` directory: this is a People API client, not a Gmail one — do NOT touch `src/main/gmail/client.ts`). The pure `mapDirectoryResponse` carries the tests (fixture JSON, missing names, multi-address people, empty/absent `people`); `searchDirectory` is a thin fetch wrapper tested with an injected `fetchFn` (URL/params/header pinning + non-2xx throw), mirroring the `fakeFetch` convention in `tests/oauth.test.ts`. It THROWS on failure — the IPC layer (Task 3) owns catching and degrading to `[]`.

**Files:**
- Create: `/home/developer/projects/gmail-native/src/main/google/people.ts`
- Test: `/home/developer/projects/gmail-native/tests/people-directory.test.ts`

**Interfaces:**
- Consumes: `DirectoryPerson` from `../../shared/types` (Task 1); global `fetch`/`AbortController`.
- Produces:
  ```ts
  export interface SearchDirectoryResponse {
    people?: { names?: { displayName?: string }[]; emailAddresses?: { value?: string }[] }[]
  }
  export class DirectoryApiError extends Error {
    constructor(message: string, public status: number)
  }
  export function mapDirectoryResponse(json: SearchDirectoryResponse): DirectoryPerson[]
  export function searchDirectory(
    token: string,
    query: string,
    fetchFn?: typeof fetch,
  ): Promise<DirectoryPerson[]>
  ```

**Steps:**

- [ ] Write the failing mapper tests at `/home/developer/projects/gmail-native/tests/people-directory.test.ts`:

  ```ts
  import { expect, test } from 'vitest'
  import { mapDirectoryResponse } from '../src/main/google/people'

  test('maps first display name + email address to a DirectoryPerson', () => {
    const json = {
      people: [
        {
          names: [{ displayName: 'Ann Smith' }, { displayName: 'A. Smith' }],
          emailAddresses: [{ value: 'ann@corp.com' }],
        },
      ],
    }
    expect(mapDirectoryResponse(json)).toEqual([{ name: 'Ann Smith', email: 'ann@corp.com' }])
  })

  test('a person with multiple addresses yields one entry per address', () => {
    const json = {
      people: [
        {
          names: [{ displayName: 'Bob Jones' }],
          emailAddresses: [{ value: 'bob@corp.com' }, { value: 'bob.jones@corp.com' }],
        },
      ],
    }
    expect(mapDirectoryResponse(json)).toEqual([
      { name: 'Bob Jones', email: 'bob@corp.com' },
      { name: 'Bob Jones', email: 'bob.jones@corp.com' },
    ])
  })

  test('missing names are tolerated as null', () => {
    const json = { people: [{ emailAddresses: [{ value: 'noreply@corp.com' }] }] }
    expect(mapDirectoryResponse(json)).toEqual([{ name: null, email: 'noreply@corp.com' }])
  })

  test('a person without email addresses is dropped', () => {
    const json = { people: [{ names: [{ displayName: 'Ghost' }] }] }
    expect(mapDirectoryResponse(json)).toEqual([])
  })

  test('email entries without a value are dropped', () => {
    const json = {
      people: [{ names: [{ displayName: 'Cee' }], emailAddresses: [{}, { value: 'cee@corp.com' }] }],
    }
    expect(mapDirectoryResponse(json)).toEqual([{ name: 'Cee', email: 'cee@corp.com' }])
  })

  test('empty people array maps to empty', () => {
    expect(mapDirectoryResponse({ people: [] })).toEqual([])
  })

  test('response without a people key maps to empty', () => {
    expect(mapDirectoryResponse({})).toEqual([])
  })
  ```

- [ ] Run `npm test -- tests/people-directory.test.ts` — expect failure: `Cannot find module '../src/main/google/people'` (the module does not exist yet).
- [ ] Create `/home/developer/projects/gmail-native/src/main/google/people.ts` with the mapper only:

  ```ts
  import type { DirectoryPerson } from '../../shared/types'

  // Google People API directory search (people:searchDirectoryPeople). The
  // wire shape covers only what we read — every level may be missing.
  export interface SearchDirectoryResponse {
    people?: { names?: { displayName?: string }[]; emailAddresses?: { value?: string }[] }[]
  }

  // Pure mapper: one DirectoryPerson per email address value. A person's
  // first display name applies to all their addresses; nameless people are
  // kept (null name), address-less people are dropped.
  export function mapDirectoryResponse(json: SearchDirectoryResponse): DirectoryPerson[] {
    const out: DirectoryPerson[] = []
    for (const p of json.people ?? []) {
      const name = p.names?.[0]?.displayName ?? null
      for (const a of p.emailAddresses ?? []) {
        if (a.value) out.push({ name, email: a.value })
      }
    }
    return out
  }
  ```

- [ ] Run `npm test -- tests/people-directory.test.ts` — expect all 7 green.
- [ ] Run `npm run typecheck` and `npm test` — expect green, 512 tests (505 + 7).
- [ ] Commit:

  ```bash
  git add src/main/google/people.ts tests/people-directory.test.ts
  git commit -m "feat: add people directory response mapper"
  ```

- [ ] Append the failing fetch-wrapper tests to `/home/developer/projects/gmail-native/tests/people-directory.test.ts` (same `fakeFetch` style as `tests/oauth.test.ts`):

  ```ts
  import { DirectoryApiError, searchDirectory } from '../src/main/google/people'

  function fakeFetch(status: number, body: unknown): { calls: { url: string; init: RequestInit }[]; fn: typeof fetch } {
    const calls: { url: string; init: RequestInit }[] = []
    const fn = (async (url: unknown, init: unknown) => {
      calls.push({ url: String(url), init: init as RequestInit })
      return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })
    }) as typeof fetch
    return { calls, fn }
  }

  test('searchDirectory queries the People API with bearer token and abort signal', async () => {
    const { calls, fn } = fakeFetch(200, {
      people: [{ names: [{ displayName: 'Ann Smith' }], emailAddresses: [{ value: 'ann@corp.com' }] }],
    })
    const people = await searchDirectory('tok-123', 'ann', fn)
    const url = new URL(calls[0].url)
    expect(url.origin + url.pathname).toBe('https://people.googleapis.com/v1/people:searchDirectoryPeople')
    expect(url.searchParams.get('query')).toBe('ann')
    expect(url.searchParams.get('readMask')).toBe('names,emailAddresses')
    expect(url.searchParams.get('sources')).toBe('DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE')
    expect(url.searchParams.get('pageSize')).toBe('10')
    expect((calls[0].init.headers as Record<string, string>).Authorization).toBe('Bearer tok-123')
    expect(calls[0].init.signal).toBeInstanceOf(AbortSignal)
    expect(people).toEqual([{ name: 'Ann Smith', email: 'ann@corp.com' }])
  })

  test('searchDirectory throws DirectoryApiError carrying the status on non-2xx', async () => {
    const { fn } = fakeFetch(403, { error: { status: 'PERMISSION_DENIED' } })
    await expect(searchDirectory('tok', 'ann', fn)).rejects.toBeInstanceOf(DirectoryApiError)
    await expect(searchDirectory('tok', 'ann', fn)).rejects.toMatchObject({ status: 403 })
  })
  ```

  (Merge the new import into the existing import from `'../src/main/google/people'` — one import statement total.)

- [ ] Run `npm test -- tests/people-directory.test.ts` — expect the 2 new tests to FAIL: `searchDirectory`/`DirectoryApiError` are not exported yet (the 7 mapper tests stay green).
- [ ] Add the fetch wrapper to `/home/developer/projects/gmail-native/src/main/google/people.ts` (below the mapper):

  ```ts
  const SEARCH_URL = 'https://people.googleapis.com/v1/people:searchDirectoryPeople'
  const TIMEOUT_MS = 3000

  export class DirectoryApiError extends Error {
    constructor(
      message: string,
      public status: number,
    ) {
      super(message)
    }
  }

  // Thin fetch wrapper with a hard 3s cap. Throws (DirectoryApiError on
  // non-2xx, AbortError on timeout, TypeError on network trouble) — the IPC
  // layer catches EVERYTHING and degrades to [] so composing never breaks.
  export async function searchDirectory(
    token: string,
    query: string,
    fetchFn: typeof fetch = fetch,
  ): Promise<DirectoryPerson[]> {
    const params = new URLSearchParams({
      query,
      readMask: 'names,emailAddresses',
      sources: 'DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE',
      pageSize: '10',
    })
    const controller = new AbortController()
    const timer = setTimeout(() => controller.abort(), TIMEOUT_MS)
    try {
      const res = await fetchFn(`${SEARCH_URL}?${params.toString()}`, {
        headers: { Authorization: `Bearer ${token}` },
        signal: controller.signal,
      })
      if (!res.ok) throw new DirectoryApiError(`directory search failed: ${res.status}`, res.status)
      return mapDirectoryResponse((await res.json()) as SearchDirectoryResponse)
    } finally {
      clearTimeout(timer)
    }
  }
  ```

- [ ] Run `npm test -- tests/people-directory.test.ts` — expect all 9 green.
- [ ] Run `npm run typecheck` and `npm test` — expect green, 514 tests (512 + 2).
- [ ] Commit:

  ```bash
  git add src/main/google/people.ts tests/people-directory.test.ts
  git commit -m "feat: add directory search fetch wrapper"
  ```

---

### Task 3: `contacts:searchDirectory` IPC handler + renderer API wrapper

New handler beside `contacts:suggest` (src/main/ipc.ts:238), reusing `providerFor(ctx, accountId).getAccessToken()` — the same `AccountTokenProvider` the Gmail client uses (do NOT go through `GmailClient`). Cache follows the existing `contactCache` precedent: inline module-level maps in ipc.ts, NOT extracted into a pure module (the suggest cache didn't extract either) — so this task is wiring-only with no new unit test; the spec's Testing section assigns it to manual verification (Task 6). Per-account LRU keyed by normalized query, 60 s TTL, capped at 50 entries; queries under 2 chars return `[]` with no network call; every failure returns `[]` and logs at most once per account per session. Reconnect (`accounts:add` upserts by email) and `accounts:remove` evict the cache and the log-once flag, mirroring the existing three-map eviction.

**Files:**
- Modify: `/home/developer/projects/gmail-native/src/main/ipc.ts`
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/api.ts`
- Test: none (wiring; manual verification in Task 6, mirroring the untested `contacts:suggest` handler)

**Interfaces:**
- Consumes: `searchDirectory` from `./google/people` (Task 2); `DirectoryPerson` from `../shared/types` (Task 1); existing `providerFor(ctx: AppContext, accountId: number): AccountTokenProvider` and its `getAccessToken(force?: boolean): Promise<string>`.
- Produces:
  ```ts
  // IPC channel (main): 'contacts:searchDirectory'
  // handler: async (_e, accountId: number, query: string) => Promise<DirectoryPerson[]>

  // src/renderer/src/api.ts
  searchDirectory: (accountId: number, query: string) => Promise<DirectoryPerson[]>
  ```

**Steps:**

- [ ] In `/home/developer/projects/gmail-native/src/main/ipc.ts`, add the imports (beside the existing contacts imports at lines 38–39):

  ```ts
  import type { DirectoryPerson } from '../shared/types'
  import { searchDirectory } from './google/people'
  ```

- [ ] In the same file, add the cache block directly below the existing `invalidateContactCache` function (after line 57):

  ```ts
  // Directory-autocomplete cache: per-account query→result map, 60s TTL, LRU
  // capped at 50 entries (Map insertion order; hits re-insert to refresh
  // recency). Inline in the IPC layer like contactCache above — but keyed per
  // normalized query, since every miss is a network call. `directoryLogged`
  // keeps failures to ONE log line per account per session: directory trouble
  // (missing scope pre-reconnect, consumer account, People API disabled,
  // offline) must stay invisible while composing.
  const DIRECTORY_TTL_MS = 60_000
  const DIRECTORY_CACHE_MAX = 50
  interface DirectoryCacheEntry {
    at: number
    people: DirectoryPerson[]
  }
  const directoryCache = new Map<number, Map<string, DirectoryCacheEntry>>()
  const directoryLogged = new Set<number>()

  function evictDirectoryCache(accountId: number): void {
    directoryCache.delete(accountId)
    directoryLogged.delete(accountId)
  }
  ```

- [ ] In the `accounts:add` handler (line ~138), add one line after `providers.delete(account.id)` — a reconnect mints a broader-scoped token, so stale results and the log-once failure flag must not survive it:

  ```ts
  evictDirectoryCache(account.id)
  ```

- [ ] In the `accounts:remove` handler (line ~307), add one line after `providers.delete(accountId)`:

  ```ts
  evictDirectoryCache(accountId)
  ```

- [ ] Add the handler directly below the `contacts:suggest` handler (after line 246):

  ```ts
  // Directory autocomplete: async sibling of contacts:suggest backed by the
  // People API domain directory. Every failure degrades to [] so the composer
  // keeps working on local history alone; sub-2-char queries never hit the
  // network. Token comes from the same per-account provider the Gmail client
  // uses.
  ipcMain.handle(
    'contacts:searchDirectory',
    async (_e, accountId: number, query: string): Promise<DirectoryPerson[]> => {
      const q = query.trim().toLowerCase()
      if (q.length < 2) return []
      let perAccount = directoryCache.get(accountId)
      if (!perAccount) {
        perAccount = new Map()
        directoryCache.set(accountId, perAccount)
      }
      const hit = perAccount.get(q)
      if (hit && Date.now() - hit.at < DIRECTORY_TTL_MS) {
        perAccount.delete(q) // re-insert to refresh LRU recency
        perAccount.set(q, hit)
        return hit.people
      }
      try {
        const token = await providerFor(ctx, accountId).getAccessToken()
        const people = await searchDirectory(token, q)
        perAccount.delete(q)
        perAccount.set(q, { at: Date.now(), people })
        if (perAccount.size > DIRECTORY_CACHE_MAX) {
          const oldest = perAccount.keys().next().value
          if (oldest !== undefined) perAccount.delete(oldest)
        }
        return people
      } catch (e) {
        if (!directoryLogged.has(accountId)) {
          directoryLogged.add(accountId)
          console.warn(`[directory] account ${accountId} search failed (logged once per session):`, e)
        }
        return []
      }
    },
  )
  ```

- [ ] In `/home/developer/projects/gmail-native/src/renderer/src/api.ts`, add `DirectoryPerson` to the existing type import from `'../../shared/types'`, then add the wrapper directly below `suggestContacts` (line ~101):

  ```ts
  // Directory autocomplete sibling of suggestContacts. The main process
  // already degrades every failure to [] — callers still .catch() so an
  // IPC-level failure can't take local suggestions down with it.
  searchDirectory: (accountId: number, query: string) =>
    invoke<DirectoryPerson[]>('contacts:searchDirectory', accountId, query),
  ```

- [ ] Run `npm run typecheck` and `npm test` — expect green, 514 tests (unchanged; wiring only).
- [ ] Commit:

  ```bash
  git add src/main/ipc.ts src/renderer/src/api.ts
  git commit -m "feat: add directory search ipc with per-account cache"
  ```

---

### Task 4: Pure `mergeSuggestions` helper

Renderer lib (the only consumer is `RecipientField`; neighboring convention: pure renderer helpers like `selection.ts`/`dropTargets.ts` live in `src/renderer/src/lib/` and are tested from `tests/`). Owns dedupe + ordering: all local rows first in given order (existing ranking untouched), then directory-only rows in API order; dedupe case-insensitive by email with local winning; directory emails lowercased to match the local store's convention (which also keeps the dropdown's `key={s.email}` unique). Output is bounded by the inputs (8 local + 10 directory), so no extra cap.

**Files:**
- Create: `/home/developer/projects/gmail-native/src/renderer/src/lib/mergeSuggestions.ts`
- Test: `/home/developer/projects/gmail-native/tests/merge-suggestions.test.ts`

**Interfaces:**
- Consumes: `ContactSuggestion`, `DirectoryPerson` from `../../../shared/types`.
- Produces:
  ```ts
  export function mergeSuggestions(
    local: ContactSuggestion[],
    directory: DirectoryPerson[],
  ): ContactSuggestion[]
  ```

**Steps:**

- [ ] Write the failing tests at `/home/developer/projects/gmail-native/tests/merge-suggestions.test.ts`:

  ```ts
  import { expect, test } from 'vitest'
  import { mergeSuggestions } from '../src/renderer/src/lib/mergeSuggestions'
  import type { ContactSuggestion, DirectoryPerson } from '../src/shared/types'

  const local = (email: string, name: string | null = null, count = 1): ContactSuggestion => ({
    email,
    name,
    count,
    lastUsedAt: 1000,
  })
  const dir = (email: string, name: string | null = null): DirectoryPerson => ({ email, name })

  test('empty inputs merge to empty', () => {
    expect(mergeSuggestions([], [])).toEqual([])
  })

  test('local-only passes through untouched, order preserved', () => {
    const l = [local('a@corp.com', 'Ann', 3), local('b@corp.com', 'Bob', 1)]
    expect(mergeSuggestions(l, [])).toEqual(l)
  })

  test('directory-only entries become suggestions with zero usage stats', () => {
    expect(mergeSuggestions([], [dir('c@corp.com', 'Cee')])).toEqual([
      { email: 'c@corp.com', name: 'Cee', count: 0, lastUsedAt: 0 },
    ])
  })

  test('every local row precedes every directory-only row', () => {
    const merged = mergeSuggestions([local('z@corp.com', 'Zed')], [dir('a@corp.com', 'Ann')])
    expect(merged.map((s) => s.email)).toEqual(['z@corp.com', 'a@corp.com'])
  })

  test('dedupe is case-insensitive by email and local wins', () => {
    const merged = mergeSuggestions(
      [local('ann@corp.com', 'Ann History', 5)],
      [dir('Ann@Corp.com', 'Ann Directory')],
    )
    expect(merged).toEqual([local('ann@corp.com', 'Ann History', 5)])
  })

  test('directory emails are lowercased to match the local convention', () => {
    expect(mergeSuggestions([], [dir('Bob@Corp.com', 'Bob')])).toEqual([
      { email: 'bob@corp.com', name: 'Bob', count: 0, lastUsedAt: 0 },
    ])
  })

  test('duplicate directory entries collapse to the first', () => {
    const merged = mergeSuggestions([], [dir('a@corp.com', 'Ann'), dir('A@CORP.com', 'Ann Alias')])
    expect(merged).toEqual([{ email: 'a@corp.com', name: 'Ann', count: 0, lastUsedAt: 0 }])
  })

  test('relative order within each source is preserved', () => {
    const merged = mergeSuggestions(
      [local('l1@x.com'), local('l2@x.com')],
      [dir('d1@x.com'), dir('d2@x.com')],
    )
    expect(merged.map((s) => s.email)).toEqual(['l1@x.com', 'l2@x.com', 'd1@x.com', 'd2@x.com'])
  })
  ```

- [ ] Run `npm test -- tests/merge-suggestions.test.ts` — expect failure: `Cannot find module '../src/renderer/src/lib/mergeSuggestions'`.
- [ ] Create `/home/developer/projects/gmail-native/src/renderer/src/lib/mergeSuggestions.ts`:

  ```ts
  import type { ContactSuggestion, DirectoryPerson } from '../../../shared/types'

  // Merges the two recipient-autocomplete sources for display: local mail
  // history first (ranking untouched — someone the user actually mails always
  // outranks a directory hit), then directory-only results in API order.
  // Dedupe is case-insensitive by email with local winning; directory emails
  // are lowercased to match the local store's convention (and to keep the
  // dropdown's key={email} unique). Output stays bounded by the inputs
  // (8 local + 10 directory), so no extra cap is applied here.
  export function mergeSuggestions(
    local: ContactSuggestion[],
    directory: DirectoryPerson[],
  ): ContactSuggestion[] {
    const seen = new Set(local.map((c) => c.email.toLowerCase()))
    const merged = [...local]
    for (const p of directory) {
      const email = p.email.toLowerCase()
      if (seen.has(email)) continue
      seen.add(email)
      merged.push({ email, name: p.name, count: 0, lastUsedAt: 0 })
    }
    return merged
  }
  ```

- [ ] Run `npm test -- tests/merge-suggestions.test.ts` — expect all 8 green.
- [ ] Run `npm run typecheck` and `npm test` — expect green, 522 tests (514 + 8).
- [ ] Commit:

  ```bash
  git add src/renderer/src/lib/mergeSuggestions.ts tests/merge-suggestions.test.ts
  git commit -m "feat: merge local and directory recipient suggestions"
  ```

---

### Task 5: `RecipientField` wiring — parallel fetch + merge, rendering unchanged

Inside the existing 150 ms debounce (which already enforces the 2-char threshold via `trimmed.length < 2`), fire local suggest and directory search in parallel. Two-phase apply: local rows render as soon as they arrive (never held back by the directory's 3 s worst case); the merged list replaces them when the directory answers. Because the merge only APPENDS below the local rows, the highlight index stays valid and is not reset in phase two. The existing `seqRef` latest-wins guard covers both phases. Dropdown JSX, `insert()`, and keyboard handling are untouched; no new user-facing strings.

**Files:**
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/components/RecipientField.tsx`
- Test: none (component wiring; vitest is node-env pure-function only — verified manually in Task 6)

**Interfaces:**
- Consumes: `api.suggestContacts(accountId, query): Promise<ContactSuggestion[]>` (existing), `api.searchDirectory(accountId, query): Promise<DirectoryPerson[]>` (Task 3), `mergeSuggestions(local, directory): ContactSuggestion[]` (Task 4).
- Produces: no exported interface changes — the component's `accountId`/`value`/`onChange`/`placeholder` contract is preserved exactly.

**Steps:**

- [ ] In `/home/developer/projects/gmail-native/src/renderer/src/components/RecipientField.tsx`, update the imports (lines 2–3):

  ```ts
  import type { ContactSuggestion, DirectoryPerson } from '../../../shared/types'
  import { api } from '../api'
  import { mergeSuggestions } from '../lib/mergeSuggestions'
  ```

- [ ] Replace the debounce body in `runQuery` (lines 54–64, the `debounceRef.current = setTimeout(...)` block) with:

  ```ts
  debounceRef.current = setTimeout(() => {
    // Two-phase, both guarded by seq (latest keystroke wins): local history
    // renders the moment it arrives — never held back by the directory's 3s
    // worst case — then the merged list replaces it when the directory
    // answers. mergeSuggestions only APPENDS below the local rows, so the
    // highlight index stays valid and is deliberately not reset in phase two.
    // The directory promise is caught to [] so no directory/IPC failure can
    // ever suppress local suggestions (main already degrades API errors).
    const localP = api.suggestContacts(accountId, trimmed)
    const directoryP = api.searchDirectory(accountId, trimmed).catch((): DirectoryPerson[] => [])
    void localP
      .then((rows) => {
        if (seq !== seqRef.current) return
        setSuggestions(rows)
        setHighlight(0)
        setOpen(rows.length > 0)
      })
      .catch(() => {})
    void Promise.all([localP, directoryP])
      .then(([rows, directory]) => {
        if (seq !== seqRef.current) return
        const merged = mergeSuggestions(rows, directory)
        setSuggestions(merged)
        setOpen(merged.length > 0)
      })
      .catch(() => {})
  }, 150)
  ```

- [ ] Verify by reading the diff that nothing else in the component changed: `activeToken`, `insert`, `onKeyDown`, and the dropdown JSX (including `key={s.email}`) are byte-identical, and the `trimmed.length < 2` early-return above the debounce still guards the 2-char threshold.
- [ ] Run `npm run typecheck` and `npm test` — expect green, 522 tests (unchanged; wiring only).
- [ ] Commit:

  ```bash
  git add src/renderer/src/components/RecipientField.tsx
  git commit -m "feat: add org directory results to recipient autocomplete"
  ```

---

### Task 6: Manual verification (no code changes)

The spec assigns IPC/fetch/component wiring to manual verification. Run the app with `npm run dev` and walk every degradation path. No commit unless a fix is needed (fixes follow TDD + the commit rules above).

**Files:**
- None (verification only).

**Interfaces:**
- Consumes: the running app; one Workspace account pre-reconnect, the same account post-reconnect, and (if available) a consumer @gmail.com account.
- Produces: a checked-off verification record in this plan.

**Steps:**

- [ ] `npm run typecheck` — green.
- [ ] `npm test` — full suite green: 522 tests (baseline 504 + 18 added by Tasks 1–4; adjust if the baseline moved).
- [ ] `npm run dev`, open the composer.
- [ ] **Before reconnect (token predates directory.readonly):** in To, type 2+ chars of a colleague you HAVE mailed — local suggestions appear exactly as before (same ranking, same rendering). Type 2+ chars of a colleague you have NEVER mailed — no suggestions, no error UI, composing and sending keep working. The main-process console shows exactly ONE `[directory] account N search failed` warn even after several distinct queries.
- [ ] **Reconnect** the account (Settings → account → reconnect; consent screen now lists directory access). After reconnect, type the never-mailed colleague's prefix again — their directory entry appears; for a mixed query, all local-history rows sit ABOVE every directory-only row. Selecting a directory entry inserts `Name <email>, ` and keyboard navigation (arrows/Enter/Tab/Escape) works across the merged list.
- [ ] **Dedupe check:** query someone who is both in your history and the directory — they appear once, with their local-history row (name/position from history, not the directory duplicate).
- [ ] **Cache check:** retype the same query within 60 s — results appear with no new People API request (watch the main-process console/network); after 60 s a fresh request is made.
- [ ] **Consumer account (@gmail.com, no domain directory):** local suggestions only, no error UI, at most one `[directory]` warn for that account.
- [ ] **Offline:** disable networking, type a 2+ char query — local suggestions still appear promptly (phase one), directory results silently absent, still only one warn per account per session.
- [ ] **Sub-threshold:** with 0–1 chars typed the dropdown stays closed and no `contacts:searchDirectory` call is made.
- [ ] Confirm no new user-facing strings were introduced anywhere in the diff (`git diff main --stat` + review); if any slipped in, add en+nl keys per the localizing-ui-strings skill before finishing.
