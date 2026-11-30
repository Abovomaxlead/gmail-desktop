# Postbox Design Implementation Plan (v2.5)

> **Status: PLANNED — not yet executed.** Written from the approved Claude
> Design mockup; execution starts only after the v2 final whole-branch review
> lands and `feature/v2-sync` merges. Tasks below are scoped for
> subagent-driven execution but deliberately not yet expanded to
> step-by-step TDD detail — expand per task at dispatch time against the
> merged codebase.

**Goal:** Reskin and extend gmail-native's renderer to match the "Gmail
interface redesign" mockup (`Gmail.dc.html`, Claude Design project
`204170cb-a5bf-43ac-8cfd-8860ced3434c`) — the app becomes **Postbox**.

**Source of truth:** the design file (local copy to be committed at
`docs/design/Gmail.dc.html` in Task 0). All colors, radii, spacing, and SVG
icons come from it verbatim. Reference render: 1440×900.

**Architecture:** renderer-only except where new features need IPC/store
support (bulk actions, settings persistence, archive view, pagination).
The main-process rule is unchanged: renderer never talks to Google.

## What the design adds vs. today's app (gap analysis)

| Design element | Today | Work |
|---|---|---|
| Header: logo + "Postbox", 720px pill search, Active pill, settings gear, avatar | Title + search + account buttons (Task 21 style) | Restyle + new pieces |
| "Active" status pill | reconnect ⚠ text | Map to `connectionState` (green Active / amber Reconnect) |
| Avatar circle (initial) | Account buttons row | **Account menu**: avatar opens dropdown (accounts + unread, switch, add, mute, reconnect) — multi-account preserved, design shows only the avatar |
| Sidebar: icon nav (Inbox/Starred/Snoozed/Sent/Drafts/**Archive**/Spam/Trash) + counts | Same minus Archive (has All Mail), no per-view counts | Archive = threads with no INBOX/SPAM/TRASH/SENT-only; per-view counts |
| Labels: colored square + count | Color dot, unread count | Swatch style + count semantics |
| Compose button #c2e7ff rounded-16 | Similar (Task 21) | Restyle |
| Toolbar: select-all, refresh, **bulk archive/trash/read/snooze**, page label, prev/next | None of it | **New selection model + bulk IPC + pagination** |
| Thread rows: checkbox, sender, **label chip**, time, subject line, preview + star; **date group headers** (Today/Yesterday/…) | Single-line rows, star, hover actions | New row layout, grouping, chips |
| Reader: subject + folder chip ✕, avatar, sender/email, star/reply, body, **attachment cards**, Reply/Forward pills | Functionally equivalent, plainer | Restyle; folder chip ✕ = remove label |
| **Settings view**: density, reading-pane toggle, accent color, shortcuts toggle, signature | Nothing | New view + persisted settings + signature in composer + keyboard shortcuts |
| Docked compose 500×520, #f2f6fc header | Task 21 dark-header card | Restyle to match |
| Toast (dark, bottom-left) | Task 21 chips | Align exactly |

## Decisions locked by the design file

- Palette: text `#202124`/`#5f6368`/`#80868b`; hairlines `#f1f3f4`/`#dadce0`;
  primary `#0b57d0`; compose `#c2e7ff` on `#001d35`; nav-active `#c2e0fb`
  (hover) with `#d3e3fd`-family bg; unread row bg white vs read `#f2f6fc`
  (from `m.rowBg` logic); toast `#323639`.
- Accents (settings): blue `#0b57d0`, red `#d93025`, green `#188038`,
  purple `#8430ce` → CSS variable `--accent`, Tailwind arbitrary values.
- Label chip palette (fg/bg pairs) per the design's `LABELS` map; map Gmail
  label colors to the nearest design pair, fallback gray.
- Icons: inline SVGs copied from the design (no icon library).
- Density: comfortable/compact = row padding switch (`m.pad`).
- Reading pane: on = grid `minmax(360px,46%) 1fr`; off = list full-width,
  opening a thread swaps the pane (design `paneCols`).

## Tasks (execution order)

0. **Vendor the design + brand rename** — commit `docs/design/Gmail.dc.html`
   (+ reference PNG); rename visible app title to Postbox (window title,
   header wordmark + envelope logo). *(S)*
1. **Design tokens + header** — `index.css` tokens (colors, `--accent`);
   header per design: logo/wordmark, search pill (focus states, clear,
   options button stub), Active pill from connectionState, settings gear
   (opens Task 6 view), avatar **account menu** replacing the account
   button row (switch/add/mute/reconnect inside). *(M — touches
   AccountSwitcher heavily)*
2. **Sidebar restyle + Archive view + counts** — nav rows with design SVGs
   and counts (`unread:counts` extended to per-view counts IPC); Archive
   view: new `listThreadsByLabel` synthetic key `'ARCHIVE'` (no
   INBOX/SPAM/TRASH, has no DRAFT) + sidebar entry replacing All Mail;
   label swatches. *(M — small store/IPC addition + UI)*
3. **Thread list: rows, groups, selection, bulk, pagination** — the big
   one. New row layout (checkbox/sender/chip/time/subject/preview/star),
   date group headers (Today/Yesterday/This week/Earlier — pure fn +
   tests), selection state (`Set<threadId>` in App), select-all toolbar,
   bulk actions IPC (`threads:bulkModify` batching thread ids →
   sequential `threads.modify`/trash server-first + tests), page label +
   prev/next (offset pagination over the store query, page size 50).
   *(L — split into 3a rows/groups, 3b selection+bulk, 3c pagination at
   dispatch time)*
4. **Reader restyle** — subject row + print/open-in-new (omit both
   buttons: YAGNI, not wired in design either — confirm), folder chip
   with ✕ (removes that label, existing setThreadLabels), avatar+sender
   block, body at 56px indent, attachment cards (existing download path),
   Reply/Forward pills. *(M)*
5. **Compose + toast restyle** — docked compose per design (#f2f6fc
   header, borderless fields, Send pill + plane icon, attach, discard);
   keep all v2 behavior (autosave, undo window, forward seeding); dark
   toast bottom-left as the single feedback surface for outbox/transfer
   strips (restyle, keep logic). *(M)*
6. **Settings view + persistence** — new `View` kind `settings` (gear
   opens, Back to inbox closes); new `settings` store (key/value per
   account or global: density, paneRight, shortcuts, accent, signature) +
   IPC get/set; density wired to row padding; accent to `--accent`;
   reading-pane toggle to Task 3's grid; signature appended in
   composer for new mail (below body, `-- ` separator). *(M/L)*
7. **Keyboard shortcuts** (behind the settings toggle) — minimal Gmail
   set: `c` compose, `/` search focus, `j/k` next/prev thread, `e`
   archive, `#` trash, `r` reply, `s` star, `Esc` close. Pure key-router
   with tests; disabled in inputs/contentEditable. *(M)*
8. **Design-parity pass** — side-by-side against the mockup at 1440×900,
   fix drift, then final review + merge. *(S)*

Each task: Conventional Commit, no trailer; typecheck + build + suite
green; server-first for any new mutation; renderer-never-Google.

## Open questions (answer before execution)

1. **Header extras**: Support (?) and Apps (⋮⋮⋮) buttons are inert in the
   mockup — include as visual parity (inert), or omit? Plan default: omit.
2. **Print / open-in-new** in the reader: same question. Plan default: omit
   until asked.
3. **Rename scope**: "Postbox" is UI-only, or also repo/product name
   (package.json name, README)? Plan default: UI-only.
4. **Snoozed/drafts panels**: design shows them as normal list rows; v2
   renders bespoke panels. Plan default: restyle bespoke panels to match
   the row look, don't rebuild.

## Risks

- Task 3 (selection/bulk/pagination) is the only deep-logic task — bulk
  modify must respect the server-first doctrine per thread and surface
  partial failures (reuse the toast).
- Settings persistence adds the first non-mail store table since v2;
  migration 3 must stay append-only.
- Accent theming via CSS vars must not fight Tailwind's compiled classes —
  audit Task 21's hardcoded blues into `var(--accent)` during Task 1.
