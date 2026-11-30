# Postbox Shell: App Rail (Chat/Meet), Desktop Settings, Dark Mode — Design

Approved 2026-07-13. Builds on `feature/postbox-design` (Postbox reskin,
merge-ready); work lands on a new branch `feature/postbox-shell` stacked on
it. Reference screenshots: Gmail's Mail/Chat/Meet app rail and a "Gmail
Desktop" wrapper app's settings page — mapped, not cloned, onto Postbox's
native architecture.

## Goals

1. A working hamburger button and a Gmail-style app rail with Mail, Chat,
   and Meet built in.
2. Desktop-app settings: auto-start, default mail app, theme, notification
   click behavior, do-not-disturb, quiet hours, About/What's New, per-account
   color and badge controls.
3. Full dark mode (System / Light / Dark).

## Decisions (user-approved)

- **Chat & Meet are embedded web panes.** Google offers no viable native
  path for Chat/Meet; they render Google's own web apps in isolated
  Electron `WebContentsView`s. This deliberately relaxes the v1 "no
  webview" rule for these two panes ONLY — native mail remains the app's
  core and never touches embedded web content.
- **Full dark mode now**, via semantic CSS tokens; native UI only (embedded
  panes follow Google's theming).
- **About = version + changelog only.** No "Check for updates" until the
  app is actually packaged and distributed. No fake buttons.
- **Skipped from the reference screenshot** (deliberate): per-account
  Calendar checkbox (no calendar feature yet — Calendar v3 is a separate
  spec), "Re-detect accounts" (wrapper-app model; our OAuth "Add account"
  flow stays), Save button (Postbox settings apply immediately).

## Architecture

### 1. App rail + hamburger (native renderer)

- Fixed-width rail (~68px) at the window's left edge, full height, native
  React: hamburger button on top, then Mail / Chat / Meet buttons (icon +
  11px label, active state = accent-tinted pill, hover per design
  language). Rail is visible in every pane.
- Layout becomes `[rail][mail app]`; the existing header/sidebar/content
  shift right by the rail width. When Chat or Meet is active the mail UI
  keeps running underneath (no unmount); the embedded pane covers the area
  right of the rail.
- **Hamburger** toggles the mail sidebar (folders/labels) between shown and
  hidden, persisted as `sidebarCollapsed` in the settings store. While
  collapsed, drag-to-label uses the reader's label menu instead (drop
  targets are unavailable — accepted trade-off). Hamburger is disabled
  (visually muted) while Chat/Meet is active.

### 2. Embedded panes (main process)

- One `WebContentsView` per service, created lazily on first activation,
  kept alive after (Chat stays logged in/loaded across switches):
  - Chat: `https://chat.google.com` (falls back to
    `https://mail.google.com/chat/` if Google redirects consumer accounts).
  - Meet: `https://meet.google.com`.
- **Session**: both views share `session.fromPartition('persist:google-web')`
  — one Google web login covers Chat and Meet; cookies persist across app
  restarts. Fully separate from the native mail OAuth tokens.
- **IPC**: renderer → main `shell:setPane('mail'|'chat'|'meet')`; main
  attaches/positions the view (`bounds = window content size minus rail
  width`) or hides it for `mail`. Main re-positions on window resize.
  Main → renderer `shell:paneChanged` keeps the rail's active state in
  sync (e.g. if a future shortcut switches panes).
- **Security/permissions** on the `persist:google-web` session:
  - `setWindowOpenHandler`: same-origin Google auth popups allowed as
    windows; everything else → `shell.openExternal` (default browser).
  - Permission handler: allow `media` (camera/mic) for `meet.google.com`
    only, allow `notifications` for `chat.google.com`/`mail.google.com`
    (gated by DND/quiet hours, see below), deny the rest.
  - `will-navigate` guard: navigation restricted to Google origins
    (accounts.google.com, google.com subdomains); anything else →
    `openExternal`.
- The mail renderer never gains webview/web content access; all embedded
  surface management lives in the main process.

### 3. Settings (extends the existing Settings view + k/v store)

New sections appended to the existing full-pane SettingsView, same visual
grammar (18px rows, hairline separators, toggles/selects per the Postbox
design). All values live in the existing `settings` k/v table — new keys
need no migration. New defaults in `src/shared/settings.ts`:

| Key | Type / values | Default | Effect |
|---|---|---|---|
| `theme` | 'system' \| 'light' \| 'dark' | 'system' | Section 4 |
| `autoStart` | boolean | false | `app.setLoginItemSettings({ openAtLogin })`; no-op guard on Linux/WSL dev |
| `notifClick` | 'open' \| 'focus' | 'open' | notification click opens the thread in-app vs just focuses the window |
| `dnd` | boolean | false | mutes ALL notifications while on |
| `quietHours` | { enabled: boolean, start: 'HH:MM', end: 'HH:MM' } | disabled, 22:00–08:00 | mutes notifications inside the window; overnight wrap supported |
| `sidebarCollapsed` | boolean | false | hamburger state |

- **General**: Start Postbox when I sign in (toggle); Set as default mail
  app (button → `app.setAsDefaultProtocolClient('mailto')`, with detected
  current state shown); Theme select; Notification click select.
- **Default mail app / mailto handling**: single-instance lock; `mailto:`
  URLs arriving via `open-url` / `second-instance` argv are parsed
  (address, `?subject=`, `?body=`, `?cc=`) by a pure `parseMailto()` and
  seed the composer of the active account.
- **Notifications**: DND toggle; Quiet hours toggle + two time inputs.
  A pure `notificationsAllowed(settings, now)` gates the existing
  main-process notification dispatch (on top of per-account mutes) AND the
  embedded panes' web-notification permission checks.
- **About & What's New**: app name + version (from package.json, exposed
  over a trivial IPC or build-time constant); changelog rendered from
  `docs/CHANGELOG.md` (bundled at build via raw import), newest version
  expanded, "Show older versions" reveals the rest. `CHANGELOG.md` format:
  `## <version> — <YYYY-MM-DD>` headings with `### Added/Fixed/Changed`
  bullet groups; parsed by a pure, tested function.
- **Accounts**: one row per account — avatar, name/email, six color
  swatches (sets that account's own avatar color: the header avatar and
  its account-menu row; reader sender avatars stay hash-colored — they
  represent senders, not accounts), Badge
  toggle (exclude the account from unread badge counts and the aggregate
  header badge when off), delete (existing remove flow). "Add account"
  stays in the avatar menu.
- **Accounts store**: new columns `color TEXT` (nullable; null = current
  hash-color behavior) and `badge_enabled INTEGER NOT NULL DEFAULT 1` —
  **migration 5, append-only**.

### 4. Dark mode

- Tokenization pass: replace hardcoded light hexes in components with
  semantic CSS custom properties defined once in `index.css` —
  `--bg`, `--surface`, `--surface-raised`, `--text-1`, `--text-2`,
  `--text-3`, `--hairline`, `--hairline-strong`, `--hover`, plus the
  existing `--accent`/`--accent-soft`. Design-fixed chip/label colors get
  dark-adjusted variants where contrast demands it.
- `[data-theme="dark"]` on `documentElement` carries the dark palette
  (Google-dark-inspired: #202124-family surfaces, #e8eaed text, #5f6368
  hairlines). `theme: system` resolves via `nativeTheme` / `matchMedia`
  with a live listener; a pure `resolveTheme(setting, osPrefersDark)` is
  tested.
- Scrollbars, toasts, compose card, settings view, and empty states are
  part of the pass. Embedded panes are exempt (Google themes itself).

## Testing

- TDD (RED first) for all pure logic: `parseMailto`, `notificationsAllowed`
  (incl. overnight quiet-hours wrap + DND precedence), `resolveTheme`,
  changelog parser, badge-count filtering by `badge_enabled`.
- Store: migration 5 idempotence + defaults; account color/badge
  round-trip.
- Main: notification-gating integrated test at the dispatch seam (existing
  notification tests' pattern).
- Shell/WebContentsView wiring and dark-mode visuals: typecheck + build +
  code review only (node-env vitest, no DOM); GUI verification deferred to
  the user, as with the rest of Postbox.

## Out of scope

- Packaging/installer/auto-update (revisit when distribution exists).
- Calendar integration (separate v3 spec) and the per-account Calendar
  toggle.
- Native Chat/Meet clients; offline behavior of embedded panes.
- Tray icon / OS badge counts (in-app badge only this round).

## Risks

- Google may block embedded sign-in for some account types (bot detection
  on webviews). Mitigation: proper UA string on the partition; if a login
  wall persists, the pane shows a "open in browser" fallback banner —
  fallback path designed in from the start.
- `WebContentsView` bounds management on resize/maximize needs care
  (flicker, z-order over the native UI); keep one code path for bounds.
- Dark-mode tokenization touches nearly every component — mechanical but
  wide; the design-parity pass precedent (Task 8) shows the suite guards
  behavior, and the token layer keeps it reviewable.
- DND gating of web notifications is best-effort (permission checks fire
  at Google's pleasure); native notifications are the guaranteed path.
