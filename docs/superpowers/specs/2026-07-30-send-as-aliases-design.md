# Send-as aliases — design

Tier 1 #1 of [`docs/GMAIL-PARITY.md`](../../GMAIL-PARITY.md).

## Problem

`ComposePayload.from` is hardwired to the signed-in account address
(`App.tsx` passes `selectedAccount.email`, `Composer.tsx:230` copies it into the
payload). Gmail lets you send as any **verified** send-as alias, and picks the
alias automatically when replying to mail that arrived at one. For Workspace
users who send as `info@`, `sales@` or a second domain, the app is unusable for
those addresses today.

## Correction to the parity register

While reading the API surface for this feature: **per-alias signature *editing*
is not possible** with our OAuth client. Google's `users.settings.sendAs.patch`
documentation states addresses other than the account's primary address can only
be updated by service-account clients with domain-wide authority — which is why
`settings-client.ts` already names its method `updatePrimarySignature`.

Reading each alias's signature *does* work (`sendAs.list` returns `signature`
per alias). So this feature delivers **per-alias signatures on compose**
(read-only, from the server), while the General tab keeps editing the primary
alias only and now says so. `docs/GMAIL-PARITY.md` is corrected: "Multiple
signatures" is ✅ for *use*, ⛔ for *editing non-primary aliases*.

## Approach

Three options were considered:

1. **Cache the alias list, picker in the composer** (chosen). The alias list is
   fetched with the existing `gmail.settings.basic` scope, cached per account in
   the settings key/value table next to the existing signature cache, and read
   from cache by the composer so it works offline and opens instantly.
2. Fetch aliases live whenever the composer opens. Rejected: an API round-trip
   on the hot path, and it breaks offline compose, which the app supports today.
3. Let the user type any From address. Rejected: Gmail rejects sends from
   unverified addresses, so this trades a clear UI constraint for an opaque
   API failure after the fact.

## Components

**`shared/sendAs.ts` (new, pure).** The `SendAsAlias` type
(`email`, `displayName`, `isPrimary`, `isDefault`, `verified`, `signature`) plus
three pure functions:

- `sendableAliases(list)` — the verified aliases, primary first, then alphabetical.
- `defaultAlias(list, accountEmail)` — Gmail's `isDefault` alias, else the
  primary, else the account address. This is the From value a new compose opens with.
- `aliasForReply(list, recipients, accountEmail)` — the alias among the original
  message's To/Cc/Delivered-To recipients, so replies go out from the address the
  mail arrived at (Gmail's behavior). Falls back to `defaultAlias`.

**`shared/address.ts` (extended).** `formatAddress({name, email})` builds a
display-name form (`Name <a@b>`); it lives here because both the MIME builder and
the picker label need it. Bare email when there is no name.

**`main/gmail/settings-service.ts`.** `listSendAs(accountId)` maps
`GmailSendAs[]` → `SendAsAlias[]` through the existing `run()` wrapper, so a
missing scope still returns the typed `{ scopeError: true }`. `GmailSendAs` gains
`verificationStatus`, which decides `verified` (`accepted`, or absent for the
primary address, which is inherently verified).

**`main/store/sendas.ts` (new).** Per-account alias cache in the existing
`settings` table under `sendas:<accountId>`, mirroring `getSignatureCache` —
`getSendAsCache` / `setSendAsCache`. No migration: the table already exists and
tolerates unknown keys.

**IPC.** `gmailSettings:listSendAs` refreshes from the server and writes the
cache; `gmailSettings:getSendAsCache` reads it. The renderer loads the cache on
account switch and kicks off a background refresh, exactly like the signature.

**`main/gmail/mime.ts`.** The `From` header is built through `formatAddress` so a
display name is RFC-2047 encoded when non-ASCII, instead of today's raw
`headerSafe(p.from)` which would emit a bare 8-bit name.

**Send guard (`ipc.ts` `compose:send`).** Before enqueueing, the payload's From
address must be one of the cached verified aliases (or the account address).
Otherwise the send is rejected with a typed error rather than failing at the API
after the message has left the composer.

**Composer.** A From row appears above To **only when more than one sendable
alias exists** — same as Gmail, so single-address users see no new chrome. It is
a `<select>` styled like the recipient fields. Changing the alias replaces the
signature block in the body with that alias's signature, and only when the body
is still the untouched seeded one (a user-edited body is never rewritten).

## Data flow

`sendAs.list` → `SettingsService.listSendAs` → cache in SQLite → IPC → composer
picker → `ComposePayload.from` → `buildMime` `From:` header → outbox → Gmail.

## Error handling

- **No scope** (token predates `gmail.settings.basic`): `listSendAs` returns
  `{ scopeError: true }`; the composer falls back to the account address only and
  shows no picker. No banner in the composer — the settings tabs already carry
  the reconnect banner.
- **Offline**: cache-only, no picker change; if the cache is empty the account
  address is the single option.
- **Alias revoked server-side** between cache write and send: the send guard
  rejects and the composer surfaces the failure with the offending address.

## Testing

Pure units get direct tests: `sendableAliases` ordering and verified-filtering,
`defaultAlias` fallback ladder, `aliasForReply` matching (To, Cc, Delivered-To,
none, case-insensitive), `formatAddress` quoting/encoding, the sendAs cache
round-trip, `listSendAs` mapping incl. `verificationStatus` → `verified` and the
403 scope path, and the `From` header in `buildMime` for plain, named and
non-ASCII-named senders.

## Out of scope

Editing non-primary signatures (impossible — see above), adding or verifying new
aliases (`gmail.settings.sharing`, Tier 3), and delegated "send on behalf of"
addresses (draft PR #6).
