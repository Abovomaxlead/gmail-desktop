# Gmail Settings Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-
> development. Tasks scoped for subagent dispatch; controller expands each
> task into a TDD brief at dispatch time against the live codebase.

**Goal:** Rebuild the app's settings as a Gmail-style tabbed page covering
every Gmail-web setting reachable through the Gmail API for a consumer
OAuth client, plus the app's own client-side settings, per the approved
spec docs/superpowers/specs/2026-07-13-gmail-settings-parity-design.md.

**Architecture:** New scope `gmail.settings.basic` in the OAuth flow with
per-account insufficient-scope detection; settings API client extension in
main (`src/main/gmail/settings-client.ts`) + IPC per operation; tabbed
SettingsView shell composing per-tab components under
`src/renderer/src/components/settings/`; server-first writes with local
k/v caches; no new migration (filters cached in-memory per session).

**Tech Stack:** existing (Electron/React/Tailwind tokens/better-sqlite3).

**Branch:** continues on `feature/postbox-shell` after Shell T9.

## Global Constraints

- Conventional Commits, no scope, NO trailer. Green before commit:
  npm run typecheck && npm run build && npm test (never bare npx vitest).
  Never run `npm run dev`.
- Renderer never talks to Google; server-first mutations; migrations
  append-only (this plan adds NONE).
- All new UI uses the semantic tokens (var(--text-1) etc.) and the
  settings design grammar; dark-mode-correct from birth.
- Worktree agents fast-forward to the base commit named in dispatch.
- 403-insufficient-scope on any settings call → per-account flag,
  per-tab reconnect banner, non-blocking always.

## Locked interfaces

- Scope string: 'https://www.googleapis.com/auth/gmail.settings.basic'
  appended to the existing OAuth scope list (find it in src/main/auth).
- `SettingsScopeState = 'ok' | 'insufficient' | 'unknown'` per account,
  in-memory in main, exposed via `gmailSettings:scopeState(accountId)`.
- IPC namespace `gmailSettings:*`:
  - `getVacation(accountId)` / `setVacation(accountId, v)` where v =
    { enabled, subject, bodyPlainText, restrictToContacts,
      startTime?: number, endTime?: number }
  - `getSignature(accountId)` / `setSignature(accountId, html)` (sendAs
    primary; cache k/v key `signature:<accountId>`)
  - `listFilters(accountId)`, `createFilter(accountId, spec)`,
    `deleteFilter(accountId, id)` with
    spec = { criteria: { from?, to?, subject?, query?, negatedQuery?,
    hasAttachment? }, actions: { addLabelIds: string[],
    removeLabelIds: string[] } }
  - `getImap/setImap(accountId, enabled)`, `getPop/setPop(accountId,
    enabled)`, `getLanguage/setLanguage(accountId, displayLanguage)`,
    `getAutoForwarding(accountId)` (read-only)
- Pure modules (src/shared): `filterDescribe(filter, labels) -> string`;
  `blockedAddress helpers: isBlockFilter(filter), blockFilterFor(addr)`;
  `vacationValidate(v) -> string | null`; `scopeInsufficient(err) ->
  boolean` (403 + insufficientPermissions/ACCESS_TOKEN_SCOPE_INSUFFICIENT).
- k/v keys added: `undoSendSeconds: 5|10|20|30 = 10`, `pageSize:
  25|50|100 = 50`, per-account `signature:<id>` cache (string).
  The legacy global `signature` key remains as fallback for accounts
  without scope.
- Tab shell: `SettingsView` renders tab bar (General · Labels · Inbox ·
  Accounts · Filters & Blocked · Forwarding & POP/IMAP · Appearance ·
  App) + active tab component from
  src/renderer/src/components/settings/{General,Labels,Inbox,Accounts,
  Filters,Forwarding,Appearance,App}Tab.tsx. Existing sections relocate:
  density/pane/theme/accent → Appearance; shortcuts/auto-start/default
  mail/notification-click/DND/quiet hours/About → App; account rows →
  Accounts; LabelManager embed → Labels.

## Tasks

1. **Scope + settings client + scope-state** *(M, main-process
   foundation, runs first)* — add the scope to OAuth; settings-client.ts
   wrapping all users.settings.* calls listed above against the existing
   GmailClient http machinery; scopeInsufficient predicate (+tests);
   scope-state map + IPC; fake-client test harness extension.
2. ‖ **Tab shell + relocation** *(M)* — tabbed SettingsView + the eight
   tab components; move existing sections into Appearance/App/Accounts/
   Labels tabs (relocation only, no behavior change); tab state local;
   per-tab reconnect banner component (props: accountEmail, onReconnect).
3. ‖ **General tab: vacation + signature + language** *(L)* — vacation
   editor (validate pure fn RED-first), server signature editor with
   cache + local-only fallback labeling, language select (common
   locales), active-account header. Server-first ordering tests against
   the fake client.
4. ‖ **Filters & Blocked tab** *(L)* — filterDescribe + block helpers
   (TDD); filter list/create/delete UI per spec's curated actions;
   blocked-addresses sub-view; server-first tests.
5. ‖ **Forwarding & POP/IMAP + Inbox tab wiring** *(M)* — forwarding
   read-only card; IMAP/POP toggles; Inbox tab: reading-pane toggle
   (move), pageSize select wired into pagination (THREADS_PAGE_SIZE
   becomes a getter of the setting), per-account notification mutes
   matrix; undoSendSeconds select in General wired into the outbox
   enqueue delay (find the existing 10_000ms constant).
6. **Parity + review pass** *(S, last)* — tab-by-tab audit vs the spec,
   token/dark sweep of new UI, final whole-branch review + fixes.

Order: 1 first (client foundation; others mock against its interface),
then 2‖3‖4‖5 in worktrees, then 6.

## Risks

- Scope re-consent: handled via banner; never block mail features.
- sendAs signature update on consumer accounts is documented to work
  with settings.basic on the PRIMARY alias only — if Google rejects in
  practice, the cache/local fallback absorbs it (banner explains).
- pageSize/undoSend rewires touch reviewed v2 logic — keep changes to
  reading a setting where a constant was, nothing structural.
