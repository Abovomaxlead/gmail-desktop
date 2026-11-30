# Gmail Native Client — Design

Date: 2026-07-10
Status: Approved (brainstorm with Luca)

## Summary

A new desktop mail client for Gmail built on the **Gmail REST API** — no
webview. It replaces Gmail's web UI with our own React interface backed by a
local SQLite store. This is a separate project from `gmail-desktop` (the
webview wrapper), which remains the stable daily driver while this client
matures.

## Decisions made

| Decision | Choice |
|---|---|
| OAuth setup | External Google Cloud project in **testing mode** (personal Gmail + work account as test users; 7-day refresh-token expiry accepted for now; may switch to Internal or verification later) |
| Project home | New separate repo: `~/projects/gmail-native` |
| V1 scope | **Multi-account from day one**: inbox list, thread reader, reply/compose/send, archive/delete/mark-read. No search or labels UI in v1. |
| Stack | **Electron + React**, built with **Vite** (no Next.js — pure client-side app), TypeScript, Vitest, `better-sqlite3` |
| Architecture | **Approach C — hybrid start**: thin client (fetch-on-demand) whose storage schema and layering are designed for the eventual local-first sync engine |

### Why Approach C

- Approach A (full local-first sync engine first) is the right end state but
  means weeks of sync-engine work before a single email renders.
- Approach B (pure thin client) is fast but its architecture is throwaway.
- C gets pixels on screen in week one while every line counts toward A: the
  SQLite schema, API client, and UI-reads-from-store layering are permanent.
  Upgrading later to a real history-API sync loop is a main-process-only
  change.

## Architecture

```
┌─────────────────────────── Electron main ───────────────────────────┐
│  auth/          OAuth2 (PKCE, loopback redirect), token store        │
│  gmail-api/     typed Gmail REST client, rate limiting, retries      │
│  store/         SQLite (better-sqlite3): accounts, threads,          │
│                 messages, labels, outbox                             │
│  sync/          v1: fetch-on-demand + write-through to store         │
│                 later: history-API delta loop, backfill              │
│  ipc/           thin query/command bridge to the renderer            │
└──────────────────────────────────────────────────────────────────────┘
                                │ IPC
┌─────────────────────────── Renderer (React + Vite) ──────────────────┐
│  Account switcher │ Thread list │ Thread reader │ Composer            │
│  All views read from the store via IPC queries; never call Google.   │
└──────────────────────────────────────────────────────────────────────┘
```

**Hard rule from day one: the renderer never sees the Gmail API.** The
renderer queries the local store and issues commands ("send", "archive",
"refresh inbox"); only main-process code talks to Google and writes results
into SQLite. Store changes are pushed to the renderer via a store-changed
IPC event. This discipline is what makes the later sync-engine upgrade
invisible to the UI.

## Auth (multi-account)

- OAuth 2.0 authorization-code flow with **PKCE**, consent screen opened in
  the **system browser** (Google blocks embedded-webview OAuth), redirect
  caught by a localhost loopback server.
- Scope: `https://www.googleapis.com/auth/gmail.modify` (read + send +
  archive/labels — everything v1 needs). Deliberately not the full
  `mail.google.com` scope.
- Tokens encrypted at rest via Electron `safeStorage`. Each account is a row:
  email, encrypted refresh token, connection state.
- Adding an account = running the flow again.
- **7-day expiry handling** (testing mode): an expired refresh token marks
  the account "reconnect needed" in the UI with one-click re-auth — never a
  hard error. Note: the work domain (abovomaxlead.nl) federates Google
  sign-in to Microsoft Entra; the system-browser flow handles this
  natively.

## Data model & fetch-on-demand

SQLite tables:

- `accounts` — email, encrypted refresh token, connection state
- `labels` — per account, id/name/type
- `threads` — id, account, snippet, subject, participants, last-message
  date, unread flag, label ids
- `messages` — id, thread id, headers, body html/text, sizes, attachment
  metadata
- `outbox` — draft payload, state (`pending`/`sending`/`sent`/`failed`),
  attempt count
- `sync_state` — per account: last fetch times; later: Gmail `historyId`

V1 data flow:

1. Opening the inbox triggers `threads.list` for INBOX (first ~50 threads),
   results are upserted into SQLite, UI re-renders from the store-changed
   event.
2. Opening a thread triggers `threads.get` (full bodies) → upsert → render.
3. A manual refresh button plus a 2-minute poll keep the inbox fresh.

**Message rendering:** HTML bodies render in a **sandboxed iframe**; remote
images are blocked by default (tracking-pixel privacy) with a per-sender
"load images" allowance.

## Compose & send

- Composer supports reply / reply-all / new mail; basic rich-text editing
  (bold, italic, lists, links) and attachments.
- Sending builds an RFC 2822 MIME message locally, base64url-encodes it, and
  queues it as an `outbox` row; a background sender calls `messages.send`
  with retry/backoff.
- Replies set `threadId` plus `In-Reply-To`/`References` headers so Gmail
  threads them correctly.
- Failures surface as a visible "failed — retry" state; a send is never
  silently lost.

## Testing

- Vitest for pure logic: MIME building, thread upsert/merge, outbox state
  machine, API-response mapping.
- The API client is tested against recorded response fixtures, never live
  Google.

## Milestones (each independently runnable)

1. **Auth** — add both accounts, tokens persisted, profile shown.
2. **Read** — inbox list + thread reader per account, fetch-on-demand into
   SQLite.
3. **Act** — archive / delete / mark read-unread.
4. **Write** — composer + outbox send; replies thread correctly.
5. **Fresh** — polling + unread counts in the account switcher.
   ← *daily-usable line*
6. **(v2)** Real history-API sync loop with backfill (last ~90 days of
   INBOX+SENT), handling expired history ids via re-backfill; then
   notifications and search.

## Out of scope for v1

- Search, labels management UI, drafts sync, offline backfill, desktop
  notifications, unified inbox, delegated mailboxes (Gmail API does not
  support delegate access with the delegate's own credentials), calendar,
  auto-update/packaging polish.

## Known risks

- **Testing-mode 7-day re-auth** is a recurring friction until the app goes
  Internal or gets verified.
- **Workspace admin API controls** may need the app whitelisted in the
  abovomaxlead.nl Admin console before the work account can consent.
- **Gmail API quotas** are generous (per-user 15k units/min) but backfill
  and careless polling can burn them; the store-first architecture keeps
  usage low by design.
