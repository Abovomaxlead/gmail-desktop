# Gmail parity — scope & gap register

A survey of what Gmail (web) does that `gmail-native` does not yet do, as of
**2026-07-30** (`main` @ `8e7de0b`, v0.4.0, 108 test files).

This is a scoping document, not a plan. Every gap carries a **feasibility** note,
because the Gmail REST API does not expose everything the Gmail web UI can do —
some gaps are cheap, some need a new OAuth scope (and therefore a reconnect by
every user), and a few are simply impossible without an undocumented API.

Legend for feasibility:

| Mark | Meaning |
|------|---------|
| ✅ | Buildable today with the scopes we already request. |
| 🔑 | Needs a **new OAuth scope** → every account must reconnect. |
| 🛠 | Needs a **backend/service** beyond the app (relay, cron, third-party API). |
| ⛔ | **Not exposed by any Google API** — Gmail-web-only. Would have to be faked or dropped. |

Open PRs are noted where a gap is already being worked on.

---

## 0. Where we already match or beat Gmail

Worth stating first, so the gap list below is read in proportion. The app already
has: conversation sync with a local SQLite source of truth, offline reading,
labels (incl. nested, colors, visibility), archive/trash/spam/mute/star/important
actions, snooze, undo send, drafts, an outbox with retry, bulk actions, local +
server-side search, attachment preview and download, printing, the Gmail settings
subset listed in §5, vacation responder, filters/blocked senders, IMAP/POP
toggles, rich-text compose with Drive insert and emoji, compose templates,
signature editing, directory + history autocomplete, and embedded Chat/Meet/
Calendar panes.

Several things are **ahead** of Gmail web and should not be regressed:
true multi-account (side-by-side, per-account colors/mute/sound/badge),
cross-account label & message copy, two shortcut schemes (Gmail/Outlook) with
per-binding rebinding and conflict detection, native OS notifications with
badges, DND, quiet hours and a marketing filter, push via a self-hosted relay,
full EN/NL localization, and OS-level `mailto:` handling.

---

## 1. Compose & sending

| Gap | Detail | Feasibility |
|-----|--------|-------------|
| ~~**Send-as aliases / From picker**~~ | **Done** — see [`2026-07-30-send-as-aliases-design.md`](superpowers/specs/2026-07-30-send-as-aliases-design.md). A From picker appears when the account has more than one verified alias, replies go out from the address the mail arrived at, reply-all no longer addresses our own aliases, and the main process refuses a send from an address the account may not use. | ✅ shipped |
| **Schedule send** | The split send button's dropdown exists but contains only "Send now" (`Composer.tsx:649-665`) — the slot was left for this. Note the Gmail API has **no** scheduled-send parameter, so this must be our own timer: either the outbox holds it until the wake time (app must be running) or the push relay sends it. | 🛠 (client-side = app must run) |
| **Multiple signatures** | **Partly done, and partly impossible.** Compose now *uses* each alias's own server-side signature and swaps it when you change the From address. *Editing* a non-primary alias's signature is not possible: Google restricts `sendAs.patch` on any address other than the primary to domain-wide-delegated service accounts, which is why `settings-client.ts` names its method `updatePrimarySignature`. Still missing (and buildable): separate new-mail vs reply signature defaults. | ✅ use / ⛔ edit non-primary |
| **Send & Archive** | Gmail's second reply button. Reply then archive in one action; also the General-tab setting that makes it the default. | ✅ |
| ~~**Drag & drop attachments**~~ | **Done** — dropping files anywhere on the composer attaches them, with a drop overlay while dragging. | ✅ shipped |
| **Paste an image into the body** | **Partly done** — pasting a screenshot now attaches it. Gmail *inlines* it in the body as a CID part; `mime.ts` has no `multipart/related` support yet, so inline placement is still missing. | ✅ attach / ✅ inline still to do |
| **Attachment size guard + Drive fallback** | **Guard done** — an attachment that would push the draft past 25 MB is refused before the file is even read, and `send` re-checks in case an older draft is over. The Drive-upload fallback still needs write scope (Tier 3). | ✅ guard shipped / 🔑 `drive.file` for upload |
| ~~**Reply inline in the thread**~~ | **Done** — a reply to the conversation on screen renders as a block under the last message (window chrome dropped, scrolled into view). A new message, a forward, or a reply reached while a different thread is open stays a floating window; switching threads pops an inline draft back out to a window without losing it. **Needs a visual pass in the running app.** | ✅ shipped |
| **Server-side templates** | We have local `compose_templates` in SQLite; Gmail's "Templates" (canned responses) live server-side in Settings → Advanced and are shared with Gmail web/mobile. There is no API for them — they are implemented as drafts with a marker, so full parity means adopting that representation. | ⛔ / partial |
| **Read receipts** | Request a receipt on send (Workspace feature). No API flag, but it is just a `Disposition-Notification-To` header on the raw MIME we already build — and answering an incoming request is a client-side prompt. | ✅ (via MIME header) |
| **Smart Compose / Smart Reply / nudges** | Google's models are not exposed. Our own AI assistant (draft PR #18) is the realistic route to suggested replies. | ⛔ Google / ✅ via own AI |
| **Confidential mode** | Expiry, passcode, no-forward. Entirely a Gmail-web/Google-servers feature with no API surface. Recommend explicitly dropping this from scope. | ⛔ |

## 2. Reading a message / thread

| Gap | Detail | Feasibility |
|-----|--------|-------------|
| ~~**Quoted-text collapse**~~ | **Done** — the reader splits the body at the first quote marker (Gmail/Outlook/Yahoo/Proton/Thunderbird blocks, `-----Original Message-----`, `>` and attribution lines in plain text) and hides the history behind a "•••" toggle. The body iframe runs no script, so the toggle lives in React and rebuilds the frame. Printing still includes the full body. | ✅ shipped |
| **Show original / download .eml** | No raw-message view or export. `messages.get(format='raw')` gives us both, and the reader already fetches per-message. | ✅ |
| **Unsubscribe** | No `List-Unsubscribe` handling. Gmail shows an Unsubscribe button next to the sender for bulk mail. Header parsing + `mailto:`/one-click POST (RFC 8058). | ✅ |
| **Message-level star** | Only the thread is starrable; Gmail stars individual messages. | ✅ |
| **Multiple star types (superstars)** | Gmail's 12 star/marker types are not in the API — only the single `STARRED` label. Would have to be faked with user labels. | ⛔ (fakeable) |
| **"Mark unread from here"** | Per-message read-state split within a thread. | ✅ |
| **Report phishing** | We have Report spam; Gmail also has Report phishing, which has no API equivalent (spam is the only reportable state). | ⛔ |
| **Emoji reactions** | Gmail's 2024 reactions are an internal feature with no API. | ⛔ |
| **Translate message** | Gmail offers inline translation. Needs Cloud Translation (or a local model) — a service decision, not a Gmail one. | 🛠 |
| **Add to Tasks / Keep** | Gmail's side panels. Google **Tasks** has a public API (new scope); **Keep**'s API is Enterprise-only and read-oriented. | 🔑 Tasks / ⛔ Keep |
| **Create a calendar event from a mail** | We hold `calendar.readonly` (free/busy only). Event creation and invite RSVP need write scope — RSVP is in flight in draft PR #15/#24. | 🔑 `calendar.events` |
| **Save attachment to Drive / Save all** | No "save all attachments", no "save to Drive". Save-all is local (✅); to-Drive needs write scope. | ✅ / 🔑 `drive.file` |
| **Print one message** | Printing covers the whole conversation (`printDocument.ts`); Gmail can print a single message. | ✅ |

## 3. List, organizing & bulk

| Gap | Detail | Feasibility |
|-----|--------|-------------|
| ~~**Undo for ordinary actions**~~ | **Done** — see [`2026-07-30-undo-actions-design.md`](superpowers/specs/2026-07-30-undo-actions-design.md). Archive, trash, spam, mute, move, label, star and read-state now raise a toast with an Undo button, and `z` undoes the last action before falling through to undo-send. Trash undoes through Gmail's untrash endpoint plus a re-fetch; everything else through an inverted label delta. Bulk (multi-select) actions are still one-way. | ✅ shipped |
| **Select all matching a search/label** | Selection is per page; Gmail offers "Select all N conversations that match". Needs paging the query server-side and `batchModify`. | ✅ |
| ~~**Importance UI**~~ | **Done** — thread rows draw Gmail's importance chevron, the row context menu offers mark (not) important, and the sidebar has an **Important** view with its own count. Marking is optimistic and undoable. | ✅ shipped |
| **Category tabs** | Categories exist only as sidebar folders. Gmail's default inbox splits Primary/Social/Promotions/Updates/Forums into tabs above the list. `inboxType` (unread/starred/important sectioning) is adjacent but not this. | ✅ |
| **Multiple inboxes / Priority Inbox** | Gmail's multi-pane inbox (Settings → Inbox: multiple inboxes with custom queries). Purely client-side once select-by-query exists. | ✅ |
| **Snippets toggle** | No setting to hide the preview text; Gmail has one (General → Snippets). | ✅ |
| **Hover actions on rows** | Gmail reveals archive/delete/mark-read/snooze on row hover. We have the context menu and toolbar, not the hover strip. | ✅ |
| **Auto-advance** | After archiving/deleting an open conversation, Gmail can advance to the next/previous thread (General → Auto-advance). No such setting. | ✅ |
| **Collapsible label tree** | Nested labels render indented by depth (`Sidebar.tsx:290`) but have no expand/collapse arrow, so deep hierarchies can't be folded away. | ✅ |
| **Scheduled view** | Follows from schedule send: Gmail has a **Scheduled** system folder. | 🛠 |

## 4. Search

| Gap | Detail | Feasibility |
|-----|--------|-------------|
| **Local operator coverage** | **Mostly done** — added `cc:`, `in:` (inbox/spam/trash/anywhere or a label), `is:read`/`is:important`/`is:muted`, `filename:`, `category:`, `newer_than:`/`older_than:`, ISO dates, `-` negation (text and label) and bare `OR`. Still missing locally: `bcc:` (not stored), `larger:`/`smaller:` (message size not stored), `has:drive`/`document`/`spreadsheet`/`youtube`, `list:`, `deliveredto:`, `rfc822msgid:`, `is:snoozed`, and `( )` grouping. All of those still work on Enter, server-side. | ✅ mostly shipped |
| ~~**Remote search is capped and unpaged**~~ | **Done** — the search now pages through Gmail's results (50 per page, up to 200 threads), de-duplicates ids across pages, and raises a toast when it stops early instead of presenting a truncated set as complete. | ✅ shipped |
| ~~**Advanced-search panel / chips**~~ | **Done** — typing opens a dropdown with quick-filter chips (has attachment / last 7 days / from me) and up to six local matches, and no longer filters the list behind it; the options button opens an advanced panel (from/to/subject, include/exclude words, attachment/unread/starred, date range, folder scope). Still missing: search history and saved searches. | ✅ shipped |
| **"Filter messages like these"** | Gmail's search → create-filter shortcut. Would reuse the existing filter-create IPC. | ✅ |
| **Older than 90 days in list views** | Backfill is `newer_than:90d` (`backfill.ts:14`). Older mail is reachable by remote search but never appears in label/inbox browsing. Needs a configurable window or on-demand paging deeper. | ✅ |

## 5. Settings parity, tab by tab

Measured against Gmail's own settings tabs. `✓` = present in the app.

**General** — vacation responder ✓, signature ✓ (primary alias only), display
language ✓, undo-send window ✓. Missing: default reply behavior (reply vs
reply-all), conversation view on/off, send-and-archive, stars configuration,
snippets, hover actions, auto-advance, importance signals, personal-level
indicators, grammar/spelling/autocorrect toggles, smart-features consent.
*(Desktop notifications, page size and keyboard shortcuts have richer
app-native equivalents and are deliberately not Gmail's versions.)*

**Labels** ✓ — create/rename/recolor/delete/visibility all present. Missing:
nothing material.

**Inbox** — reading pane ✓, page size ✓, auto-load images ✓. Missing: inbox
type (Priority/Multiple inboxes), category tabs, importance markers, filtered
mail toggle.

**Accounts and Import** — **entirely missing.** Send-as alias management, "Check
mail from other accounts" (POP import — 🛠, no API endpoint exists),
**Grant access to your account** (delegation — spec-only in draft PR #6, needs
🔑 `gmail.settings.sharing` and a Workspace admin).

**Filters and Blocked Addresses** — list/create/delete ✓. Missing: **editing** a
filter (the API has no update; delete+recreate is the accepted trick),
`excludeChats` and size criteria, the **forward-to** action, and Gmail's
filter XML import/export.

**Forwarding and POP/IMAP** — forwarding *status* (read-only) ✓, IMAP/POP
toggles ✓. Missing: adding and verifying a forwarding address, choosing
keep/archive/delete disposition, POP download-window options, IMAP folder-size
limits. Adding addresses needs 🔑 `gmail.settings.sharing`.

**Themes** — accent color and light/dark ✓. Gmail's background images/themes are
absent; low value for a native app, recommend dropping.

**Add-ons** — ⛔ not applicable to a native client.

**Chat and Meet** — the panes exist as embedded web views; their Gmail settings
(where Chat sits, whether it's on) do not apply.

**Advanced** — templates (see §1), auto-advance, multiple inboxes, unread-message
icon ✓ (as the OS badge), custom shortcuts ✓ (app-native, richer).

**Offline** — reading works offline by design (SQLite), *sending* queues in the
outbox, and single-thread actions now queue too: see
[`2026-07-30-offline-actions-design.md`](superpowers/specs/2026-07-30-offline-actions-design.md).
Archive/trash/label/star/read/spam/mute/important/move apply locally and replay
when the network returns; a real rejection (400/403/404) still fails loudly.
Still one-way offline: bulk actions, snooze, and label create/rename/delete.

## 6. Adjacent Google surfaces

| Gap | Detail | Feasibility |
|-----|--------|-------------|
| **Contacts management** | We read the directory for autocomplete only. No create/edit contact, no contact groups, no "add to contacts" from a message. | 🔑 `contacts` |
| **Calendar** | Read-only free/busy. No day view (draft PR #15), no event create, no invite RSVP (draft PR #24). | 🔑 `calendar.events` |
| **Tasks** | No Tasks panel or "add to Tasks". | 🔑 `tasks` |
| **Chat / Meet** | Embedded web views rather than native surfaces. Native Chat has no public API for this; keep as panes. | ⛔ |

---

## Recommended scope, in order

Ranked by user-visible value per unit of work, and by whether they force a
reconnect (scope changes are batched deliberately — one reconnect, not five).

**Tier 1 — no new scopes, high impact.** All eight are now implemented (see the
per-item notes above and the design docs in `docs/superpowers/specs/`).
1. ~~**Send-as alias picker**~~ — **done**, incl. per-alias signatures on compose.
2. ~~**Undo for ordinary actions**~~ — **done** for single-thread actions; bulk actions still to do.
3. ~~**Quoted-text collapse**~~ — **done**.
4. ~~**Compose ergonomics**~~ — **done**: drag & drop attach, paste-to-attach, 25 MB guard. (Inline CID placement for pasted images remains.)
5. ~~**Search depth**~~ — **done**: paging (25 → 200, with a "capped" notice) plus the local operator set above.
6. ~~**Importance surfaced**~~ — **done**: marker, menu item, sidebar view + count.
7. ~~**Inline reply**~~ — **done**, but a layout change tests cannot judge: give it a visual pass.
8. ~~**Offline action queue**~~ — **done** for single-thread actions; bulk/snooze/label-management still to do.

**Tier 2 — no new scopes, medium impact**
9. Select-all-matching + `batchModify` bulk over a whole query.
10. Show original / download `.eml`; save-all attachments; print one message.
11. Unsubscribe from `List-Unsubscribe`.
12. Filter editing (delete+recreate) and the forward-to action.
13. General-tab settings backlog: default reply-all, snippets, hover actions, auto-advance, send-and-archive.
14. Category tabs and/or multiple inboxes; collapsible label tree.
15. Read-receipt request via MIME header.
16. Backfill window beyond 90 days (configurable).

**Tier 3 — needs a scope bump; batch these into one reconnect**
17. `drive.file` — attachment→Drive for >25 MB, save-to-Drive.
18. `calendar.events` — RSVP + create event (lands with PRs #15/#24).
19. `gmail.settings.sharing` — forwarding-address management, delegation (PR #6).
20. `tasks`, `contacts` — Tasks panel, contact management.

**Tier 4 — needs a backend**
21. Schedule send + a Scheduled view (relay-side, or accept "app must be running").
22. Translate a message.
23. Smart/suggested replies via our own AI assistant (draft PR #18).

**Recommended out of scope** — confidential mode, emoji reactions, superstars,
report phishing, server-side templates, POP import from other accounts, Gmail
themes, add-ons. Each is Gmail-web-only with no API path; carrying them as
"missing" forever is noise.
