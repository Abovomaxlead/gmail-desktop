# Forwarding Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Gmail auto-forwarding editable — add a forwarding address (with Gmail's out-of-band verification), then enable/disable auto-forwarding to a verified address with a disposition choice — by adding the restricted `gmail.settings.sharing` OAuth scope and the write endpoints, and rewriting the read-only `ForwardingPanel` into an editor.

**Architecture:** Three new write methods on the existing `GmailSettingsClient`, wrapped by `SettingsService.run()` into the existing `SettingsResult<T>` (scope-error → `{scopeError:true}`) shape, exposed over IPC + `api`, and consumed by a rewritten `ForwardingPanel` that reuses the existing optimistic-toggle-with-revert + `ReconnectBanner` patterns. Pure display/guard logic lives in a new node-tested `lib/forwarding.ts`. IMAP/POP toggles are untouched.

**Tech Stack:** Electron + React + TypeScript; vitest (node env, pure/request-shape tests only — no jsdom); i18n `en.ts`/`nl.ts` (nl parity type-enforced).

## Global Constraints

- Spec: `docs/superpowers/specs/2026-07-14-forwarding-editor-design.md`.
- **Restricted scope:** add `https://www.googleapis.com/auth/gmail.settings.sharing` to `GMAIL_SCOPES`. Existing accounts keep working read-only until a write 403s → the existing `run()` wrapper yields `{scopeError:true}` → `ForwardingPanel` shows `ReconnectBanner` → re-auth grants the scope. Reuse this; invent no new consent UX.
- **Verification is out-of-band:** `createForwardingAddress` sends a verification email; the address is `pending` until the user clicks the link. UI shows a "verify then Refresh" state — **no polling**.
- **Dispositions:** exactly `leaveInInbox | archive | markRead | trash`.
- Reuse existing patterns: `SettingsResult<T>`, `isScopeError` (`src/shared/scope.ts`), `run()` (`settings-service.ts:87`), `ReconnectBanner`, `ActiveAccountHeader`, the optimistic `toggle()` in `ForwardingPanel`.
- TDD for every pure surface (helpers, client request shapes). React/glue (the panel, IPC handler bodies) verified by `npm run typecheck` + full suite.
- All user-facing strings via i18n in BOTH `en.ts` and `nl.ts` at the same position (informal "je"; nl parity type-enforced).
- Commit style: type-only Conventional Commits, imperative, <72 chars, NO `Co-authored-by` trailer.
- `npm run typecheck` and `npm test` pass at every commit. (`npm test` pretest rebuilds better-sqlite3 for the node ABI — expected; if a bare `npx vitest` shows mass `NODE_MODULE_VERSION` errors, run `npm rebuild better-sqlite3` first. The suite currently has exactly 1 intentional skip: `tests/connection-pill.test.ts`.)

## File Structure

- `src/main/auth/oauth.ts` — add the scope.
- `src/main/gmail/api-types.ts` — `GmailForwardingAddress`.
- `src/main/gmail/settings-client.ts` — 3 write methods.
- `src/shared/types.ts` — `ForwardingDisposition`, `ForwardingAddress`.
- `src/renderer/src/lib/forwarding.ts` — **new**: pure display/guard helpers + verification-status normalizer.
- `src/main/gmail/settings-service.ts` — 3 service methods (uses the normalizer).
- `src/main/ipc.ts` + `src/renderer/src/api.ts` — 3 channels/wrappers.
- `src/renderer/src/components/settings/ForwardingPanel.tsx` — rewrite to the editor.
- `src/renderer/src/i18n/en.ts`, `nl.ts` — new strings.
- Tests: `tests/forwarding.test.ts` (new), `tests/settings-client.test.ts` (extend).

---

### Task 1: Shared types + pure helpers (`lib/forwarding.ts`) + disposition i18n

The pure, node-testable core: the disposition list + i18n key mapping, the verified-address filter, the enable guard, and the wire→domain verification-status normalizer (used by the service in Task 3). Also the shared types everything else imports.

**Files:**
- Modify: `src/shared/types.ts`
- Create: `src/renderer/src/lib/forwarding.ts`
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (disposition labels only)
- Test: Create `tests/forwarding.test.ts`

**Interfaces:**
- Produces (shared/types.ts): `export type ForwardingDisposition = 'leaveInInbox' | 'archive' | 'markRead' | 'trash'`; `export interface ForwardingAddress { forwardingEmail: string; verificationStatus: 'accepted' | 'pending' }`
- Produces (lib/forwarding.ts): `DISPOSITIONS: ForwardingDisposition[]`, `dispositionLabelKey(d: ForwardingDisposition): string`, `verifiedAddresses(addresses: ForwardingAddress[]): ForwardingAddress[]`, `canEnableForwarding(addresses: ForwardingAddress[], selectedEmail: string | null): boolean`, `normalizeVerificationStatus(s: string | undefined): 'accepted' | 'pending'`

**Steps:**

- [ ] **Step 1: Add shared types.** In `src/shared/types.ts`, near `AutoForwardingStatus`:

```ts
export type ForwardingDisposition = 'leaveInInbox' | 'archive' | 'markRead' | 'trash'

export interface ForwardingAddress {
  forwardingEmail: string
  verificationStatus: 'accepted' | 'pending'
}
```

- [ ] **Step 2: Write the failing test** `tests/forwarding.test.ts`:

```ts
import { expect, test } from 'vitest'
import { en } from '../src/renderer/src/i18n/en'
import {
  canEnableForwarding,
  DISPOSITIONS,
  dispositionLabelKey,
  normalizeVerificationStatus,
  verifiedAddresses,
} from '../src/renderer/src/lib/forwarding'
import type { ForwardingAddress } from '../src/shared/types'

const accepted: ForwardingAddress = { forwardingEmail: 'a@x.com', verificationStatus: 'accepted' }
const pending: ForwardingAddress = { forwardingEmail: 'b@x.com', verificationStatus: 'pending' }

test('DISPOSITIONS is Gmail’s full set and every one has an i18n key that exists in en', () => {
  expect(DISPOSITIONS).toEqual(['leaveInInbox', 'archive', 'markRead', 'trash'])
  for (const d of DISPOSITIONS) {
    const key = dispositionLabelKey(d)
    expect(key in en).toBe(true)
  }
})

test('verifiedAddresses keeps only accepted addresses', () => {
  expect(verifiedAddresses([accepted, pending])).toEqual([accepted])
  expect(verifiedAddresses([])).toEqual([])
})

test('canEnableForwarding requires the selected email to name an accepted address', () => {
  expect(canEnableForwarding([accepted, pending], 'a@x.com')).toBe(true)
  expect(canEnableForwarding([accepted, pending], 'b@x.com')).toBe(false) // pending
  expect(canEnableForwarding([accepted, pending], 'c@x.com')).toBe(false) // unknown
  expect(canEnableForwarding([accepted, pending], null)).toBe(false)
  expect(canEnableForwarding([], 'a@x.com')).toBe(false)
})

test('normalizeVerificationStatus maps accepted through and everything else to pending', () => {
  expect(normalizeVerificationStatus('accepted')).toBe('accepted')
  expect(normalizeVerificationStatus('pending')).toBe('pending')
  expect(normalizeVerificationStatus(undefined)).toBe('pending')
  expect(normalizeVerificationStatus('weird')).toBe('pending')
})
```

- [ ] **Step 3: Run it — confirm RED.**

Run: `npx vitest run tests/forwarding.test.ts`
Expected: FAIL — `Failed to load .../lib/forwarding` (module missing).

- [ ] **Step 4: Create `src/renderer/src/lib/forwarding.ts`:**

```ts
// Pure display/guard helpers for the Forwarding editor. No DOM, no i18n table
// import — dispositionLabelKey returns the key; the panel resolves it via t().
import type { ForwardingAddress, ForwardingDisposition } from '../../../shared/types'

export const DISPOSITIONS: ForwardingDisposition[] = ['leaveInInbox', 'archive', 'markRead', 'trash']

export function dispositionLabelKey(d: ForwardingDisposition): string {
  return `forwarding.disposition.${d}`
}

export function verifiedAddresses(addresses: ForwardingAddress[]): ForwardingAddress[] {
  return addresses.filter((a) => a.verificationStatus === 'accepted')
}

/** Auto-forwarding can only be enabled to an accepted (verified) address. */
export function canEnableForwarding(addresses: ForwardingAddress[], selectedEmail: string | null): boolean {
  if (!selectedEmail) return false
  return addresses.some((a) => a.forwardingEmail === selectedEmail && a.verificationStatus === 'accepted')
}

/** Gmail returns 'accepted' | 'pending'; treat anything unexpected as pending
 *  (never wrongly claim an address is usable). */
export function normalizeVerificationStatus(s: string | undefined): 'accepted' | 'pending' {
  return s === 'accepted' ? 'accepted' : 'pending'
}
```

- [ ] **Step 5: Add disposition i18n.** In `src/renderer/src/i18n/en.ts`, in the forwarding section (search `'forwarding.`):

```ts
  'forwarding.disposition.leaveInInbox': 'Keep Gmail’s copy in the Inbox',
  'forwarding.disposition.archive': 'Archive Gmail’s copy',
  'forwarding.disposition.markRead': 'Mark Gmail’s copy as read',
  'forwarding.disposition.trash': 'Delete Gmail’s copy',
```

`src/renderer/src/i18n/nl.ts`, same position:

```ts
  'forwarding.disposition.leaveInInbox': 'Kopie van Gmail in Postvak IN houden',
  'forwarding.disposition.archive': 'Kopie van Gmail archiveren',
  'forwarding.disposition.markRead': 'Kopie van Gmail als gelezen markeren',
  'forwarding.disposition.trash': 'Kopie van Gmail verwijderen',
```

- [ ] **Step 6: Run — confirm GREEN.**

Run: `npx vitest run tests/forwarding.test.ts`
Expected: PASS.

- [ ] **Step 7: Full suite + typecheck, then commit.**

```bash
npm run typecheck && npm test
git add src/shared/types.ts src/renderer/src/lib/forwarding.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/forwarding.test.ts
git commit -m "feat: add forwarding disposition helpers and types"
```

---

### Task 2: OAuth scope + Gmail client write methods

Add the restricted scope and the three `GmailSettingsClient` write methods, tested for request shape.

**Files:**
- Modify: `src/main/auth/oauth.ts`
- Modify: `src/main/gmail/api-types.ts`
- Modify: `src/main/gmail/settings-client.ts`
- Test: `tests/settings-client.test.ts` (extend)

**Interfaces:**
- Produces (api-types.ts): `export interface GmailForwardingAddress { forwardingEmail?: string; verificationStatus?: string }`
- Produces (settings-client.ts): `listForwardingAddresses(): Promise<GmailForwardingAddress[]>`, `createForwardingAddress(forwardingEmail: string): Promise<GmailForwardingAddress>`, `updateAutoForwarding(body: GmailAutoForwarding): Promise<GmailAutoForwarding>`

**Steps:**

- [ ] **Step 1: Add the scope.** In `src/main/auth/oauth.ts`, add to the `GMAIL_SCOPES` array (after `gmail.settings.basic`):

```ts
  'https://www.googleapis.com/auth/gmail.settings.sharing',
```

Update the header comment to note this scope drives forwarding/auto-forwarding writes.

- [ ] **Step 2: Add the wire type.** In `src/main/gmail/api-types.ts`, near `GmailAutoForwarding`:

```ts
export interface GmailForwardingAddress {
  forwardingEmail?: string
  verificationStatus?: string
}
```

- [ ] **Step 3: Write the failing client test.** In `tests/settings-client.test.ts`, follow the existing request-shape pattern (find how it stubs `request`/`fetch` — mirror a sibling test such as the vacation/imap ones). Add tests asserting:
  - `listForwardingAddresses()` issues `GET /settings/forwardingAddresses` and returns `r.forwardingAddresses ?? []`.
  - `createForwardingAddress('x@y.z')` issues `POST /settings/forwardingAddresses` with body `{ forwardingEmail: 'x@y.z' }`.
  - `updateAutoForwarding({ enabled: true, emailAddress: 'x@y.z', disposition: 'archive' })` issues `PUT /settings/autoForwarding` with that body.

Use the exact stubbing helper the existing tests use (do not invent a new one). Run: `npx vitest run tests/settings-client.test.ts` → expect RED (methods undefined).

- [ ] **Step 4: Implement in `src/main/gmail/settings-client.ts`.** Add the `GmailForwardingAddress` import, and replace the `getAutoForwarding` block's "READ only" comment + add the methods:

```ts
  async listForwardingAddresses(): Promise<GmailForwardingAddress[]> {
    const r = await this.request<{ forwardingAddresses?: GmailForwardingAddress[] }>('GET', '/settings/forwardingAddresses')
    return r.forwardingAddresses ?? []
  }

  createForwardingAddress(forwardingEmail: string): Promise<GmailForwardingAddress> {
    return this.request('POST', '/settings/forwardingAddresses', { forwardingEmail })
  }

  // Auto-forwarding write (needs gmail.settings.sharing). getAutoForwarding
  // (read) works with gmail.settings.basic.
  updateAutoForwarding(body: GmailAutoForwarding): Promise<GmailAutoForwarding> {
    return this.request('PUT', '/settings/autoForwarding', body)
  }
```

- [ ] **Step 5: Run the client test — GREEN.** `npx vitest run tests/settings-client.test.ts`

- [ ] **Step 6: Full suite + typecheck, then commit.**

```bash
npm run typecheck && npm test
git add src/main/auth/oauth.ts src/main/gmail/api-types.ts src/main/gmail/settings-client.ts tests/settings-client.test.ts
git commit -m "feat: add gmail forwarding write scope and client methods"
```

---

### Task 3: Service methods + IPC + api wrappers

Wrap the client methods in `SettingsResult` via `run()`, expose over IPC, and add the renderer `api` wrappers. Verified by typecheck + full suite (the wire→domain normalization is already unit-tested via `normalizeVerificationStatus` from Task 1).

**Files:**
- Modify: `src/main/gmail/settings-service.ts`
- Modify: `src/main/ipc.ts`
- Modify: `src/renderer/src/api.ts`

**Interfaces:**
- Consumes: `run()` (`settings-service.ts:87`), `SettingsResult<T>`, `normalizeVerificationStatus` (Task 1), `ForwardingAddress`/`ForwardingDisposition`/`AutoForwardingStatus` (shared/types), the `gmailSettings:getAutoForwarding` IPC/api shape (`ipc.ts:641`).
- Produces:
  - Service: `listForwardingAddresses(accountId): Promise<SettingsResult<ForwardingAddress[]>>`, `createForwardingAddress(accountId, email): Promise<SettingsResult<ForwardingAddress>>`, `updateAutoForwarding(accountId, body): Promise<SettingsResult<AutoForwardingStatus>>`
  - IPC: `gmailSettings:listForwardingAddresses`, `gmailSettings:createForwardingAddress`, `gmailSettings:updateAutoForwarding`
  - api: `listForwardingAddresses`, `createForwardingAddress`, `updateAutoForwarding`

**Steps:**

- [ ] **Step 1: Service methods.** In `src/main/gmail/settings-service.ts`, add the imports (`ForwardingAddress`, `ForwardingDisposition` from shared/types; `normalizeVerificationStatus` from `../../renderer/src/lib/forwarding` — verify this cross-import is allowed by tsconfig; if main/ may not import renderer/, instead inline the same one-liner `s === 'accepted' ? 'accepted' : 'pending'` here and keep the tested copy in lib/forwarding.ts). Add after `getAutoForwarding`:

```ts
  listForwardingAddresses(accountId: number): Promise<SettingsResult<ForwardingAddress[]>> {
    return this.run(accountId, async (c) => {
      const rows = await c.listForwardingAddresses()
      return rows
        .filter((r): r is { forwardingEmail: string; verificationStatus?: string } => !!r.forwardingEmail)
        .map((r) => ({
          forwardingEmail: r.forwardingEmail,
          verificationStatus: r.verificationStatus === 'accepted' ? ('accepted' as const) : ('pending' as const),
        }))
    })
  }

  createForwardingAddress(accountId: number, email: string): Promise<SettingsResult<ForwardingAddress>> {
    return this.run(accountId, async (c) => {
      const r = await c.createForwardingAddress(email)
      return {
        forwardingEmail: r.forwardingEmail ?? email,
        verificationStatus: r.verificationStatus === 'accepted' ? ('accepted' as const) : ('pending' as const),
      }
    })
  }

  updateAutoForwarding(
    accountId: number,
    body: { enabled: boolean; emailAddress?: string; disposition?: ForwardingDisposition },
  ): Promise<SettingsResult<AutoForwardingStatus>> {
    return this.run(accountId, async (c) => {
      const r = await c.updateAutoForwarding(body)
      const out: AutoForwardingStatus = { enabled: r.enabled ?? false }
      if (r.emailAddress !== undefined) out.emailAddress = r.emailAddress
      if (r.disposition !== undefined) out.disposition = r.disposition
      return out
    })
  }
```

(Decision: the mapping is inlined rather than importing `normalizeVerificationStatus` across the main/renderer boundary — the pure copy stays tested in `lib/forwarding.ts` and drives the identical renderer-side normalization. If the codebase already has main→renderer/lib imports, use the shared helper instead.)

- [ ] **Step 2: IPC handlers.** In `src/main/ipc.ts`, after the `gmailSettings:getAutoForwarding` handler (~line 641):

```ts
  ipcMain.handle('gmailSettings:listForwardingAddresses', (_e, accountId: number) =>
    settings.listForwardingAddresses(accountId),
  )
  ipcMain.handle('gmailSettings:createForwardingAddress', (_e, accountId: number, email: string) =>
    settings.createForwardingAddress(accountId, email),
  )
  ipcMain.handle(
    'gmailSettings:updateAutoForwarding',
    (_e, accountId: number, body: { enabled: boolean; emailAddress?: string; disposition?: string }) =>
      settings.updateAutoForwarding(accountId, body as { enabled: boolean; emailAddress?: string; disposition?: import('../shared/types').ForwardingDisposition }),
  )
```

(Match the local variable name the file uses for the settings service — grep `getAutoForwarding` in ipc.ts to see whether it's `settings.` or another identifier, and mirror it.)

- [ ] **Step 3: api wrappers.** In `src/renderer/src/api.ts`, near `getAutoForwarding`, add (types imported from `../../shared/types`):

```ts
  listForwardingAddresses: (accountId: number) =>
    invoke<ForwardingAddress[] | { scopeError: true }>('gmailSettings:listForwardingAddresses', accountId),
  createForwardingAddress: (accountId: number, email: string) =>
    invoke<ForwardingAddress | { scopeError: true }>('gmailSettings:createForwardingAddress', accountId, email),
  updateAutoForwarding: (accountId: number, body: { enabled: boolean; emailAddress?: string; disposition?: ForwardingDisposition }) =>
    invoke<AutoForwardingStatus | { scopeError: true }>('gmailSettings:updateAutoForwarding', accountId, body),
```

(Match the existing `getAutoForwarding` wrapper's return-type convention — it already uses the `T | { scopeError: true }` shape; mirror exactly.)

- [ ] **Step 4: Typecheck + full suite, then commit.**

```bash
npm run typecheck && npm test
git add src/main/gmail/settings-service.ts src/main/ipc.ts src/renderer/src/api.ts
git commit -m "feat: expose forwarding writes over ipc"
```

---

### Task 4: Forwarding editor UI (`ForwardingPanel` rewrite) + remaining i18n

Rewrite the read-only forwarding card into the editor. IMAP/POP sections stay verbatim. Verified by typecheck + full suite (React glue; the panel's pure inputs are covered by Task 1's helpers).

**Files:**
- Modify: `src/renderer/src/components/settings/ForwardingPanel.tsx`
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` (panel strings)

**Interfaces:**
- Consumes: `api.getAutoForwarding`, `api.listForwardingAddresses`, `api.createForwardingAddress`, `api.updateAutoForwarding`, `api.getImap/getPop/setImap/setPop`; `isScopeError`; `DISPOSITIONS`, `dispositionLabelKey`, `verifiedAddresses`, `canEnableForwarding` (Task 1); `ReconnectBanner`, `ActiveAccountHeader`; `AutoForwardingStatus`, `ForwardingAddress`, `ForwardingDisposition`.
- Produces: the editor UI. New i18n keys: `forwarding.addressesHeading`, `forwarding.add`, `forwarding.addPlaceholder`, `forwarding.pending`, `forwarding.verified`, `forwarding.verificationSent`, `forwarding.enable`, `forwarding.forwardTo`, `forwarding.dispositionLabel`, `forwarding.needVerified`, `forwarding.addFailed`.

**Steps:**

- [ ] **Step 1: Add the panel i18n keys.** `en.ts` (forwarding section):

```ts
  'forwarding.addressesHeading': 'Forwarding addresses',
  'forwarding.add': 'Add address',
  'forwarding.addPlaceholder': 'forward-to@example.com',
  'forwarding.pending': 'Pending verification',
  'forwarding.verified': 'Verified',
  'forwarding.verificationSent': 'Verification email sent to {email}. Click the link in it, then Refresh.',
  'forwarding.enable': 'Forward incoming mail',
  'forwarding.forwardTo': 'Forward to',
  'forwarding.dispositionLabel': 'Keep Gmail’s copy',
  'forwarding.needVerified': 'Add and verify a forwarding address first.',
  'forwarding.addFailed': 'Couldn’t add that address.',
```

`nl.ts`, same position:

```ts
  'forwarding.addressesHeading': 'Doorstuuradressen',
  'forwarding.add': 'Adres toevoegen',
  'forwarding.addPlaceholder': 'doorsturen-naar@voorbeeld.nl',
  'forwarding.pending': 'Verificatie in behandeling',
  'forwarding.verified': 'Geverifieerd',
  'forwarding.verificationSent': 'Verificatie-e-mail verzonden naar {email}. Klik op de link erin en klik daarna op Vernieuwen.',
  'forwarding.enable': 'Inkomende e-mail doorsturen',
  'forwarding.forwardTo': 'Doorsturen naar',
  'forwarding.dispositionLabel': 'Kopie van Gmail',
  'forwarding.needVerified': 'Voeg eerst een doorstuuradres toe en verifieer het.',
  'forwarding.addFailed': 'Kan dat adres niet toevoegen.',
```

- [ ] **Step 2: Rewrite `ForwardingPanel.tsx`.** Replace the read-only forwarding card (the block between `{t('forwarding.heading')}`/scopeError/loadError and the IMAP section) with the editor below. Keep the `Toggle` component, `ActiveAccountHeader`, `ReconnectBanner`, the scope/load-error strips, and the IMAP/POP sections exactly as they are; extend the load `Promise.all` to also fetch forwarding addresses; add the new state and handlers.

  Load effect — add addresses to the fetch:

```tsx
  const [addresses, setAddresses] = useState<ForwardingAddress[]>([])
  const [newAddr, setNewAddr] = useState('')
  const [selectedFwd, setSelectedFwd] = useState<string | null>(null)
  const [addPending, setAddPending] = useState(false)
```

  In the existing load `useEffect`, replace the `Promise.all([...])` with one that also calls `api.listForwardingAddresses(accountId)`, and in the `.then`, after setting forwarding/imap/pop, set addresses + seed the selection:

```tsx
      .then(([fwd, imap, pop, addrs]) => {
        if (!live) return
        if (isScopeError(fwd) || isScopeError(imap) || isScopeError(pop) || isScopeError(addrs)) {
          setScopeError(true)
          return
        }
        setForwarding(fwd)
        setImapOn(imap)
        setPopOn(pop)
        setAddresses(addrs)
        // Seed the "forward to" selection: current forwarding target, else the
        // first verified address.
        const verified = verifiedAddresses(addrs)
        setSelectedFwd(fwd.emailAddress ?? verified[0]?.forwardingEmail ?? null)
      })
```

  Handlers:

```tsx
  const addAddress = () => {
    const email = newAddr.trim()
    if (!email) return
    setAddPending(true)
    void api
      .createForwardingAddress(accountId, email)
      .then((res) => {
        setAddPending(false)
        if (isScopeError(res)) {
          setScopeError(true)
          return
        }
        setNewAddr('')
        setAddresses((prev) => [...prev.filter((a) => a.forwardingEmail !== res.forwardingEmail), res])
        if (res.verificationStatus === 'accepted') setSelectedFwd(res.forwardingEmail)
      })
      .catch(() => {
        setAddPending(false)
        setLoadError(true)
      })
  }

  // Writes the full auto-forwarding state (enabled + target + disposition) and
  // reverts the toggle on failure, surfacing the reconnect strip on scope error.
  const writeForwarding = (next: { enabled: boolean; emailAddress?: string; disposition?: ForwardingDisposition }) => {
    const prev = forwarding
    setForwarding({ enabled: next.enabled, emailAddress: next.emailAddress, disposition: next.disposition })
    void api
      .updateAutoForwarding(accountId, next)
      .then((res) => {
        if (isScopeError(res)) {
          setForwarding(prev)
          setScopeError(true)
        } else {
          setForwarding(res)
        }
      })
      .catch(() => setForwarding(prev))
  }

  const currentDisposition = (forwarding?.disposition as ForwardingDisposition | undefined) ?? 'leaveInInbox'
  const enabled = forwarding?.enabled ?? false
  const canEnable = canEnableForwarding(addresses, selectedFwd)
```

  Editor JSX (replaces the read-only card):

```tsx
      {/* Forwarding addresses */}
      <div style={{ padding: '16px 0', borderTop: '1px solid var(--hairline)' }}>
        <div style={{ fontSize: 13, color: 'var(--text-2)', marginBottom: 8 }}>{t('forwarding.addressesHeading')}</div>
        {addresses.map((a) => (
          <div key={a.forwardingEmail} style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '4px 0', fontSize: 14, color: 'var(--text-1)' }}>
            <span style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis' }}>{a.forwardingEmail}</span>
            <span style={{ fontSize: 12, color: a.verificationStatus === 'accepted' ? '#1e8e3e' : '#b06000' }}>
              {a.verificationStatus === 'accepted' ? t('forwarding.verified') : t('forwarding.pending')}
            </span>
          </div>
        ))}
        {addresses.some((a) => a.verificationStatus === 'pending') && (
          <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 6 }}>
            {t('forwarding.verificationSent', { email: addresses.find((a) => a.verificationStatus === 'pending')!.forwardingEmail })}
          </div>
        )}
        <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
          <input
            type="email"
            value={newAddr}
            onChange={(e) => setNewAddr(e.target.value)}
            placeholder={t('forwarding.addPlaceholder')}
            aria-label={t('forwarding.add')}
            style={{ flex: 1, border: '1px solid var(--hairline-strong)', borderRadius: 8, padding: '6px 10px', fontSize: 14, background: 'var(--surface)', color: 'var(--text-1)' }}
          />
          <button
            type="button"
            onClick={addAddress}
            disabled={addPending || !newAddr.trim()}
            style={{ border: '1px solid var(--hairline-strong)', background: 'var(--surface)', borderRadius: 18, padding: '6px 16px', fontSize: 14, cursor: 'pointer', color: 'var(--accent)', opacity: addPending || !newAddr.trim() ? 0.6 : 1 }}
          >
            {t('forwarding.add')}
          </button>
        </div>
      </div>

      {/* Auto-forward enable + target + disposition */}
      <div style={{ padding: '16px 0', borderTop: '1px solid var(--hairline)', display: 'flex', flexDirection: 'column', gap: 12 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 24 }}>
          <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{t('forwarding.enable')}</div>
          <Toggle
            on={enabled}
            disabled={!enabled && !canEnable}
            onToggle={() =>
              writeForwarding(
                enabled
                  ? { enabled: false }
                  : { enabled: true, emailAddress: selectedFwd ?? undefined, disposition: currentDisposition },
              )
            }
            label={t('forwarding.enable')}
          />
        </div>
        {!canEnable && !enabled && <div style={{ fontSize: 13, color: 'var(--text-2)' }}>{t('forwarding.needVerified')}</div>}
        <label style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 24, fontSize: 14, color: 'var(--text-1)' }}>
          {t('forwarding.forwardTo')}
          <select
            value={selectedFwd ?? ''}
            onChange={(e) => {
              const email = e.target.value || null
              setSelectedFwd(email)
              if (enabled && email) writeForwarding({ enabled: true, emailAddress: email, disposition: currentDisposition })
            }}
            style={{ border: '1px solid var(--hairline-strong)', borderRadius: 8, padding: '6px 10px', fontSize: 14, background: 'var(--surface)', color: 'var(--text-1)' }}
          >
            {verifiedAddresses(addresses).map((a) => (
              <option key={a.forwardingEmail} value={a.forwardingEmail}>{a.forwardingEmail}</option>
            ))}
          </select>
        </label>
        <label style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 24, fontSize: 14, color: 'var(--text-1)' }}>
          {t('forwarding.dispositionLabel')}
          <select
            value={currentDisposition}
            onChange={(e) => {
              const disposition = e.target.value as ForwardingDisposition
              if (enabled) writeForwarding({ enabled: true, emailAddress: selectedFwd ?? undefined, disposition })
              else setForwarding({ enabled: false, disposition })
            }}
            style={{ border: '1px solid var(--hairline-strong)', borderRadius: 8, padding: '6px 10px', fontSize: 14, background: 'var(--surface)', color: 'var(--text-1)' }}
          >
            {DISPOSITIONS.map((d) => (
              <option key={d} value={d}>{t(dispositionLabelKey(d))}</option>
            ))}
          </select>
        </label>
      </div>
```

  Update imports at the top of the file: add `verifiedAddresses`, `canEnableForwarding`, `DISPOSITIONS`, `dispositionLabelKey` from `../../lib/forwarding`; add `ForwardingAddress`, `ForwardingDisposition` to the `../../../../shared/types` import; drop the now-unused `forwardingLabel` helper and the `forwarding.readOnly`/`forwarding.to`/`forwarding.off` usages **only if** they become unused (grep first — leave keys that other code still uses; remove truly-orphaned keys from en+nl to keep parity).

- [ ] **Step 3: Typecheck + full suite.**

Run: `npm run typecheck && npm test`
Expected: green (1 intentional skip).

- [ ] **Step 4: Commit.**

```bash
git add src/renderer/src/components/settings/ForwardingPanel.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: make the forwarding tab an editor"
```

---

## Final verification (after Task 4)

- [ ] `npm run typecheck` clean; `npm test` green (1 intentional skip).
- [ ] Spec cross-check: scope added ✓; client create/list/updateAutoForwarding ✓; service `SettingsResult` wrapping ✓; IPC + api ✓; pure helpers + tests ✓; panel editor with add-address (pending/accepted), verified-only "forward to", all-four disposition picker, enable guard ✓; scope-error → ReconnectBanner reused ✓; no polling ✓; i18n en+nl parity ✓.
- [ ] Manual smoke (deferred to the user, WSL2): open Forwarding tab on an account that hasn't granted the new scope → editing triggers the reconnect banner → reconnect → add an address → receive Gmail's verification email → verify → Refresh shows "Verified" → enable + pick disposition → confirm in Gmail web that auto-forwarding is set.

## Notes / deliberate decisions

- **Scope re-consent rides the existing `ReconnectBanner` path** — no new consent flow. Production may require Google verification for the restricted scope (operational, not code).
- **Verification-status normalization is inlined in the service** to avoid a main→renderer import; the tested pure copy (`normalizeVerificationStatus`) drives the renderer side and documents the rule. If the repo already permits main→renderer/lib imports, use the shared helper in both places.
- **No address deletion / no auto-polling** — explicitly out of scope; manual Refresh only.
- **`disposition` stays `string` on `AutoForwardingStatus`** (unchanged) but the editor reads/writes the `ForwardingDisposition` union; an unknown server value falls back to `leaveInInbox` in the picker.
