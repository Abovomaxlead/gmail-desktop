# Gmail Native Client v2 — Sync Engine & Core UI Parity

Date: 2026-07-10
Status: Approved (brainstorm with Luca)
Builds on: `2026-07-10-gmail-native-client-design.md` (v1, merged as `0d26f21`)

## Summary

v2 replaces v1's fetch-on-demand + top-50 poll with a real **history-API sync
engine** (delta loop + 90-day backfill), and builds the core Gmail features it
unlocks: **hybrid search, full label management, stars, desktop notifications,
drafts sync, forward, undo send, and app-local snooze**. Everything rides the
v1 discipline: the renderer never talks to Google — it reads SQLite via IPC
and issues commands; only the main process syncs.

## Decisions made

| Decision | Choice |
|---|---|
| v2 slice | Sync engine **and** the UI parity it unlocks (not sync-only, not UI-only) |
| Sync structure | **Deltas-first, backfill behind**: delta loop live within seconds of connect; throttled resumable backfill fills 90 days in the background |
| Backfill scope | 90 days, **all mail** (every label; Spam/Trash excluded from body backfill) |
| Search | **Hybrid**: instant local FTS5 as-you-type; Enter also queries Gmail's search API and merges older results |
| Labels | **Full management**: browse, apply/remove, create, rename, nest, delete, color |
| Notifications | New **INBOX** mail only, per account, click-to-open, per-account mute |
| Extras | Forward, two-way drafts sync, undo send (~10 s), app-local snooze |
| Drag & drop | Drag threads onto a sidebar label (move within account) **and onto another connected account** (cross-account copy via raw fetch + `messages.insert`; original untouched) |

## Sync engine

Per account, main process only. State lives in `sync_state`.

**Delta loop.** On startup/connect, record Gmail's current `historyId`. Every
~45 s (plus window focus and manual refresh), call
`history.list(startHistoryId)` and apply the returned changes — messages
added/deleted, labels added/removed — to SQLite, then advance the stored
`historyId`. Store-changed IPC events re-render the UI. This replaces the v1
top-50 reconciliation poll entirely. A delta *is* the new-mail event, which is
what makes notifications trustworthy.

**Backfill.** A background job walks backward through the last 90 days of all
mail (query `newer_than:90d`, all labels; Spam/Trash bodies excluded),
fetching full messages in throttled batches (target well under the 15k
units/min per-user quota; back off on 429/403). Progress is a cursor
(`backfill_cursor`) in `sync_state`, so an interrupted backfill resumes where
it left off. The UI stays fully usable; a small "syncing your last 90 days…"
indicator shows until `backfill_done`. Backfill never triggers notifications.

**Expired history recovery.** Gmail retains history for roughly a week. If
`history.list` returns 404 (app closed too long), re-baseline: take a fresh
`historyId`, reconcile recent mail against the store with the existing v1
reconciliation logic, and let backfill patch any remaining gap.

**Labels metadata.** `labels.list` re-syncs on every delta cycle so labels
created/renamed elsewhere appear promptly (label metadata changes are not in
the history stream).

## Data model changes

- `sync_state` += `history_id`, `backfill_cursor`, `backfill_done`
- New FTS5 virtual table over messages: subject, from, to/cc, body text,
  snippet — maintained in the same upsert path that writes `messages`
- New `snoozes` table: account, thread id, wake-at timestamp
- New `drafts` table: Gmail draft id ↔ local composition mapping + sync state
- `labels` += color
- `outbox` += `send_after` (undo-send delay)

## Search (hybrid)

- **As-you-type:** debounced query against local FTS5; instant, offline-safe.
- **Enter:** the same raw query string also goes to Gmail
  (`messages.list?q=…`); remote hits are hydrated into the store and merged
  into the results (deduped by thread), so pre-backfill and >90-day mail
  appears a beat later.
- **Operators:** `from:`, `to:`, `subject:`, `label:`, `is:unread`,
  `is:starred`, `has:attachment`, `before:`/`after:` are parsed into FTS +
  column filters locally; the remote leg passes the raw string through, so
  Gmail-side operator support is complete by construction.
- While backfill is incomplete, the results pane shows a "still indexing
  recent mail" hint.

## Labels, stars

- **Sidebar:** system views (Inbox, Starred, Snoozed, Sent, Drafts, Spam,
  Trash, All Mail) then user labels, nested by `/`, each with a local unread
  count. Clicking shows that label's threads from the store. Spam and Trash
  are not backfilled, so opening them uses v1-style fetch-on-demand
  (`threads.list` for that label, upserted into the store) — same UX, just
  not pre-synced.
- **Apply/remove:** a "change labels" control on threads → `threads.modify`,
  optimistic with rollback on failure (v1 archive/mark-read pattern).
- **Management dialog:** create, rename (re-nest), delete (confirmation —
  deletion strips the label from all mail), and color from Gmail's fixed
  palette, via the labels API; changes appear on phone/web immediately.
- **Stars:** toggle on thread rows and message headers; it is the `STARRED`
  label, applied optimistically.

## Drag & drop

Thread rows (and single messages from the reader) are draggable; multi-select
drags carry the whole selection. Two drop targets:

- **A label in the same account's sidebar** → move: `threads.modify` adding
  the destination label and removing `INBOX` (the standard Gmail "move to
  folder"). Optimistic with rollback, like archive.
- **Another connected account** (its entry in the account switcher, or a
  label in its sidebar) → **cross-account copy**: for each message,
  `messages.get(format=raw)` from the source account, then `messages.insert`
  into the target with the drop target's label (default `INBOX`).
  - `insert`, not `import`: insert bypasses spam classification, so the copy
    lands deterministically where dropped rather than risking the target's
    spam folder.
  - `internalDateSource=dateHeader` so the copy sorts by the original date;
    read/unread state is carried over via labels; attachments come along
    inside the raw MIME (150 MB API cap per message).
  - The source message is never modified — pure copy-paste. Gmail rebuilds
    threading on the target side, so a copied thread may thread differently
    there.
  - Feedback: a toast per drop ("Copied to <account> — view"); failures are
    visible with retry, same doctrine as the outbox. Copies are queued
    through a small transfer queue in the main process so a multi-hundred-MB
    drag can't wedge the UI or blow quotas.

## Notifications

Fired from the delta stream only, when a new message (a) has INBOX, (b) is
not from the account owner, (c) is on a thread not just notified. Native
notification shows sender, subject, snippet; click focuses the app, switches
to that account, opens the thread. Per-account mute toggle in the account
switcher.

## Drafts sync (two-way)

- Composer autosaves to a real Gmail draft, debounced a few seconds after
  typing stops (`drafts.create`/`drafts.update`).
- Drafts view lists all drafts from the store, including those started on
  other devices; opening one resumes it in the composer.
- Sending a synced draft uses `drafts.send` (Gmail removes the draft);
  discarding deletes it remotely.
- Conflict policy: last-write-wins.

## Forward, undo send

- **Forward:** reader action; subject `Fwd:`, quoted original with header
  block, original attachments downloaded and re-attached.
- **Undo send:** outbox rows queue with `send_after ≈ now + 10 s`; a
  "Sending — Undo" toast lets the user cancel back into the composer with
  content intact. After the window, the existing background sender proceeds
  unchanged. The outbox UI gains a discard affordance for failed items
  (closes a deferred v1 follow-up).

## Snooze (app-local)

Snoozing removes INBOX remotely (thread leaves Inbox on all devices) and
records a wake time in `snoozes`. The Snoozed sidebar view lists snoozed
threads. At wake time — or on next launch if overdue — the app re-adds INBOX
via `threads.modify` and fires a notification. UI states the limitation
honestly: snoozes wake only from this app; elsewhere the thread just looks
archived until then.

## Carried-over v1 follow-ups (in scope)

- `will-frame-navigate` deny for the sandboxed mail iframe (security).
- Token-refresh in-flight dedup (the sync loop raises concurrency).
- Failed-outbox discard (folded into undo-send work above).

## Testing

Vitest over pure logic with recorded fixtures, never live Google:
history-delta reducer, backfill cursor resume, expired-history re-baseline,
search-operator parser and FTS query translation, draft sync state machine,
undo-send outbox transitions, snooze scheduler including overdue-on-startup,
cross-account transfer queue (raw passthrough fidelity, label mapping,
retry/failure states).

## Milestones (each independently runnable)

1. **Sync** — delta loop, throttled resumable backfill, expired-history
   recovery; replaces the poll. Includes the iframe-navigation deny and
   token-refresh dedup.
2. **Notify** — desktop notifications off the delta stream, per-account mute.
3. **Search** — FTS index, operator parser, hybrid local/remote results UI.
4. **Organize** — labels sidebar, management dialog, apply/remove, stars,
   drag & drop (move-to-label and cross-account copy).
5. **Write+** — drafts sync, forward, undo send.
6. **Snooze** — snooze store, wake scheduler, Snoozed view.
   ← *feels-like-Gmail line*

## Out of scope for v2

Unified inbox, filters/rules management, contacts autocomplete beyond recent
recipients, vacation responder, signatures UI, scheduled send,
categories/tabs, offline compose beyond the existing outbox, packaging and
auto-update.

## Known risks

- **Quota during backfill:** full-message fetches are 5 units each; 90 days of
  a busy account is thousands of messages. Throttling and resumability are
  mandatory, not nice-to-have.
- **History expiry** (~1 week) makes the re-baseline path a first-class code
  path, not an edge case — it will run every time the app sits closed for a
  week.
- **FTS size:** 90 days of bodies indexed is typically tens to a few hundred
  MB; acceptable, but the index must be rebuildable from `messages` if it
  corrupts.
- **Drafts last-write-wins** can drop a concurrent edit made elsewhere; judged
  acceptable (matches practical Gmail client behavior).
- **Testing-mode 7-day refresh-token expiry** (v1 risk) still applies and now
  also silences sync + notifications until re-auth; the reconnect-needed UI
  must be prominent.
