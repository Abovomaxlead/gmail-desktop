# Postbox Shell Implementation Plan (app rail, Chat/Meet panes, desktop settings, dark mode)

> **For agentic workers:** REQUIRED SUB-SKILL: Use
> superpowers:subagent-driven-development to implement this plan
> task-by-task. Like the 2026-07-10 Postbox plan, tasks are scoped for
> subagent dispatch with interfaces locked here; the controller expands
> each task to step-by-step TDD detail in its dispatch brief against the
> live codebase.

**Goal:** Working hamburger, Gmail-style Mail/Chat/Meet app rail with
embedded Chat/Meet panes, desktop-app settings (auto-start, default mail
app, theme, notification behavior, DND/quiet hours, About/What's New,
per-account color+badge), and full dark mode.

**Architecture:** Native React rail in the renderer; Chat/Meet as
main-process `WebContentsView`s on a shared `persist:google-web` session,
managed over `shell:*` IPC; settings extend the existing k/v store (no
migration) except account color/badge (migration 5); dark mode via a
semantic CSS-token pass with `[data-theme]`.

**Tech Stack:** Electron ^42 (WebContentsView, nativeTheme), React +
Tailwind v4 arbitrary values, better-sqlite3, vitest (node env).

**Spec:** docs/superpowers/specs/2026-07-13-postbox-shell-design.md
(user-approved; its Decisions section is binding).

**Branch:** `feature/postbox-shell` stacked on `feature/postbox-design`.

## Global Constraints

- Conventional Commits, type-only, no scope, NO trailer of any kind.
- Green before every commit: `npm run typecheck`, `npm run build`,
  `npm test` (baseline 244 passing; never reduce). Judge test failures
  only via `npm test` (ABI rebuild), never bare `npx vitest`.
- Never run `npm run dev` or `electron-rebuild`.
- The MAIL renderer never talks to Google; all embedded-web management
  lives in the main process. Migrations append-only (next is 5).
- TDD (RED first) for every pure function named below.
- Vitest is node-env: no DOM/component tests; keep DOM wiring thin and
  covered by typecheck/build + review.
- Worktree agents: worktrees spawn at a stale base — fast-forward to the
  commit named in your dispatch before starting.

## Locked interfaces (all tasks)

- Settings keys + defaults (extend `src/shared/settings.ts` DEFAULT_SETTINGS):
  `theme: 'system'|'light'|'dark' = 'system'`; `autoStart = false`;
  `notifClick: 'open'|'focus' = 'open'`; `dnd = false`;
  `quietHours: { enabled: boolean; start: string; end: string } =
  { enabled: false, start: '22:00', end: '08:00' }`;
  `sidebarCollapsed = false`.
- Pure fns (exact signatures):
  - `resolveTheme(setting: Settings['theme'], osPrefersDark: boolean): 'light'|'dark'` — src/shared/theme.ts
  - `notificationsAllowed(s: Pick<Settings,'dnd'|'quietHours'>, now: Date): boolean` — src/shared/notifyGate.ts (DND wins; quiet hours support overnight wrap e.g. 22:00–08:00; boundary: start inclusive, end exclusive)
  - `parseMailto(url: string): { to: string; subject?: string; body?: string; cc?: string } | null` — src/shared/mailto.ts (RFC 6068 basics: address, ?subject/&body/&cc, percent-decoding; null on non-mailto)
  - `parseChangelog(md: string): { version: string; date: string; groups: { title: string; items: string[] }[] }[]` — src/shared/changelog.ts (`## <version> — <YYYY-MM-DD>` headings, `### <Group>` bullet groups, newest first as written)
- Shell IPC: renderer→main `shell:setPane` with `'mail'|'chat'|'meet'`;
  main→renderer `shell:paneChanged` same payload. Rail width constant
  `RAIL_WIDTH = 68` exported from src/shared/types.ts.
- Accounts (migration 5): `ALTER TABLE accounts ADD COLUMN color TEXT;`
  and `ALTER TABLE accounts ADD COLUMN badge_enabled INTEGER NOT NULL
  DEFAULT 1;` → AccountRow gains `color: string | null` and
  `badgeEnabled: boolean`. IPC `accounts:setColor(id, color|null)`,
  `accounts:setBadgeEnabled(id, boolean)`.

## Tasks (execution order; ‖ = may run in parallel worktrees)

1. **Theme tokens + dark mode** *(L — foundation, runs ALONE first)* —
   define semantic tokens in index.css `:root` (`--bg`, `--surface`,
   `--surface-raised`, `--text-1`, `--text-2`, `--text-3`, `--hairline`,
   `--hairline-strong`, `--hover`; keep `--accent`/`--accent-soft`);
   tokenization pass replacing hardcoded light hexes across ALL renderer
   components (mechanical; design-fixed chip/label colors keep literals
   but gain dark-adjusted variants where contrast demands);
   `[data-theme="dark"]` palette (#202124-family surfaces, #e8eaed text,
   #5f6368 hairlines, dark scrollbars/toasts); `resolveTheme` + tests;
   `theme` setting key; Theme select row in SettingsView (System/Light/
   Dark); live OS-follow (matchMedia listener when 'system'). Existing
   244-test suite green = behavior unchanged.
2. ‖ **App rail + hamburger** *(M)* — `src/renderer/src/components/Rail.tsx`:
   68px full-height rail (hamburger; Mail/Chat/Meet buttons, icon +
   11px label, accent-tinted active pill); App layout becomes
   [rail][existing app]; active-pane local state + `onSelectPane` calls
   `api.setPane` (IPC stub added to preload/api, no-op handler in main
   until Task 3 replaces it) and subscribes `shell:paneChanged`;
   hamburger toggles `sidebarCollapsed` (persisted; sidebar hidden when
   collapsed; hamburger muted while chat/meet active).
3. ‖ **Embedded panes (main)** *(L)* — `src/main/shell/panes.ts`:
   lazy-created WebContentsViews for chat (`https://chat.google.com`) and
   meet (`https://meet.google.com`) on `session.fromPartition('persist:google-web')`;
   `shell:setPane` handler attaches/positions (bounds = content size minus
   RAIL_WIDTH, reposition on resize/maximize), hides for 'mail';
   setWindowOpenHandler (Google auth popups as windows, else
   shell.openExternal); will-navigate restricted to *.google.com else
   openExternal; permission handler (media → meet.google.com only;
   notifications → chat/mail.google.com through an injectable
   `setNotificationGate(fn: () => boolean)` hook defaulting to allow —
   Task 5 wires `notificationsAllowed` into it at integration, avoiding a
   cross-worktree import; deny rest); login-wall fallback: on did-fail-load or
   accounts.google.com "This browser may not be secure" heuristic, notify
   renderer to show an "Open in browser" banner strip over the pane area.
   Chrome-like UA on the partition. Unit-test the pure bounds fn
   `paneBounds(winW, winH): Rectangle`.
4. ‖ **Settings — General + mailto** *(M)* — General section rows
   (auto-start toggle → `app.setLoginItemSettings`, guarded no-op on
   Linux; "Set as default mail app" button →
   `app.setAsDefaultProtocolClient('mailto')` with current-state check via
   `isDefaultProtocolClient`; notification-click select wired into the
   existing notification click path: 'open' = current open-thread
   behavior, 'focus' = focus window only); single-instance lock +
   `open-url`/`second-instance` mailto handling: `parseMailto` (+tests) →
   composer seed on the active account.
5. ‖ **Settings — Notifications gating** *(M)* — DND toggle + Quiet hours
   row (toggle + two HH:MM inputs); `notificationsAllowed` (+tests: DND
   precedence, overnight wrap, boundaries, disabled); gate the existing
   main-process notification dispatch (existing per-account mutes still
   apply); wire `notificationsAllowed` into Task 3's
   `setNotificationGate` hook (integration-time if Task 3 has landed,
   else the controller wires it at cherry-pick); integrated
   test at the dispatch seam per existing notification tests' pattern.
6. ‖ **About & What's New** *(S)* — `docs/CHANGELOG.md` seeded with 0.2.x
   history (vendor design, reskin, shell); `parseChangelog` (+tests:
   groups, multiple versions, malformed lines skipped); version via
   build-time constant (`import pkg from '../../package.json'` per
   electron-vite support) exposed to renderer; About section UI (name,
   version, newest entry expanded, "Show older versions").
7. ‖ **Accounts section** *(M)* — migration 5 (append-only; +db tests:
   idempotence, user_version 5, defaults); AccountRow `color`/`badgeEnabled`
   + store round-trip tests; `accounts:setColor`/`accounts:setBadgeEnabled`
   IPC; Settings Accounts rows (avatar, name/email, 6 swatches from the
   accent palette + teal/yellow per reference, badge toggle, remove via
   existing flow); avatar color applied to header avatar + account-menu
   rows (null = existing accent/hash behavior); badge filtering: unread
   badge/aggregate counts exclude `badgeEnabled=false` accounts (+test on
   the counts path).
8. **Shell parity + integration pass** *(S — runs LAST, alone)* — audit
   rail/panes/settings/dark palette against the two reference screenshots
   at the value level (rail geometry, settings row grammar), verify every
   settings key round-trips, sweep for hardcoded light hexes that escaped
   Task 1 (grep `#fff`, `#f1f3f4`, `#5f6368` etc. outside the token
   layer), fix drift; then final whole-branch review + fix round.

Parallelism: Task 1 lands first (token layer touches every file others
style against). Then 2‖3‖4‖5‖6‖7 in worktrees (controller integrates
sequentially; App.tsx/SettingsView.tsx conflicts resolved at cherry-pick —
each task keeps its App/SettingsView changes additive). Task 8 last.

## Risks

- Google login-wall on embedded panes: fallback banner is in-scope
  (Task 3), not an afterthought.
- WebContentsView z-order/bounds flicker: single bounds code path,
  reposition on 'resize'+'maximize'+'restore'.
- Task 1's hex sweep is wide: suite guards behavior; Task 8 sweeps
  stragglers.
- SettingsView grows: split sections into
  `src/renderer/src/components/settings/*.tsx` (General, Notifications,
  About, Accounts) as they're added; SettingsView composes them.
