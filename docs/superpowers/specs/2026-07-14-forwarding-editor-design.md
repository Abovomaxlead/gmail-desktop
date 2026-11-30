# Forwarding editor — design

**Date:** 2026-07-14
**Status:** Approved

## Goal

The Forwarding & POP/IMAP settings tab currently shows auto-forwarding
**read-only** — because writing it needs the restricted `gmail.settings.sharing`
OAuth scope the app doesn't request (`settings-client.ts:79-80`). This design
makes forwarding **editable**: add a forwarding address (with Gmail's
out-of-band verification), then enable/disable auto-forwarding to a verified
address with a disposition choice. IMAP/POP toggles are unchanged.

Scope (agreed): add-address + verify + enable/disable + a disposition picker
offering **all four** Gmail dispositions.

## Constraints / decisions

- **Restricted scope.** Add `https://www.googleapis.com/auth/gmail.settings.sharing`
  to `GMAIL_SCOPES`. Existing accounts keep working read-only until a write
  returns 403; the existing `run()` wrapper turns that into `{ scopeError: true }`,
  which `ForwardingPanel` already renders as a `ReconnectBanner` → re-auth picks
  up the new scope. This is the same mechanism `gmail.settings.basic` already
  uses — no new consent UX. (Production use of a restricted scope may require
  Google app verification; that is an operational step, out of scope for code.)
- **Verification is out-of-band.** `forwardingAddresses.create` sends a
  verification email to the target; the address is unusable until the user
  clicks the link. The UI shows a "pending — verify then Refresh" state and a
  manual refresh; **no polling** (YAGNI).
- **Disposition set:** `leaveInInbox | archive | markRead | trash` (Gmail's full
  set), localized labels.
- Reuse the existing `SettingsResult<T>` / `isScopeError` / optimistic
  toggle-with-revert / `ReconnectBanner` patterns already in `ForwardingPanel`
  and `settings-service`.

## Gmail API (verified against the API guide)

- `GET /settings/forwardingAddresses` → `{ forwardingAddresses: [{ forwardingEmail, verificationStatus }] }`. `verificationStatus` ∈ `"accepted" | "pending"`.
- `POST /settings/forwardingAddresses` body `{ forwardingEmail }` → `{ forwardingEmail, verificationStatus }`; auto-sends the verification email; returns `accepted` immediately for same-domain/pre-verified targets.
- `PUT /settings/autoForwarding` body `{ enabled, emailAddress, disposition }` — requires `emailAddress` to be an **accepted** address; `disposition` ∈ `leaveInInbox | archive | markRead | trash`.
- All three writes require `gmail.settings.sharing`.

## Architecture

### Backend

**`src/main/auth/oauth.ts`** — add `gmail.settings.sharing` to `GMAIL_SCOPES`; update the header comment noting forwarding writes need it.

**`src/main/gmail/api-types.ts`** — add
```ts
export interface GmailForwardingAddress {
  forwardingEmail?: string
  verificationStatus?: string
}
```
(`GmailAutoForwarding` already exists.)

**`src/main/gmail/settings-client.ts`** (`GmailSettingsClient`) — add three methods next to `getAutoForwarding`, and drop the "READ only" comment:
```ts
async listForwardingAddresses(): Promise<GmailForwardingAddress[]> {
  const r = await this.request<{ forwardingAddresses?: GmailForwardingAddress[] }>('GET', '/settings/forwardingAddresses')
  return r.forwardingAddresses ?? []
}
createForwardingAddress(forwardingEmail: string): Promise<GmailForwardingAddress> {
  return this.request('POST', '/settings/forwardingAddresses', { forwardingEmail })
}
updateAutoForwarding(body: GmailAutoForwarding): Promise<GmailAutoForwarding> {
  return this.request('PUT', '/settings/autoForwarding', body)
}
```

**`src/shared/types.ts`** — add
```ts
export type ForwardingDisposition = 'leaveInInbox' | 'archive' | 'markRead' | 'trash'
export interface ForwardingAddress {
  forwardingEmail: string
  verificationStatus: 'accepted' | 'pending'
}
```
(`AutoForwardingStatus` stays; its `disposition?: string` is fine.)

**`src/main/gmail/settings-service.ts`** — three methods via the existing `run()` wrapper (mirroring `getAutoForwarding`), normalizing wire → domain (missing `verificationStatus` → `'pending'`, unknown → `'pending'`; `forwardingEmail` required):
```ts
listForwardingAddresses(accountId: number): Promise<SettingsResult<ForwardingAddress[]>>
createForwardingAddress(accountId: number, email: string): Promise<SettingsResult<ForwardingAddress>>
updateAutoForwarding(
  accountId: number,
  body: { enabled: boolean; emailAddress?: string; disposition?: ForwardingDisposition },
): Promise<SettingsResult<AutoForwardingStatus>>
```

**`src/main/ipc.ts`** — handlers `gmailSettings:listForwardingAddresses`, `gmailSettings:createForwardingAddress`, `gmailSettings:updateAutoForwarding`, mirroring `gmailSettings:getAutoForwarding` (~ipc.ts:641).

**`src/renderer/src/api.ts`** — matching wrappers returning `SettingsResult<…>`.

### Pure helpers (node-testable) — `src/renderer/src/lib/forwarding.ts` (new)

- `DISPOSITIONS: ForwardingDisposition[]` and `dispositionLabelKey(d): string` (i18n key per disposition).
- `canEnableForwarding(addresses: ForwardingAddress[], selectedEmail: string | null): boolean` — true iff `selectedEmail` names an `accepted` address. Drives the enable toggle's disabled state and the client-side guard against enabling on an unverified/absent address (the API would 400).
- `verifiedAddresses(addresses): ForwardingAddress[]` — the `accepted` subset (feeds the "forward to" selector).

### Frontend — rewrite `src/renderer/src/components/settings/ForwardingPanel.tsx`

Replace the read-only forwarding card (keep the IMAP/POP section verbatim). On load, fetch `getAutoForwarding` + `listForwardingAddresses` (alongside imap/pop). State: `forwarding: AutoForwardingStatus`, `addresses: ForwardingAddress[]`, the add-input value, and the selected "forward to" email.

- **Address list:** one row per address with a status pill — verified (`accepted`) or "pending verification" (`pending`).
- **Add address:** an email input + button → `api.createForwardingAddress`. On result `pending`, append the row and show *"Verification email sent to {email} — click the link, then Refresh."* On `accepted`, it's immediately selectable. Scope error → `ReconnectBanner`.
- **Auto-forward control:** an enable toggle (disabled when `!canEnableForwarding`), a "forward to" `<select>` over `verifiedAddresses`, and a disposition `<select>` over `DISPOSITIONS`. Any change calls `api.updateAutoForwarding({ enabled, emailAddress, disposition })` with the existing optimistic-set + revert-on-fail + scope-error→banner pattern. Disabling sends `{ enabled: false }`.
- **Refresh:** the existing `reloadKey` bump re-fetches (reused for "I verified, re-check").

### Error handling / edge cases

- **Scope error** on any write → `ReconnectBanner` (existing) → reconnect re-auths with the new scope → refetch.
- **Enable with no verified address:** the toggle is disabled and `canEnableForwarding` blocks the call — no 400 round-trip.
- **create returns `pending`:** the address is listed but not selectable for enabling until a later Refresh shows `accepted`.
- **Non-scope load/write failure** (network/5xx): existing inline error strip + retry.

## Testing

- **`tests/settings-client.test.ts`** (extend): the three new methods issue the right request (method, path, body) — mirror the existing client request-shape tests.
- **`tests/forwarding.test.ts`** (new, node): `canEnableForwarding` (accepted vs pending vs absent selection), `verifiedAddresses` filter, `DISPOSITIONS`/`dispositionLabelKey` completeness (every disposition has an i18n key present in en.ts).
- **settings-service** scope-error wrapping for the new methods, if the existing service test covers siblings (follow that file's pattern; otherwise the client + pure tests plus typecheck suffice).
- `ForwardingPanel` itself is verified by `npm run typecheck` + the full suite (React glue, no jsdom — repo precedent).
- New i18n strings in **en.ts + nl.ts** (nl parity type-enforced): add-address label + placeholder, pending/verified pills, "verification sent" line, enable label, "forward to" label, the four disposition labels, and the "need a verified address" hint.

## Out of scope

- Deleting forwarding addresses (`forwardingAddresses.delete`) — add later if wanted.
- send-as / delegation writes (also under `gmail.settings.sharing`) — unrelated.
- Auto-polling for verification status — manual Refresh only.
