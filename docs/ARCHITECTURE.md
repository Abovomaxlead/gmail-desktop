# Architecture

A file-by-file map of the codebase, grouped by crate. Read this alongside the
[README](../README.md); every source file also opens with a `//!` header saying
what it is and what it does (this map is built from those headers).

## The big picture

Gmail Native is a Cargo workspace of six crates. Dependencies point one way:

```
gmail-native (app, GPUI)  ──▶  gn-core  ◀──  gn-backend ──▶ gn-sync ──▶ gn-store
        │                                        │              └──────▶ gn-google
        └───── Arc<dyn MailBackend> ─────────────┘
```

- **`gn-core`** — domain types, pure logic (parsers, menus, shortcut engine,
  reply/forward seeds, sanitizer, …) and the **`MailBackend` trait**: the one
  contract between UI and backend. No I/O.
- **`gn-store`** — SQLite persistence (rusqlite). Same schema and append-only
  migrations as the Electron build, so its database opens unchanged.
- **`gn-google`** — blocking (ureq) clients for Google: OAuth PKCE loopback flow,
  DPAPI token cipher, token provider, Gmail REST, settings, People, Drive, Calendar.
- **`gn-sync`** — the sync engine: history deltas, backfill, label/inbox refresh,
  server-first actions with an offline queue, outbox sender, snooze, transfers.
- **`gn-backend`** — `Backend`, the `MailBackend` implementation: wires store,
  Google clients and sync together, runs the background threads, Windows toasts,
  autostart, `mailto:` registration and the single-instance guard.
- **`gmail-native`** (`crates/app`) — the GPUI UI and the binary. Only talks to
  the backend through `Arc<dyn MailBackend>`; blocking calls run on
  `cx.background_spawn`, pushed `BackendEvent`s drive reloads.

**Only `gn-google` talks to Google; only `gn-store` touches SQLite; the UI never
does either.** Data flow: Gmail ⇄ gn-sync ⇄ SQLite ⇄ `MailBackend` ⇄ GPUI.

---

## `crates/core — gn-core`

| File | Description |
|------|-------------|
| `address.rs` | Minimal RFC 5322 address helpers: extract a display name from an `"Name" <addr>`-style string, extract/normalize the bare lowercase email, build a `Name <addr>` form and split a comma-separated address string into trimmed parts. |
| `address_list.rs` | RFC 5322-lite address-list parser. |
| `attachment_label.rs` | Attachment-count label for the reader's attachment section: the singular / plural "N attachment(s)" i18n key shown above the attachment cards. |
| `attachment_limits.rs` | Gmail's outgoing message size limit and the arithmetic around it: how many bytes a set of compose attachments really is (they are held base64-encoded, so the encoded length overstates it by a third), and whether adding more would push the message past what Gmail accepts. |
| `backend.rs` | The contract between the UI and the backend (the Rust successor of the Electron IPC bridge). |
| `changelog.rs` | Parser for `docs/CHANGELOG.md`-shaped markdown into structured entries (version, date, grouped bullet items), used to render the in-app "What's new" view from the same file that ships in the repo. |
| `context_menu.rs` | Generic, framework-agnostic context-menu data model and helpers. |
| `date_groups.rs` | Thread-list date grouping. |
| `drop_targets.rs` | Drag-and-drop target resolution for cross-account thread copying: which connected accounts a dragged thread can be dropped onto. |
| `filters.rs` | Pure helpers for the Filters & Blocked tab: rendering a Gmail filter as two human-readable lines ("Matches:" / "Do this:"), the block-address ⇄ filter equivalence (a block is a from-only filter that trashes mail), and filter spec validation. |
| `folder_chip.rs` | Resolves the reader's "folder chip" (the small label shown above an open conversation, e.g. |
| `format_size.rs` | Human-readable byte-size formatter for attachments ("337.6 KB", "4.2 MB"). |
| `forward.rs` | Builds the compose seed for "Forward": prefixes the subject with "Fwd:" (unless already present) and prepends a quoted "---------- Forwarded message ----------" header block (From/Date/Subject/To) before the original message body, HTML-escaping the header values. |
| `hash_color.rs` | Deterministic avatar colour picker. |
| `html.rs` | HTML sanitizer that strips markup which can navigate or re-target the message view and neutralises active/dangerous markup before HTML is rendered. |
| `label_color.rs` | Maps arbitrary Gmail label hex colours onto the app's fixed design chip palette: the nearest design colour pair (by RGB distance), falling back to a neutral grey chip when the colour is missing or unparseable. |
| `label_color_names.rs` | Human-readable names for Gmail's fixed label palette, as i18n keys. |
| `label_colors.rs` | Gmail's fixed label colour palette and the lookup that resolves a stored background colour to its required backgroundColor/textColor pair for the labels.create/patch API — Gmail rejects any colour not in this set. |
| `label_drag.rs` | Drag-and-drop payload helpers for dragging a label chip onto another account (copying the label's threads). |
| `label_menu.rs` | Builds the right-click context menu for a label in the sidebar: colour picker submenu, label-list/message-list visibility toggles, edit/delete/add-sublabel actions, and (when other accounts exist) a "share to account" submenu. |
| `lib.rs` | Domain types, pure logic and the UI/backend contract shared by every Gmail Native crate. |
| `loading_state.rs` | Pure decision helpers for the UI's loading feedback. |
| `mailto.rs` | Parser for `mailto:` links (RFC 6068 basics only): `mailto:addr[,addr...][?subject=&body=&cc=]`. |
| `merge_suggestions.rs` | Recipient-autocomplete merge logic. |
| `move_to.rs` | Pure data layer for the "Move to" picker (`v` / Ctrl+Shift+V). |
| `notify_gate.rs` | Notification gating logic: decides whether a fresh-mail notification should fire right now given a Do Not Disturb flag and a (possibly overnight-wrapping) quiet-hours window. |
| `preview_kind.rs` | Attachment preview-kind classifier. |
| `print_document.rs` | Builds the printable HTML document for an open conversation (Ctrl+P, outlook scheme). |
| `quoted_text.rs` | Splits a message body into the part the sender wrote and the quoted history below it, so the reader can collapse the quote behind a "···" toggle the way Gmail does. |
| `reconnect_state.rs` | Derives the reconnect UI's state from the account list: which accounts Google has disconnected, and whether the blocking modal should open. |
| `refresh_kind.rs` | Decides how a refresh should treat the current sidebar view against Gmail: a real remote refresh for Inbox and fetchable label ids (user labels, SPAM/TRASH), otherwise a local-only reload for views with no matching remote endpoint (synthetic views, search, drafts, snoozed, settings). |
| `reply.rs` | Builds the reply/reply-all seed (to/cc/subject/threading headers/From alias) for a message, excluding the current account's own address and its send-as aliases and deduping recipients, plus the conversion from a stored `ComposePayload` back into a `ComposeSeed` for reopening a draft. |
| `scope.rs` | Per-account Gmail settings-scope state and the typed outcome settings operations return instead of failing: the value, a scope gap the user fixes by reconnecting, or "not applicable to this account". |
| `search.rs` | Gmail-style search query tokenizer/parser: splits a query string into quoted-aware tokens and extracts the operators the local store can evaluate (from/to/cc/subject/label/in/category/filename, is:unread\|read\|starred\| important\|muted, has:attachment, absolute after:/before: and relative newer_than:/older_than: dates), `-` negation, and bare `OR` between free-text terms. |
| `search_query.rs` | Turns the search UI into query strings and back. |
| `selection.rs` | Thread-list multi-select logic: a toggle/range selection reducer plus bulk "select where" helpers (all/none/read/unread) for the star-select shortcuts. |
| `send_as.rs` | Send-as alias model and the pure selection logic around it: which aliases an account may actually send from (`sendable_aliases`), which one a new compose opens with (`default_alias`), and which one a reply goes out from so it leaves via the address the original mail arrived at (`alias_for_reply`). |
| `settings.rs` | The persisted app settings (`Settings`, defaults) and the small pure helpers that depend on them: accent palette, density/width presets and the compose signature append/fallback logic. |
| `shortcut_engine.rs` | Pure keyboard-shortcut engine. |
| `shortcuts.rs` | Keyboard-shortcut types: the action catalog, key chords, and the per-scheme user override maps persisted in `Settings`. |
| `signature_link.rs` | Validates and normalises a URL typed into the signature editor's link prompt. |
| `snooze_presets.rs` | Computes the snooze preset options (Later today / Tomorrow / Next week) with their resolved local-time timestamps, shared by the thread row's hover menu, the context menu and the `b` shortcut. |
| `sound.rs` | Built-in notification-sound identities. |
| `theme.rs` | Theme setting and its resolution to a concrete light/dark theme. |
| `thread_menu.rs` | Builds the right-click context menu for a thread row: reply/reply-all/ forward, archive/trash, read toggle, importance toggle, snooze presets submenu, move-to submenu, label-as submenu, mute, and search-from-sender. |
| `translate.rs` | The translator seam between pure logic and the UI's i18n catalog: a `Translate` callback type, `{name}` placeholder interpolation, and `I18nText` (an i18n key with variables, or a literal that must never be translated, e.g. |
| `types.rs` | Central domain types exchanged between the store, the sync engine, the backend facade and the UI. |
| `undo.rs` | Undo for ordinary thread actions. |
| `undo_send.rs` | Undo-send targeting logic for the outbox. |
| `unread_badge.rs` | Unread-count badge helpers. |
| `vacation.rs` | Pure pre-flight validation for the vacation (auto-reply) responder, run before the server-first update. |
| `view.rs` | The sidebar/main view the mail pane is showing (the Rust form of the TS `View` union in `App.tsx`), shared by the pure helpers that depend on it. |

---

## `crates/store — gn-store`

| File | Description |
|------|-------------|
| `accounts.rs` | SQLite persistence for the `accounts` table: create/lookup accounts by email, read/update the (opaque, already encrypted) refresh token, connection state, notification/badge/color/sound preferences, drag-to-reorder sort order, and local account removal (which cascades to every account-scoped table). |
| `action_queue.rs` | SQLite persistence for the pending-actions queue: thread mutations that were applied locally but could not reach Gmail because the machine was offline. |
| `compose_templates.rs` | SQLite persistence for user-saved compose layouts (the `compose_templates` table): list newest-first, create from the current message body, rename and delete. |
| `contacts.rs` | Derives contact/address-autocomplete suggestions from locally synced mail headers (no separate contacts table). |
| `db.rs` | SQLite database bootstrap and schema migrations. |
| `drafts.rs` | SQLite persistence for locally cached drafts (the `drafts` table): upsert, list, delete, and count draft rows per account, plus `replace_draft_rows` which reconciles a freshly-fetched remote snapshot with any drafts autosaved locally after the snapshot was taken. |
| `images.rs` | SQLite persistence for the `image_allowances` table, which tracks which senders (per account) the user has approved for auto-loading external images in message bodies. |
| `labels.rs` | SQLite persistence for the `labels` table. |
| `lib.rs` | `gn-store`: the SQLite persistence layer of Gmail Native. |
| `outbox.rs` | SQLite persistence and queue logic for the local send outbox (the `outbox` table), backing the undo-send/offline-send flow: enqueue, cancel-while- pending, claim-next-for-sending with attempt tracking, mark sent/failed with exponential backoff, recover items stuck 'sending' after a crash, and list an account's non-sent outbox items. |
| `search.rs` | Local full-text thread search over the SQLite store. |
| `sendas.rs` | Per-account send-as alias cache. |
| `settings.rs` | SQLite persistence for the global key/value `settings` table (JSON-encoded values, camelCase keys exactly as the Electron build wrote them). |
| `snoozes.rs` | SQLite persistence for the `snoozes` table: schedule/cancel a thread's snooze wake time, list an account's currently snoozed threads (joined with thread data), count snoozes, and find snoozes across all accounts whose wake time has passed (for the snooze-wake background job). |
| `sync_state.rs` | SQLite persistence for the `sync_state` table, one row per account tracking Gmail sync progress: the latest history ID for incremental sync, and the backfill cursor/completion flag for the initial full-mailbox backfill. |
| `threads.rs` | Core SQLite persistence for synced mail: the `threads` and `messages` tables. |
| `transfers.rs` | SQLite persistence and queue logic for cross-account label/message copy jobs (the `transfers` table): enqueue, claim-next for two connected accounts, mark done/failed with backoff, recover interrupted jobs, dedupe already-copied messages against still-existing target labels, and forget transfers tied to a deleted label. |
| `view_counts.rs` | Aggregates the per-account sidebar view counts (inbox unread, starred, important, snoozed, sent, drafts, archive, spam, trash, all mail, and the category views) by composing queries from threads.rs, snoozes.rs and drafts.rs into a single `ViewCounts` result. |

---

## `crates/google — gn-google`

| File | Description |
|------|-------------|
| `auth/client_config.rs` | Loads the OAuth client credentials (clientId/clientSecret) from the `oauth.client.json` file shipped alongside the app, failing with a descriptive error if the file is missing or malformed. |
| `auth/mod.rs` | Google OAuth and token handling: PKCE, the consent flow and token endpoint, client-config loading, token encryption at rest, the per-account access-token provider and the targeted-reconnect decision logic. |
| `auth/oauth.rs` | Google OAuth 2.0 (PKCE) flow for Gmail account sign-in/reconnect: defines the requested scopes, exchanges an authorization code or refresh token for access tokens via Google's token endpoint, and runs the interactive consent flow through a loopback HTTP listener on 127.0.0.1 (random port) plus the system browser. |
| `auth/pkce.rs` | PKCE (Proof Key for Code Exchange) helpers for the OAuth flow: generates a random code verifier, derives its SHA-256 code challenge, and builds the Google authorization URL used to launch interactive sign-in, optionally pre-selecting an account via `login_hint` so a reconnect skips the chooser. |
| `auth/reconnect.rs` | Targeted account reconnect: re-runs the OAuth consent flow with the broken account's address as `login_hint`, then verifies that the account Google actually signed in as is the one that needed reconnecting. |
| `auth/token_cipher.rs` | Encrypts/decrypts stored refresh tokens at rest. |
| `auth/token_provider.rs` | Per-account access-token provider: caches the current access token in memory, refreshes it from the stored encrypted refresh token when expired (coalescing concurrent refreshes into one in-flight request), and flags the account as needing reconnect, through the `RefreshTokenStore` it is given, when Google reports the refresh token invalid or the blob cannot be decrypted (e.g. |
| `avatar.rs` | Fetches a directory contact's Google-hosted avatar photo (with the account's bearer token) and returns its bytes plus content type as a `gn_core::AvatarImage`, without ever hotlinking a Google URL from the UI. |
| `b64.rs` | Base64 helpers with Node's lenient decoding semantics: both alphabets accepted, padding optional, whitespace and stray characters ignored. |
| `calendar.rs` | Free/busy lookup and the pure slot maths behind the compose "propose times" picker. |
| `drive.rs` | Minimal Drive REST client for the compose "insert from Drive" picker: lists recent files, searches by name, browses folders, and reaches the shared drives the user belongs to, requesting only the fields the picker renders. |
| `error.rs` | The typed error every Google client returns. |
| `gmail/api_types.rs` | Serde shapes mirroring the raw Gmail REST API (messages, threads, labels, drafts, history, and users.settings.* resources). |
| `gmail/client.rs` | Low-level blocking HTTP client for the Gmail REST API. |
| `gmail/mapping.rs` | Maps raw Gmail API message/thread payloads into gn-core's `MessageRow` and `ThreadRow` for storage/display. |
| `gmail/mime.rs` | Builds outgoing RFC 2822 MIME messages from a `ComposePayload` for sending via the Gmail API. |
| `gmail/mod.rs` | Gmail REST layer: the HTTP client, raw API shapes, mapping into gn-core rows, the outgoing MIME builder, and the `users.settings.*` client and service. |
| `gmail/settings_client.rs` | Gmail REST client for the users.settings.* resources (vacation auto-reply, send-as aliases/signature, filters, IMAP/POP, display language, auto-forwarding status). |
| `gmail/settings_service.rs` | Per-account service behind the Gmail-settings surface of the backend. |
| `http.rs` | Thin blocking HTTP layer over `ureq` shared by every Google client: one agent per client with its own global timeout, non-2xx statuses returned as data (not errors), response bodies read fully, and ureq's transport errors folded into `GoogleError`. |
| `lib.rs` | Blocking Google clients for Gmail Native: OAuth + token handling (`auth`), the Gmail REST layer (`gmail`), People directory search, avatar fetch, Drive and Calendar free/busy. |
| `people.rs` | Google People API client for Workspace directory autocomplete: calls people:searchDirectoryPeople with a bearer token and maps the raw response into flat `DirectoryPerson` entries (one per email address) for the compose recipient autocomplete feature. |
| `testutil.rs` | Test-only helpers: a tiny threaded HTTP/1.1 stub server on 127.0.0.1 that records every request and answers from a closure, plus a scripted `TokenSource`. |

---

## `crates/sync — gn-sync`

| File | Description |
|------|-------------|
| `actions.rs` | Server-first single-thread mutation actions (archive, trash, label add/remove, star, spam, mute, important, move, read/unread). |
| `backfill.rs` | Historical mail backfill for a newly connected account. |
| `bulk.rs` | Bulk multi-thread action runner (archive / trash / mark-read) for multi-select in the UI. |
| `client.rs` | The slice of the Gmail REST API the sync engine uses, as one trait. |
| `delta.rs` | Incremental sync via Gmail's history API. |
| `drafts.rs` | Draft lifecycle sync: create/update a Gmail draft from a compose payload (MIME-encoded and sent to the API before the local drafts table is updated), refresh the full local draft list from Gmail, and discard drafts both remotely and locally (tolerating a remote delete failure if the draft is already gone). |
| `inbox.rs` | Thread list fetch/refresh helpers: pull the inbox (metadata-only, reconciling local INBOX membership against threads no longer present in the fetched window), refresh an arbitrary label's thread view, and fetch a single thread's full content (with message bodies) when opened. |
| `label_copy.rs` | Cross-account label copy planning: enumerates every message id under a source-account label (paged), previews how many are new vs. |
| `labels.rs` | Label list sync: fetches the account's full label set from Gmail and replaces the local label table wholesale, skipping the write (and notify) if Gmail returns an empty list to avoid clobbering local state on a transient empty response. |
| `lib.rs` | `gn-sync`: the Gmail Native sync engine, a port of `src/main/sync/*.ts` on top of `gn-store` + `gn-google`. |
| `offline_actions.rs` | Makes thread mutations survive being offline. |
| `search_remote.rs` | Server-side search: runs a raw Gmail search query against the API (rather than the local store), upserts each matching thread's metadata into SQLite as it's fetched, and returns the resulting local thread rows to the caller. |
| `sender.rs` | Outbox sender: drains an account's queued outgoing messages one at a time (`claim_next`), MIME-encodes and sends each via the Gmail API, marks it sent or failed, and cleans up the originating draft (remotely and locally) once a queued reply-to-draft is confirmed sent. |
| `snooze.rs` | Thread snooze feature: snoozing removes INBOX (server-first) and records a wake time locally; unsnoozing restores INBOX and clears the record. |
| `sync_loop.rs` | Top-level sync orchestrator for all connected accounts. |
| `testutil.rs` | Test-only helpers for gn-sync: an in-memory store, the Gmail API fixtures the Electron tests share (`tests/fixtures/*.ts`), a std-only gate for deterministic concurrency tests, a polling `wait_until`, and a recording HTTP stub server (copied from gn-google's test utilities) for tests that drive the real `GmailClient`. |
| `transfer.rs` | Cross-account message transfer worker: drains the queued transfer table one item at a time, fetching each message's raw RFC822 content from its source account and inserting it into the target account under the target label (preserving unread state and the source's CATEGORY_* label, defaulting to CATEGORY_PERSONAL), marking each item done or failed. |

---

## `crates/backend — gn-backend`

| File | Description |
|------|-------------|
| `backend.rs` | [`Backend`]: the `MailBackend` implementation. |
| `backend/tests.rs` | Backend-level tests: the `ipc.ts` handlers' semantics (server-first mutations, offline queueing, broadcasts, caches, reconnect, notifications) against a recording Gmail stub, fake auth/OS/toast collaborators and a real SQLite store. |
| `caches.rs` | In-memory caches the IPC layer kept in module-level maps:  * recipient autocomplete: the full contact aggregate over an account's synced   mail headers is expensive, so it is built once per account and reused across   keystrokes (only re-ranked, never re-scanned). |
| `clients.rs` | Per-account Google client plumbing: one [`AccountTokenProvider`] per account, shared by the Gmail client, the Gmail-settings client and the Drive / Calendar / directory callers, so a single access-token cache backs all of them. |
| `events.rs` | The fan-out behind `MailBackend::subscribe`: every emitted [`BackendEvent`] is cloned to each live subscriber; subscribers whose receiver was dropped are pruned on the next emit. |
| `lib.rs` | `gn-backend`: the Gmail Native backend. |
| `loops.rs` | Scheduling of the two background workers that are not part of the sync loop:  * the **outbox sender**: a periodic safety net every 15 s, plus per-account   wake-ups — `At(deadline)` scheduled by `send` for the end of the undo-send   window (+500 ms), and `Now` for a manual retry; * the **transfer worker**: drains the cross-account transfer queue every 15 s   and whenever something was enqueued.  Both are plain `recv_timeout` loops over a crossbeam channel; the work itself is a callback, so the scheduling is testable without a backend. |
| `notify.rs` | Native notifications for new inbox mail and snooze wake-ups. |
| `options.rs` | Where the backend keeps its data and finds its OAuth client file, plus the seams tests (and embedders) can override. |
| `os.rs` | OS integration (Windows only; every function is a no-op elsewhere): |
| `remote_image.rs` | `fetch_remote_image`: downloads a mail-body `<img>` for the native HTML renderer (the UI never touches the network itself). |
| `shell_mailto.rs` | Converts OS-level `mailto:` links into a [`ComposeSeed`] the composer understands, and extracts a `mailto:` argument from process argv (cold launch and second-instance hand-over; port of `src/main/shell-mailto.ts`). |
| `single_instance.rs` | Single-instance guard (Electron's `requestSingleInstanceLock` + `second-instance`): the first launch owns the app; a later launch (for example the OS invoking us again for a `mailto:` link) hands its argv to the running instance and exits. |
| `testutil.rs` | Test-only helpers for gn-backend: a recording HTTP stub standing in for the Gmail API, fake auth / OS / toast collaborators, and an `Env` that builds a fully wired [`Backend`] in a throwaway data dir. |

---

## `crates/app — gmail-native (UI + binary)`

| File | Description |
|------|-------------|
| `actions.rs` | Thread mutations on `MailApp`, ported from `App.tsx`: optimistic removal (the row fades out while the Gmail call runs; a failure puts it back at its old position and toasts), optimistic in-place patches (read/star/important/labels), the label-delta based Undo toasts, bulk actions, snooze, and the reply/ forward seed builders that hand a `ComposeSeed` to whoever owns the composer. |
| `app.rs` | The root view `MailApp`: owns the whole shell state (accounts, active account, current view, thread page, selection, open thread, settings, loading flags, toast) and talks to the backend.  Every backend call is blocking, so it runs on `cx.background_spawn` and updates this entity when it completes ([`MailApp::run_bg`]). |
| `assets.rs` | The app's gpui asset source: the embedded SVG icons (`icon_data.rs`) first, then the stock gpui-kit asset bundle for anything gpui-component widgets load themselves. |
| `compose/attachments.rs` | Attachments of a draft: reading files from disk into base64 `ComposeAttachment`s, guarding Gmail's 25 MB ceiling and guessing MIME types. |
| `compose/blocks.rs` | The two HTML blocks the composer keeps *outside* the editable Markdown body, and how they travel in a message: the **signature** (`<div data-signature="1">`, the marker the Electron composer used, so drafts written by either build reopen the same way) and the **quoted original** of a forward (`<div data-compose-quoted="1">`). |
| `compose/composer.rs` | One composer (port of `Composer.tsx`): the state and behaviour behind a floating compose window or the inline reply under a conversation. |
| `compose/draft.rs` | The composer's message model, free of any UI: [`Draft`] is a snapshot of everything the user edited (recipients, subject, Markdown body, signature and quoted blocks, attachments, labels, threading headers) and converts to and from the backend's [`ComposeSeed`]/[`ComposePayload`]. |
| `compose/drive_files.rs` | Pure helpers behind the Drive picker's card grid: bucketing files into the date sections the grid renders (Today / Yesterday / Earlier this month / Earlier), recognising folders so they are drilled into rather than inserted, sizing Drive's file-type icon, and the Markdown link inserted for a file. |
| `compose/host.rs` | The composer host: the one overlay view that owns every open composer and the outbox strip.  * **Opening**: `MailAppEvent::Compose` (new mail, reply, forward, a reopened draft, a `mailto:` seed —   the shell turns `BackendEvent::MailtoSeed` into that event) reads the account's cached send-as   aliases and signature on a background thread, then opens a [`ComposerView`]. |
| `compose/html_md.rs` | HTML to Markdown, for the seeds that reach the composer as HTML (a reopened draft, a template, a forwarded message, the signature preview's plain text): the text field edits Markdown, so the HTML is flattened into the subset [`super::markdown::to_html`] understands. |
| `compose/markdown.rs` | Markdown to mail HTML, and the pure text edits behind the formatting toolbar.  The composer edits a plain multi-line text field; formatting is Markdown (`**bold**`, `*italic*`, `~~strike~~`, `[text](url)`, `- ` / `1. |
| `compose/mod.rs` | The composer: a native port of `Composer.tsx`, `RecipientField.tsx`, `RichTextToolbar.tsx` and `components/compose/*`. |
| `compose/outbox.rs` | The outbox strip: the bottom-left stack of dark chips for messages that have not left yet (port of the `outbox.map(..)` block of `App.tsx`). |
| `compose/pickers.rs` | The composer's modal pickers: [`DrivePicker`] (insert a Drive file as a link), [`SlotPicker`] ("propose times" from the calendar's open slots) and [`LayoutPicker`] (built-in and saved templates). Ports of `DrivePicker.tsx`, `TimeSlotPicker.tsx`, `LayoutPicker.tsx`, `TemplatePreview.tsx` and the `ComposeModal.tsx` shell. |
| `compose/recipients.rs` | The composer's To/Cc/Bcc field (port of `RecipientField.tsx`): committed addresses are chips, the text being typed is a single-line input, and a debounced autocomplete dropdown merges local contact history (`suggest_contacts`) with the organisation directory (`search_directory`) through `gn_core::merge_suggestions`, with avatars from `avatar_get`.  * Typing `,` or `;`, pressing Enter (with no suggestion highlighted), leaving the field or pasting a   list commits the typed text as chips; Backspace on an empty input removes the last chip. |
| `compose/slots.rs` | "Propose times": Google Calendar "create event" template links for the slots the user offers, the per-day grouping the picker shows, and the text block inserted into the body. |
| `compose/ui.rs` | Small building blocks shared by the composer views: toolbar buttons, menu rows and surfaces, modal scrim/card, avatar (initials, optional photo) and field rows. |
| `compose/urls.rs` | Normalises and guards user-entered web addresses (insert link, insert photo, Drive links). |
| `compose/view.rs` | Rendering of a [`ComposerView`]: the docked window chrome (minimise / full screen / close), the From / To / Cc / Bcc / Subject rows, attachment chips, the Markdown body with the signature and quoted original under it, the formatting row behind the "Aa" button and the bottom action bar with its popovers (send options, link, emoji, more options with labels). |
| `html_render/mod.rs` | Native mail-body renderer, part 1: the parser. |
| `html_render/parse.rs` | HTML (and plain text) to [`Document`]. |
| `html_render/render.rs` | Native mail-body renderer, part 2: lays a parsed [`Document`] out as gpui elements. |
| `html_render/temp_file.rs` | "Open in browser" fallback: writes a message's HTML to a temp file and opens it with the system default handler, for mail the native renderer cannot do justice to. |
| `html_render/tests.rs` | Unit tests for the HTML-to-tree parser (the element tree the renderer lays out). |
| `i18n.rs` | UI string catalogue: the English and Dutch tables (`i18n_en.rs`, `i18n_nl.rs`, ported 1:1 from `src/renderer/src/i18n/{en,nl}.ts`) plus the runtime lookup. |
| `i18n_en.rs` | English UI strings (canonical locale), generated from `src/renderer/src/i18n/en.ts`. Keys are dotted names; `{name}` placeholders are filled by `i18n::t_args`. |
| `i18n_nl.rs` | Dutch UI strings, generated from `src/renderer/src/i18n/nl.ts`. |
| `icon_data.rs` | Embedded SVG icon data, generated from `src/renderer/src/components/icons.tsx` plus the inline SVGs of the Rail/Sidebar/Reader components. |
| `interactions/cheat_sheet.rs` | The keyboard-shortcut cheat sheet (`ShortcutCheatSheet.tsx`): every binding of the active scheme, with the user's overrides applied, grouped by category and generated from the same tables the router uses so it never drifts. |
| `interactions/confirm.rs` | Two tiny modals standing in for the browser's `confirm()` / `prompt()` the TS app used: a message with Cancel/OK, and a single-line text prompt (label rename, new sublabel). |
| `interactions/ctx_menu.rs` | The generic context menu (port of `ContextMenu.tsx`): actions, checks (optionally with a colour swatch), headers, separators and one level of submenu, opened at the cursor and flipped into the viewport by `gn_core::context_menu`. |
| `interactions/drag.rs` | Drag payloads for the cross-account copy gesture: a thread row or a sidebar label dragged onto an account card of the drop bar. |
| `interactions/label_manager.rs` | User-label management (`LabelManager.tsx` + `LabelColorPicker.tsx`): a create form (name + colour swatch) and the list of user labels with recolour / rename / delete controls. |
| `interactions/label_ops.rs` | Label mutations shared by the label manager, the sidebar label menu and sublabel creation. |
| `interactions/menus.rs` | The thread and label context menus and the `l` label picker: builds the entry lists with `gn_core::thread_menu` / `label_menu`, shows them in the generic [`ContextMenu`], and maps the chosen action onto `MailApp` commands and label mutations. |
| `interactions/mod.rs` | The interaction layer on top of the shell: header search, context menus, modals, keyboard shortcuts, cross-account copy (drop bar, transfer strip) and the multi-account reconnect dialog.  [`install`] wires everything to a `MailApp` before its first frame: it fills the search slot, subscribes to the shell's `MailAppEvent`s, adds the [`Host`] overlay (which paints the one open menu/modal, the drop bar and the transfer strip above the shell) and installs an app-level keystroke interceptor. |
| `interactions/move_to.rs` | The "Move to" quick-filter picker (`MoveToMenu.tsx`, `v` / Ctrl+Shift+V): filters the targets of `gn_core::move_to` as you type, arrow keys move a clamped highlight, Enter or a click picks. |
| `interactions/overlay.rs` | The overlay contract shared by every menu and modal this module shows: a view that renders its own scrim (or transparent click-catcher), emits [`OverlayEvent`]s, and optionally consumes keystrokes (the host forwards them from the app-level keystroke interceptor, so arrow/enter/escape work even while a text input holds focus). |
| `interactions/reconnect.rs` | The blocking reconnect modal for several broken accounts (`ReconnectDialog.tsx`): one row per disconnected account with its own Reconnect button, an inline failure message per row (wrong Google account, aborted consent) that leaves the dialog open, and "Later" to dismiss while the permanent bar stays behind. |
| `interactions/search.rs` | The header search bar (ports `SearchBar.tsx`, `SearchSuggestions.tsx`, `SearchOptions.tsx`).  Typing never touches the message list: it only fills the dropdown below the bar with quick-filter chips and a few local matches (`search_local` with a small limit, debounced, newest request wins). The list is replaced only when the user commits: Enter, the "all results" row or the advanced panel run `search_local` + `search_remote` into `MailApp::show_search_results` (local first, remote merged in when it lands, a capped note when Gmail has more). |
| `interactions/shortcuts.rs` | Keyboard shortcuts: turns a gpui keystroke into a `gn_core::shortcut_engine` input (the TS `handleKeyDown` of `App.tsx`), routes it, and performs the resulting `ShortcutAction` on the `MailApp`. |
| `interactions/snooze.rs` | The snooze picker opened from a row's hover snooze button: the three presets of `gn_core::snooze_presets` (later today, tomorrow, next week) plus a custom date/time entry. |
| `interactions/transfers.rs` | Cross-account copy UI: the confirm-then-transfer flows for a dropped thread or label, the floating drop bar (`DropBar.tsx`) shown while one is dragged, and the transfer status strip (waiting / failed copies with Retry and Discard) that sits above the toast. |
| `interactions/ui.rs` | Small building blocks shared by the menus and modals of this module: the dimmed scrim, the modal card, text/primary buttons and the text input wrapper. |
| `lib.rs` | Gmail Native UI: the GPUI shell (rail, header, sidebar, thread list, reader) over `gn_core::MailBackend`.  [`run`] opens the main window with a [`MailApp`] root view built from an `Arc<dyn MailBackend>`. `MailApp`'s module docs list the extension points other parts of the app plug into (search bar, composer windows, settings screen, context menus, move/label/snooze modals, shortcuts, web panes). |
| `logic.rs` | UI-side presentation logic that has no gpui types, so it is unit-tested: the grouped list rows, the selection state, the sidebar's system-view table and label tree, page/bulk/date strings. |
| `main.rs` | Gmail Native entry point: single-instance guard, the real backend (SQLite + Gmail sync), then the UI. |
| `os/badge.rs` | The taskbar unread badge. |
| `os/front.rs` | Window behaviour: raise the main window on `BackendEvent::FocusWindow` (a notification clicked while `notif_click = focus`) and `BackendEvent::OpenThread` (a notification clicked to open a thread; the shell opens the thread itself). |
| `os/mod.rs` | Windows integration around the GPUI window: the attachment preview modal ([`preview`]), printing ([`print`]), the taskbar unread badge ([`badge`]), notification sounds ([`sound`]), raising the window ([`front`]) and the shared wry/WebView2 plumbing ([`webview`]). |
| `os/preview.rs` | Full-window attachment preview. |
| `os/print.rs` | Printing a conversation. |
| `os/sound.rs` | Notification sounds. |
| `os/webview.rs` | Shared plumbing for the wry (WebView2) child webviews embedded in the GPUI window.  * **Parent handle.** `gpui::Window` implements `raw_window_handle::HasWindowHandle`, so the window's   HWND is read straight from it ([`hwnd_of`]). |
| `panes/mod.rs` | The embedded Google web panes (Chat, Meet, Calendar). |
| `panes/policy.rs` | The security surface of the embedded Google panes: which URLs a pane may navigate to, the federated sign-in ("auth chain") state machine, the Meet meeting-room bounce to the browser, and which permissions each Google origin may hold. |
| `panes/view.rs` | `WebPane`: one embedded Google pane (Chat/Meet/Calendar) as a wry child webview over the pane slot.  The view renders a placeholder `canvas` whose prepaint reports the slot's bounds every frame; the native webview is created lazily on the first such frame and then repositioned to those bounds (so window resizes, sidebar toggles and UI-scale changes all follow) and shown. |
| `reader.rs` | The reading pane: `ReaderView` (thread header, folder chip, labels menu, messages, inline-composer slot) and one `MessageView` per message (sender avatar, date, to/cc details, quoted-text collapse, native HTML body, inline images, attachment chips with save-to-disk, reply/forward buttons). Ported from `ThreadReader.tsx`; the sandboxed iframe is replaced by [`crate::html_render`]. |
| `settings/about.rs` | The About block at the bottom of the App tab: app name, version and the "What's new" changelog parsed from `docs/CHANGELOG.md` (embedded at compile time), newest entry expanded and older ones revealed on demand. |
| `settings/accounts.rs` | The Accounts tab: one row per connected account with an avatar colour picker, a remove button (confirmed inline) and reordering — drag the grip handle with the mouse, or focus it and press ArrowUp/ArrowDown. |
| `settings/app_tab.rs` | The App tab: this desktop app's own preferences — auto-start, default mail client, notification click behaviour, app language, do-not-disturb and quiet hours, the marketing-notification filter, keyboard shortcuts (enable, scheme, "Customize…" which asks the host to open the shortcut editor) and About. |
| `settings/appearance.rs` | The Appearance tab ("Weergave"): every look-and-layout choice — UI scale, theme, accent, list density, reading pane, list/sidebar/reader width, attachment placement, sidebar density, inbox type and which system folders the sidebar shows. |
| `settings/banners.rs` | Small strips shared by the server-backed tabs: `ActiveAccountHeader`, `ReconnectBanner`, the load error strip with Retry, and the "add an account" placeholder (`TabPlaceholder`). |
| `settings/filters.rs` | The Filters & Blocked tab: lists, creates and deletes one account's Gmail filters and its blocked senders (a block is a filter that sends mail from one address to Trash, see `gn_core::filters`). |
| `settings/forwarding.rs` | The Forwarding & POP/IMAP tab: shows one account's read-only auto-forwarding status and lets the user toggle IMAP and POP access. |
| `settings/general.rs` | The General tab: one account's vacation responder, send-as signature and Gmail display language (all server-first through the backend's Gmail-settings calls) plus the client-side undo-send window. |
| `settings/inbox.rs` | The Inbox tab: conversations per page, the auto-load-images switch and the per-account notification controls (mute, unread badge, sound with a preview button). |
| `settings/layout_controls.rs` | Schematic preview thumbnails of the Appearance tab (port of the preview half of `settings/LayoutControls.tsx`): each layout choice carries a tiny drawing of what it does. |
| `settings/mod.rs` | The Settings screen (port of `SettingsView.tsx` and `settings/*`): a full-page tabbed view installed into `MailApp`'s settings slot. |
| `settings/primitives.rs` | Shared building blocks of the Settings screen (port of `settings/primitives.tsx` and the control styles of the TS tabs): `row`/`heading`, the switch `toggle`, the account avatar, pill buttons, the `segmented` control, the preview radio group and a hand-rolled `select` dropdown. |
| `settings/server.rs` | Plumbing shared by the Settings panels: running blocking backend calls off the UI thread, reading the settings account (the active one, else the first), and applying a `Settings` change through `MailApp::update_settings`. |
| `settings/shortcut_editor.rs` | The "Customize shortcuts" modal (port of `ShortcutSettingsModal.tsx`): rebind or disable the shortcuts of the active scheme. |
| `settings/signature.rs` | Signature text <-> HTML. |
| `theme.rs` | Design tokens: the light/dark palette from `index.css` (`--bg`, `--surface`, `--text-1`, ...) as a gpui global, resolved from `Settings` (theme, accent) and the OS appearance. |
| `views/header.rs` | The top header bar (Gmail wordmark, search slot, settings gear, account switcher menu) and the permanent reconnect strip. |
| `views/mod.rs` | Rendering of the shell: `root` composes the layout and the `impl Render for MailApp`; `rail`, `header`, `sidebar`, `thread_list` (toolbar, rows, drafts/snoozed panels) and `toasts` render the individual regions as `impl MailApp` methods; `widgets` holds the shared building blocks. |
| `views/rail.rs` | The 68px full-height app rail: hamburger (collapses the mail sidebar, only while the mail pane is active) plus the Mail/Calendar/Chat/Meet pane switcher. |
| `views/root.rs` | The root layout: rail \| (reconnect bar, header, activity bar, sidebar + main card). |
| `views/sidebar.rs` | The left mail navigation: Compose button, Gmail's system folders with counts, hidden views, and the user-label tree (nesting by `/`). |
| `views/thread_list.rs` | The middle column: list toolbar (select all, refresh, bulk actions, pagination), the grouped thread rows (virtualised `list`, date groups, unread styling, star, multi-select, density) and the bespoke drafts/snoozed panels. |
| `views/toasts.rs` | The toast chip (bottom-left): a dark message with an optional Undo button. |
| `views/widgets.rs` | Small shared building blocks for the shell: SVG icons, round icon buttons, the rotating spinner, the indeterminate activity bar, avatars, checkbox squares and pill buttons. |

---

## Build & config

| File | Description |
|------|-------------|
| `Cargo.toml` | Workspace manifest: members, shared dependency versions, dev profile (dependencies optimised, their debug assertions off so gpui does not require the DirectX debug layer). |
| `crates/*/Cargo.toml` | Per-crate manifests. |
| `oauth.client.json` | OAuth desktop client (gitignored), searched next to the executable, then the working directory. |
