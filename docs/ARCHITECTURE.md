# Architecture

A file-by-file map of the codebase, grouped by layer. Read this alongside the
[README](../README.md); every source file also carries its own header comment
saying what it is and what it does.

## The big picture

`gmail-native` is an Electron app with four code layers:

- **`src/main/`** — the backend, running in the Electron **main** process
  (Node.js). It owns OAuth tokens, all Google API calls, the SQLite database,
  the background sync engine, notifications, and the IPC handlers. **This is the
  only layer that touches Google or secrets.**
- **`src/preload/`** — a tiny isolated bridge that exposes one typed
  `window.gmailNative` API to the renderer via `contextBridge`.
- **`src/renderer/`** — the React UI, running sandboxed in Chromium. It reads
  mail from data pushed by the backend and issues user actions through the
  preload bridge. It never calls Google directly.
- **`src/shared/`** — pure, dependency-light code (types, parsers, formatters,
  validators) imported by both main and renderer. It must not import Electron or
  renderer modules.

Data flows: **Gmail ⇄ sync engine ⇄ SQLite ⇄ IPC ⇄ React**. The UI renders from
SQLite (fast, offline-capable); the sync engine reconciles SQLite with Gmail and
pushes updates to the UI.

---

## `src/main` — Electron main process (backend)

### Entry & wiring

| File | Description |
|------|-------------|
| `index.ts` | Electron main entry: single-instance lock, mailto handling, main window, IPC, and background sync/send/transfer loops. |
| `ipc.ts` | Registers all `ipcMain` handlers bridging renderer to backend: accounts, threads, compose, settings, transfers, autocomplete caches. |
| `context.ts` | Defines `AppContext`, the shared bag of main-process dependencies (db, oauth config, cipher, broadcast, syncNow). |
| `autostart.ts` | Applies the open-at-login OS setting via Electron's login-item API; no-op on Linux. |
| `notify.ts` | Builds and shows native OS notifications for new mail / snooze wake-ups, filtering stale/marketing/duplicate mail. |
| `shell-mailto.ts` | Converts OS `mailto:` links into `ComposeSeed` objects and extracts mailto args from argv. |

### `auth/` — Google OAuth & tokens

| File | Description |
|------|-------------|
| `oauth.ts` | Google OAuth2 PKCE flow: scopes, token exchange/refresh, and the loopback-server consent flow. |
| `pkce.ts` | PKCE helpers: code-verifier generation, challenge derivation, and Google auth-URL construction. |
| `client-config.ts` | Loads OAuth client id/secret from `oauth.client.json` shipped with the app. |
| `token-cipher.ts` | Builds a `TokenCipher` using Electron `safeStorage` (OS keychain), with a plaintext fallback when unavailable. |
| `token-provider.ts` | Per-account access-token cache/refresh provider; flags accounts needing reconnect on `invalid_grant`. |

### `gmail/` — Gmail REST client

| File | Description |
|------|-------------|
| `client.ts` | Low-level Gmail REST HTTP client with bearer auth, 401 token-refresh retry, and 429/5xx backoff. |
| `api-types.ts` | TypeScript interfaces mirroring raw Gmail REST API shapes (messages, threads, labels, drafts, history, settings). |
| `mapping.ts` | Maps raw Gmail API message/thread payloads into the app's local `MessageRow`/`ThreadRow` shapes. |
| `mime.ts` | Builds outgoing RFC 2822 MIME messages (multipart/alternative + attachments) for the Gmail send API. |
| `settings-client.ts` | Gmail REST client for `users.settings.*` endpoints (vacation, sendAs, filters, IMAP/POP, language, forwarding). |
| `settings-service.ts` | Main-process service backing `gmailSettings:*` IPC; maps Gmail settings shapes and handles insufficient-scope errors. |

### `google/` — other Google APIs

| File | Description |
|------|-------------|
| `people.ts` | Google People API client for Workspace directory-search autocomplete, mapping results to `DirectoryPerson`. |
| `avatar.ts` | Fetches a directory contact's Google avatar photo and converts it to a `data:` URL for the renderer. |

### `store/` — SQLite persistence

| File | Description |
|------|-------------|
| `db.ts` | SQLite bootstrap and the **append-only** schema migrations list (better-sqlite3), applied via `PRAGMA user_version`. |
| `accounts.ts` | Persistence for the accounts table: connection state, tokens, preferences, ordering, and removal. |
| `threads.ts` | Core read/write layer for synced threads and messages, including label-scoped listing and synthetic views. |
| `labels.ts` | Persistence for labels: sync reconciliation, visibility settings, and per-label thread counts. |
| `drafts.ts` | Persistence for locally cached drafts, including reconciliation with fresh remote snapshots. |
| `outbox.ts` | Send outbox queue: enqueue, undo-window cancel, claim/retry with backoff, crash recovery. |
| `snoozes.ts` | Persistence for thread snoozes: schedule, cancel, list, count, and find due wake-ups. |
| `transfers.ts` | Queue for cross-account label/message copy jobs: enqueue, claim, retry with backoff, dedupe. |
| `contacts.ts` | Derives and ranks contact autocomplete suggestions from locally synced mail headers. |
| `images.ts` | Tracks which senders are approved to auto-load external images. |
| `search.ts` | Translates parsed search queries into FTS5 + SQL lookups over threads/messages (text OR/NOT, cc, filename, label scope, flags, dates). |
| `settings.ts` | Key/value persistence for global app `Settings` plus a per-account signature cache. |
| `sendas.ts` | Per-account send-as alias cache, so the composer's From picker opens instantly and offline. |
| `action-queue.ts` | Queue of thread mutations applied locally but not yet accepted by Gmail: enqueue, claim due, retry with backoff. |
| `sync-state.ts` | Tracks each account's Gmail sync progress (history ID and backfill cursor/state). |
| `view-counts.ts` | Aggregates per-account sidebar view counts (inbox, starred, important, snoozed, sent, drafts, categories, …). |

### `sync/` — the sync engine

| File | Description |
|------|-------------|
| `loop.ts` | Top-level periodic sync orchestrator: snooze wake, offline-action replay, delta+label sync, and backfill pump per connected account. |
| `delta.ts` | Incremental sync via Gmail history API with baseline fallback, label/message deltas, and new-mail detection. |
| `backfill.ts` | Paged historical backfill (last 90 days) for newly connected accounts, with resumable cursor and completion flag. |
| `inbox.ts` | Inbox/label thread-list refresh (metadata-only) and full-thread fetch on open, with INBOX reconciliation. |
| `labels.ts` | Full label-list sync from Gmail, replacing the local label table (skips write on empty response). |
| `actions.ts` | Server-first single-thread mutations (archive, trash/untrash, label add/remove, star, spam, mute, move, read state). |
| `bulk.ts` | Bulk multi-thread archive/trash/mark-read runner built on the single-thread actions, collecting per-thread failures. |
| `drafts.ts` | Draft lifecycle sync: create/update, full refresh from Gmail, and remote+local discard. |
| `sender.ts` | Outbox sender loop: drains queued outgoing messages, sends via Gmail API, marks sent/failed, cleans up drafts. |
| `snooze.ts` | Thread snooze feature: snooze/unsnooze via INBOX label toggling, plus polling to wake due snoozes. |
| `search-remote.ts` | Server-side Gmail search that pages through results, upserts matching thread metadata locally, and reports whether the result set was capped. |
| `offline-actions.ts` | Runs a thread mutation server-first and queues it locally when the failure is transport (offline/429/5xx); replays the queue. |
| `label-copy.ts` | Cross-account label copy planning: enumerates source messages, previews already-copied counts, resolves/creates target label. |
| `transfer.ts` | Cross-account message transfer worker that copies raw messages between accounts, queued by `label-copy.ts`. |

### `shell/` — embedded web panes

| File | Description |
|------|-------------|
| `panes.ts` | Manages embedded Chat/Meet/Calendar `WebContentsView`s with navigation/permission policy isolated from mail. |

---

## `src/preload` — the IPC bridge

| File | Description |
|------|-------------|
| `index.ts` | Electron preload script exposing the typed `window.gmailNative` IPC bridge (invoke + pushed-event subscriptions). |

---

## `src/renderer` — the React UI

### Entry & shell

| File | Description |
|------|-------------|
| `index.html` | Renderer HTML entry; mounts the React app into `#root`. |
| `src/main.tsx` | Renderer entry point; mounts the root `App` in `React.StrictMode`. |
| `src/App.tsx` | Root component; owns app state and orchestrates mail data, view routing, shortcuts, and IPC calls via `api.ts`. |
| `src/api.ts` | Typed IPC bridge wrapping the `window.gmailNative` preload surface; the renderer's sole channel to the main process. |
| `src/index.css` | Global stylesheet: pulls in Tailwind and defines light/dark design tokens as CSS custom properties. |
| `src/vite-env.d.ts` | Ambient Vite client type declarations for the renderer build (no runtime code). |

### `components/` — UI components

| File | Description |
|------|-------------|
| `AccountSwitcher.tsx` | Header bar with logo, search slot, settings button, and the account-avatar switcher/add/mute menu. |
| `Rail.tsx` | Leftmost app rail: sidebar collapse toggle plus Mail/Calendar/Chat/Meet pane switcher. |
| `Sidebar.tsx` | Left mail navigation: Compose button, system folders with counts, and the user-label tree. |
| `ListToolbar.tsx` | Toolbar above the thread list: select-all, refresh, bulk actions, and pagination controls. |
| `ThreadList.tsx` | Middle-column thread list with date grouping, multi-select, drag-copy, and row context menu. |
| `ThreadReader.tsx` | Right-pane thread/message reader rendering sandboxed message bodies (quoted history collapsed behind a toggle) plus reply/forward/label controls and the inline-reply composer slot. |
| `Spinner.tsx` | Shared loading visuals: rotating spinner, centred loading placeholder block, and the shell's indeterminate activity bar. |
| `Composer.tsx` | Compose surface — a floating window, or inline in the conversation when replying — with from/to/cc/subject/body fields, attachments (picker, drag & drop, paste, size-checked), autosaved drafts, and send/discard. |
| `RecipientField.tsx` | Composer To/Cc input with debounced contact-history and directory autocomplete dropdown. |
| `RichTextToolbar.tsx` | Reusable `execCommand`-driven formatting toolbar for a `contentEditable` surface. |
| `SearchBar.tsx` | Header search input: typing fills the dropdown only (the list is untouched), Enter or the "all results" row runs the local + remote search, plus clear and the options-panel toggle. |
| `SearchSuggestions.tsx` | Dropdown under the search bar: quick-filter chips, local thread matches, and the "all search results" row. |
| `SearchOptions.tsx` | Advanced search panel behind the options button: from/to/subject, include/exclude words, flags, date range and folder scope, assembled into a query. |
| `AttachmentPreview.tsx` | Full-screen modal for previewing image/PDF/audio/video/text attachments fetched over IPC. |
| `LabelManager.tsx` | User-label create/rename/recolor/delete UI, as an embeddable body and a modal wrapper. |
| `MoveToMenu.tsx` | Modal filterable "Move to" picker for relocating a thread to a folder or label. |
| `ContextMenu.tsx` | Generic reusable right-click context menu with actions, checks, separators, and one-level submenus. |
| `DropBar.tsx` | Floating drop-target bar shown while dragging a thread/label, for cross-account copy. |
| `SettingsView.tsx` | Tabbed Settings screen that dispatches to per-tab subcomponents under `components/settings/`. |
| `ShortcutCheatSheet.tsx` | Modal listing all keyboard-shortcut bindings for the active scheme. |
| `ShortcutSettingsModal.tsx` | Modal editor for rebinding/disabling keyboard shortcuts, with conflict detection. |
| `AboutSection.tsx` | Settings › App "About" panel showing app version and a changelog parsed from `docs/CHANGELOG.md`. |
| `icons.tsx` | Shared inline-SVG icon set used across the renderer. |

### `components/settings/` — the Settings screen

| File | Description |
|------|-------------|
| `AccountsTab.tsx` | Accounts tab: account rows with avatar color picker, remove, and drag/keyboard reordering. |
| `AppearanceTab.tsx` | Appearance tab: list density, theme, and accent-color pickers. |
| `AppTab.tsx` | App tab: auto-start, default mail client, notification behavior, quiet hours, shortcuts, About. |
| `InboxTab.tsx` / `InboxPanel.tsx` | Inbox tab + panel: reading pane, page size, auto-load-images, and per-account notification controls. |
| `GeneralTab.tsx` / `GeneralSettingsPanel.tsx` | General tab + panel: vacation responder, signature, display language, undo-send window (per account). |
| `FiltersTab.tsx` / `FiltersPanel.tsx` | Filters & Blocked tab + panel: manage one account's Gmail filters/blocked senders via IPC. |
| `ForwardingTab.tsx` / `ForwardingPanel.tsx` | Forwarding tab + panel: forwarding status and IMAP/POP toggles for one account. |
| `LabelsTab.tsx` | Labels tab: embeds the shared label manager for create/rename/recolor/delete. |
| `SignatureEditor.tsx` | WYSIWYG `contentEditable` editor for a Gmail send-as signature with sanitization and character count. |
| `ActiveAccountHeader.tsx` | Small shared header for server-backed settings tabs stating which account's settings are shown. |
| `ReconnectBanner.tsx` | Banner shown in a settings tab when the account lacks a required Gmail scope. |
| `TabPlaceholder.tsx` | Neutral empty-state placeholder for settings tabs whose content isn't built yet. |
| `primitives.tsx` | Shared Settings UI primitives (Row, Toggle, SectionHeading, AccountAvatar, style helpers). |

### `lib/` — renderer helpers

| File | Description |
|------|-------------|
| `useTheme.ts` | React hook that applies and live-updates the light/dark/system theme by stamping `data-theme` on the DOM. |
| `usePending.ts` | Hooks behind the loading indicators: in-flight promise counter and the flicker-free delayed-visibility flag. |
| `loadingState.ts` | Pure helpers deciding spinner-vs-empty placeholders and folding the in-flight sources into one busy signal. |
| `shortcuts.ts` | Pure keyboard-shortcut engine: per-scheme (gmail/outlook) binding tables and routing/cheat-sheet/customization logic. |
| `selection.ts` | Pure reducer for thread-list toggle/range multi-select plus bulk select-where helpers. |
| `searchQuery.ts` | Search-query helpers: chip token toggling plus field↔query conversion for the advanced search panel. |
| `dateGroups.ts` | Classifies and partitions thread-list items into Today/Yesterday/This week/Earlier groups. |
| `contextMenu.ts` | Generic context-menu data model plus viewport-clamped positioning and keyboard-nav helpers. |
| `threadMenu.ts` | Builds a thread row's context menu (reply/archive/trash/read/important/snooze/move/label/mute/search-from-sender). |
| `labelMenu.ts` | Builds the sidebar label's right-click context menu (color, visibility, edit/delete/sublabel, share). |
| `moveTo.ts` | Pure data layer computing valid "Move to" targets for a thread, with query filtering and arrow-key nav. |
| `dropTargets.ts` | Computes which connected accounts a dragged thread can be copied to. |
| `labelDrag.ts` | Defines the custom drag MIME type and (de)serializes label drag-and-drop payloads. |
| `mergeSuggestions.ts` | Merges local mail-history and org-directory recipient suggestions into one ranked, deduped list. |
| `hashColor.ts` | Deterministically hashes a sender string to a stable avatar background color. |
| `labelColor.ts` | Maps arbitrary Gmail label hex colors to the nearest pair in the app's fixed chip palette. |
| `badge.ts` | Renders the OS taskbar overlay icon (red circle with unread count, capped "99+") as a PNG data URL. |
| `unreadBadge.ts` | Aggregates per-account unread counts and formats the capped badge total string. |
| `connectionPill.ts` | (Disabled) helper intended to aggregate account connection states into a header status pill. |
| `folderChip.ts` | Resolves the reader's folder-chip label/removability from the current view or thread's labels. |
| `attachmentLabel.ts` | Formats the localized "N attachment(s)" label shown above attachment cards. |
| `formatSize.ts` | Formats attachment byte sizes into localized human-readable strings. |
| `previewKind.ts` | Classifies an attachment's preview renderer (image/pdf/text/audio/video) from MIME/extension. |
| `download.ts` | Saves a Blob to disk via a temporary anchor; fetches attachment bytes over IPC first. |
| `printDocument.ts` | Builds the sanitized printable HTML document for an open conversation. |
| `signatureLink.ts` | Validates and normalizes URLs typed into the signature editor's link prompt (http/https only). |
| `snoozePresets.ts` | Computes the Later today/Tomorrow/Next week snooze presets and their timestamps. |
| `refreshKind.ts` | Decides whether the current view refreshes remotely against Gmail or reloads local-only. |
| `undoSend.ts` | Determines which pending outbox entry the undo-send shortcut would currently cancel. |
| `sound.ts` | Plays short synthesized notification tones via the Web Audio API, keyed by notify sound id. |

### `i18n/` — localization

| File | Description |
|------|-------------|
| `en.ts` | Canonical English string table keyed by dotted names; source of truth for parity. |
| `nl.ts` | Dutch string table mirroring `en.ts`'s exact key set. |
| `index.ts` | i18n runtime: resolves keys against current locale, interpolates placeholders, exposes `t` and reactive `useT`. |

---

## `src/shared` — pure code shared by main + renderer

> These modules must not import Electron or renderer code — they run on both sides.

| File | Description |
|------|-------------|
| `types.ts` | Central shared domain types (accounts, threads, messages, labels, drafts, settings) exchanged over IPC. |
| `settings.ts` | App `Settings` type, defaults, accent palette, density padding, and signature append/fallback logic. |
| `search.ts` | Tokenizes and parses Gmail-style local search queries (`from:`/`to:`/`cc:`/`subject:`, `label:`/`in:`/`category:`, `filename:`, `is:`, `has:`, absolute and relative dates, `-` negation, `OR`). |
| `address.ts` | RFC 5322 helpers for display name, bare email, and comma-splitting an address string. |
| `addressList.ts` | Quote-aware address-list parser that splits a header into `{name,email}` entries, dropping invalid ones. |
| `reply.ts` | Builds reply/reply-all seeds (from/to/cc/subject/threading headers) and payload-to-seed conversion. |
| `sendAs.ts` | Send-as alias model and pure selection logic: sendable aliases, the default From, and the alias a reply goes out from. |
| `undo.ts` | Inverts the label mutation an action applied, so archive/spam/mute/move/label/star can be undone from the toast. |
| `quotedText.ts` | Splits a body into the sender's text and the quoted history below it, for the reader's collapse toggle. |
| `attachmentLimits.ts` | Gmail's 25 MB outgoing limit and the byte arithmetic that keeps a draft under it. |
| `forward.ts` | Builds the compose seed for forwarding a message, prefixing subject and quoting the original. |
| `mailto.ts` | RFC 6068 `mailto:` URL parser extracting to/subject/body/cc. |
| `html.ts` | Regex-based HTML sanitizer stripping scripts/handlers/unsafe `src` before mail HTML is injected. |
| `filters.ts` | Pure helpers rendering Gmail filters as human-readable text and mapping block-address ↔ filter. |
| `labelColors.ts` | Gmail's fixed label-color palette and lookup resolving a saved bg color to its bg/text pair. |
| `notifyGate.ts` | Decides whether a fresh-mail notification should fire given DND and quiet-hours settings. |
| `scope.ts` | Per-account Gmail settings-scope state and typed `ScopeError`/unavailable results plus 403 detection. |
| `shortcuts.ts` | Shared keyboard-shortcut types: action catalog, key-chord shape, and per-scheme override maps. |
| `sound.ts` | Built-in notification-sound identities and a type guard (sounds synthesized in the renderer). |
| `theme.ts` | Resolves the persisted theme setting ('system'/'light'/'dark') to a concrete light/dark theme. |
| `vacation.ts` | Pure pre-flight validation for the vacation auto-responder before saving to the server. |
| `changelog.ts` | Parses `docs/CHANGELOG.md`-shaped markdown into structured version/date/grouped-bullet entries. |
| `version.ts` | Exposes the app version from `package.json` as a build-time constant. |

---

## Build & test config

| File | Description |
|------|-------------|
| `electron.vite.config.ts` | electron-vite build config for main/preload/renderer targets (externalize deps, React, Tailwind). |
| `vitest.config.mts` | Vitest config running unit tests in Node with an electron-module test stub alias. |
| `tsconfig.json` | TypeScript compiler configuration. |
| `package.json` | Scripts (`dev`/`build`/`test`/`typecheck`) and dependencies. |

---

## `tests/` — Vitest unit tests

One file per module or behavior. Electron and Gmail are stubbed, so no network
or real accounts are needed.

| File | Description |
|------|-------------|
| `electron-stub.ts` | Test helper: fake `shell`, `safeStorage`, `Notification`, `BrowserWindow`. |
| `fixtures/thread-full.ts` | Test fixture: a full thread with messages (multipart MIME with headers, text, HTML). |
| `fixtures/thread-metadata.ts` | Test fixture: a minimal Gmail API thread-metadata response. |
| `accounts.test.ts` | Account store — upsert, get, remove, reorder, connection state. |
| `db.test.ts` | Database init — table creation, idempotent migrations, FK checks. |
| `threads-store.test.ts` | Threads store operations. |
| `labels-store.test.ts` | Labels store — replace, update, remove, counts. |
| `label-visibility-store.test.ts` | Label visibility settings — defaults and persistence. |
| `drafts.test.ts` | Draft management — local create/update and remote refresh. |
| `outbox.test.ts` | Send outbox queue behavior. |
| `contacts-store.test.ts` | Contacts store — aggregates unique emails with counts. |
| `images-store.test.ts` | External-image allowances store (per account/sender). |
| `search-store.test.ts` | Local search store queries. |
| `settings-store.test.ts` | Settings store persistence. |
| `view-counts.test.ts` | Sidebar view-count aggregation. |
| `transfers.test.ts` / `transfers-dedupe.test.ts` | Cross-account transfer queue and dedupe. |
| `delta-sync.test.ts` | Delta sync — baseline from historyId and history API. |
| `inbox-sync.test.ts` | Inbox sync — fetch inbox threads and update the database. |
| `labels-sync.test.ts` | Label sync — skips replace on empty client response. |
| `backfill.test.ts` | Backfill — fetch and store history with pagination. |
| `actions.test.ts` | Thread actions — archive, move, mute, read, star, trash, spam, label ops. |
| `bulk.test.ts` | Bulk thread modifications. |
| `label-copy.test.ts` | Cross-account label copy planning. |
| `sync-loop.test.ts` | Sync loop orchestration. |
| `snooze.test.ts` / `snooze-presets.test.ts` | Snooze scheduling and preset computation. |
| `sender.test.ts` | Outbox sender loop. |
| `search-remote.test.ts` | Remote Gmail search + local upsert. |
| `gmail-client.test.ts` | Gmail API client retry/backoff. |
| `gmail-list-messages.test.ts` | Gmail `listMessages` parameter handling. |
| `mapping.test.ts` | Gmail API → local mapping. |
| `mime.test.ts` | Outgoing MIME message building. |
| `oauth.test.ts` / `pkce.test.ts` | OAuth flow and PKCE helpers. |
| `token-provider.test.ts` | Access-token cache/refresh and reconnect flagging. |
| `settings-client.test.ts` / `settings-pure.test.ts` | Gmail settings client and pure settings logic. |
| `scope-insufficient.test.ts` | Insufficient-scope (403) detection. |
| `people-directory.test.ts` | People API directory autocomplete. |
| `avatar.test.ts` | Avatar URL validation. |
| `notify.test.ts` / `notify-gate.test.ts` | Notification building and DND/quiet-hours gating. |
| `panes.test.ts` | Embedded web-pane policy. |
| `shell-mailto.test.ts` / `mailto.test.ts` | `mailto:` argv extraction and URL parsing. |
| `address.test.ts` / `address-list.test.ts` | Address parsing and list splitting. |
| `reply.test.ts` / `forward.test.ts` | Reply/forward seed building, incl. alias-aware From and recipient exclusion. |
| `send-as.test.ts` | Pure send-as alias logic: sendable ordering, default alias, reply alias, lookup. |
| `send-as-service.test.ts` | `listSendAs` mapping (verification → sendable) and the per-account alias cache. |
| `undo-delta.test.ts` | Inverting an action's label delta without inventing label state. |
| `quoted-text.test.ts` | Quoted-history detection in HTML and plain-text bodies. |
| `attachment-limits.test.ts` | Base64 size arithmetic and the outgoing 25 MB limit check. |
| `offline-actions.test.ts` | Transport-vs-rejection classification, apply-and-queue while offline, and ordered replay. |
| `html.test.ts` | HTML sanitization. |
| `filters.test.ts` | Filter description and validation. |
| `search-parser.test.ts` | Search-query parsing. |
| `search-query.test.ts` | Search chip toggling and advanced-panel field↔query conversion. |
| `changelog.test.ts` | Changelog markdown parsing. |
| `theme.test.ts` | Theme resolution. |
| `sound.test.ts` | Notification-sound identities. |
| `vacation-validate.test.ts` | Vacation-responder validation. |
| `label-color.test.ts` / `label-colors.test.ts` | Label color mapping and palette. |
| `hash-color.test.ts` | Deterministic avatar color hashing. |
| `date-groups.test.ts` | Date-group classification. |
| `format-size.test.ts` | Byte-size formatting. |
| `attachment-label.test.ts` | Attachment-count label formatting. |
| `preview-kind.test.ts` | Attachment preview-kind classification. |
| `print-document.test.ts` | Printable-document HTML building. |
| `folder-chip.test.ts` | Folder-chip label resolution. |
| `move-to.test.ts` | "Move to" target computation. |
| `selection.test.ts` | Thread-list multi-select reducer. |
| `drop-targets.test.ts` | Cross-account drop-target filtering. |
| `label-drag.test.ts` | Label drag payload round-trip. |
| `label-menu.test.ts` / `thread-menu.test.ts` | Context-menu construction. |
| `context-menu-nav.test.ts` / `context-menu-position.test.ts` | Context-menu keyboard nav and positioning. |
| `account-switcher-drag.test.ts` | AccountSwitcher drag detection. |
| `connection-pill.test.ts` | Connection-status aggregation. |
| `merge-suggestions.test.ts` | Recipient-suggestion merge. |
| `signature-link.test.ts` / `signature-source.test.ts` | Signature link validation and source resolution. |
| `undo-send.test.ts` | Undo-send target selection. |
| `unread-badge.test.ts` | Unread badge aggregation/formatting. |
| `clamp-page.test.ts` | Pagination page clamping. |
| `refresh-kind.test.ts` | Remote-vs-local refresh decision. |
| `shortcuts.test.ts`, `shortcuts-outlook.test.ts`, `shortcuts-wave3.test.ts`, `shortcut-chords.test.ts`, `shortcut-sequences.test.ts`, `shortcut-guards.test.ts`, `shortcut-overrides.test.ts`, `shortcut-editable-rows.test.ts`, `shortcut-prefix-collision.test.ts`, `shortcut-cheatsheet.test.ts` | The keyboard-shortcut engine: per-scheme bindings, chords/sequences, guards, overrides, editing, conflict detection, and cheat sheet. |
| `smoke.test.ts` | Smoke test. |
