# gmail-native

A **native desktop Gmail client** built directly on the Gmail REST API — no
webview, no embedded gmail.com. The UI is a real React app; a local SQLite
database is the source of truth for what you see, and a background sync engine
keeps it reconciled with Gmail.

Built with **Electron + React + Vite + TypeScript**, with **better-sqlite3** for
local storage and **Tailwind CSS** for styling.

> **Security model:** the React renderer never talks to Google. Only the
> Electron **main** process holds tokens and calls Google APIs; the renderer
> reaches it through a narrow, typed IPC bridge (`preload`). Keep it that way.

---

## Table of contents

- [Quick start](#quick-start)
- [How the app is put together](#how-the-app-is-put-together)
- [Repository layout](#repository-layout)
- [Development](#development)
- [Testing](#testing)
- [Configuration & secrets](#configuration--secrets)
- [Conventions for contributors](#conventions-for-contributors)
- [Documentation map](#documentation-map)
- [Troubleshooting](#troubleshooting)

---

## Quick start

Prerequisites: **Node.js 20+** and npm, plus a Google Cloud project with an
OAuth client (see [Configuration & secrets](#configuration--secrets)).

```bash
npm install

# Create oauth.client.json in the repo root — see docs/SETUP.md for how to obtain these:
#   { "clientId": "…apps.googleusercontent.com", "clientSecret": "GOCSPX-…" }

npm run dev
```

On first launch, sign in with a Google (Workspace) account; the app runs its
initial backfill and then keeps syncing in the background.

---

## How the app is put together

Electron gives us three JavaScript contexts. Understanding which code runs where
is the single most important thing when taking over this codebase:

| Layer | Location | Runs in | Responsibility |
|-------|----------|---------|----------------|
| **Main** | `src/main/` | Node.js (Electron main process) | The backend. OAuth, Gmail REST calls, the SQLite store, the sync engine, notifications, IPC handlers. **Only this layer touches Google and secrets.** |
| **Preload** | `src/preload/` | Isolated bridge | Exposes a single typed `window.gmailNative` API (invoke + subscribe) to the renderer via `contextBridge`. The only channel between UI and backend. |
| **Renderer** | `src/renderer/` | Chromium (sandboxed) | The React UI. Renders mail from data pushed by the backend; issues user actions through the preload bridge. Never calls Google. |
| **Shared** | `src/shared/` | Both | Pure, dependency-light code (types, parsers, formatters, validators) imported by main *and* renderer. **Must not import Electron or renderer modules.** |

The data flow in one sentence: **Gmail ⇄ sync engine ⇄ SQLite ⇄ IPC ⇄ React**.
The UI reads from SQLite (fast, offline-friendly); the sync engine reconciles
SQLite with Gmail and pushes updates up to the UI.

For a complete file-by-file breakdown, see **[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)**.

---

## Repository layout

```
src/
  main/            Electron main process (the backend)
    auth/          Google OAuth (PKCE), token cache & encryption
    gmail/         Gmail REST client, MIME building, API↔local mapping
    google/        People API (directory autocomplete), avatars
    store/         SQLite persistence (db.ts holds the schema migrations)
    sync/          Sync engine: delta/history pulls, backfill, actions, sending, snooze, transfers
    shell/         Embedded Chat/Meet/Calendar web panes
    index.ts       Main entry: window, IPC wiring, background loops
    ipc.ts         All ipcMain handlers
  preload/         The typed contextBridge API (window.gmailNative)
  renderer/        The React UI
    src/
      components/  UI components (mail list, reader, composer, settings, …)
      lib/         Renderer-side helpers (formatting, drag/drop, menus, hooks)
      i18n/        English + Dutch string tables (en.ts / nl.ts)
      api.ts       Renderer wrapper over the preload IPC bridge
      App.tsx      Top-level app shell
  shared/          Pure code shared by main + renderer (types, parsers, validators)

tests/             Vitest unit tests (one file per module/behavior)
docs/              Architecture, setup, changelog, design specs & plans
.claude/skills/    Repo conventions encoded as Claude Code skills
```

Every source file begins with a short header comment saying what it is and what
it does — open any file to orient yourself, or read `docs/ARCHITECTURE.md` for
the map.

---

## Development

| Command | What it does |
|---------|--------------|
| `npm run dev` | Start the app with hot reload (rebuilds `better-sqlite3` for Electron first, via `predev`). |
| `npm run build` | Type-check and build the production bundles into `out/`. |
| `npm test` | Run the Vitest suite (rebuilds `better-sqlite3` for Node first, via `pretest`). |
| `npm run typecheck` | Strict TypeScript check, no emit. |

**Why the rebuild steps?** `better-sqlite3` is a native module. Electron and
Node use different ABIs, so it must be compiled for whichever runtime is about
to load it — hence `predev` rebuilds it for Electron and `pretest` rebuilds it
for Node. If you switch between running the app and running tests and hit a
`NODE_MODULE_VERSION` mismatch, re-run the matching npm script.

The build tooling is **electron-vite** (`electron.vite.config.ts`); the compiled
main entry is `out/main/index.js` (see `package.json`'s `main`).

---

## Testing

Tests live in `tests/`, one file per module or behavior, run with **Vitest**.
The suite is pure/unit-level: Electron and Gmail are stubbed (`tests/electron-stub.ts`,
`tests/fixtures/`), so no network or real accounts are needed.

```bash
npm test                 # whole suite
npx vitest run <file>    # a single test file
npx vitest               # watch mode
```

When you add a feature or fix a bug, add or update the matching test in the same
change (see [Conventions](#conventions-for-contributors)).

---

## Configuration & secrets

The app needs an OAuth client to sign in to Google. All Google Cloud / Workspace
admin steps — enabling APIs, the OAuth consent screen, creating the client,
Pub/Sub for push, and domain-wide delegation for advanced features — are
documented in **[`docs/SETUP.md`](docs/SETUP.md)**.

What that produces and where it goes:

| File / value | Purpose | Committed? |
|--------------|---------|-----------|
| `oauth.client.json` (repo root) | Desktop-app sign-in (`{ clientId, clientSecret }`) | **No — gitignored** |
| Service-account keys (relay, forwarding, delegation) | Server-side backends only | **No — never** |
| Local SQLite DB (`*.db`) | Per-machine cache of your mailbox | **No — gitignored** |

> **Never commit `oauth.client.json`, service-account keys, or `*.db` files.**
> They are already in `.gitignore`; keep them there.

---

## Conventions for contributors

These are encoded as Claude Code skills under `.claude/skills/` so they travel
with the repo:

- **`documenting-files`** — every new source file gets a short header comment
  saying what it is and what it does, plus a line in `docs/ARCHITECTURE.md`.
  This is how the project stays understandable for the next maintainer.
- **`localizing-ui-strings`** — every user-visible string lives in
  `src/renderer/src/i18n/en.ts` **and** `nl.ts`, keyed by a dotted name. No
  hardcoded display text in components (including aria-labels and tooltips).

Additional conventions:

- **Commits** use Conventional Commits, type-only, imperative mood
  (`feat: …`, `fix: …`, `refactor: …`, `docs: …`, `test: …`, `chore: …`).
- **Keep the layer boundaries.** The renderer never imports from `main/`;
  `shared/` never imports Electron or renderer code; only `main/` touches Google.
- **Database migrations are append-only.** Add a new entry to the `MIGRATIONS`
  list in `src/main/store/db.ts`; never edit a shipped migration.
- **Bigger features start from a design doc** in `docs/superpowers/specs/` and a
  plan in `docs/superpowers/plans/`; notable changes are recorded in
  `docs/CHANGELOG.md`.

---

## Documentation map

| Document | What's in it |
|----------|--------------|
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | File-by-file map of the whole codebase, grouped by layer. |
| [`docs/SETUP.md`](docs/SETUP.md) | Google Cloud / Workspace admin setup (APIs, OAuth, Pub/Sub, DWD). |
| [`docs/ADMIN-REQUIREMENTS.md`](docs/ADMIN-REQUIREMENTS.md) | What a Workspace admin must provision for advanced features. |
| [`docs/GMAIL-PARITY.md`](docs/GMAIL-PARITY.md) | Gap register: what Gmail does that we don't yet, with API feasibility and a ranked scope. |
| [`docs/CHANGELOG.md`](docs/CHANGELOG.md) | Notable changes over time. |
| [`docs/superpowers/specs/`](docs/superpowers/specs/) | Design specs for individual features. |
| [`docs/superpowers/plans/`](docs/superpowers/plans/) | Implementation plans for individual features. |

---

## Troubleshooting

| Symptom | Fix |
|---------|-----|
| `NODE_MODULE_VERSION` mismatch loading `better-sqlite3` | Re-run `npm run dev` (rebuilds for Electron) or `npm test` (rebuilds for Node). The two runtimes need different builds of the native module. |
| Sign-in fails / "app not configured" | Check `oauth.client.json` exists in the repo root and matches a valid OAuth client; see `docs/SETUP.md`. |
| Push notifications never arrive | The Pub/Sub topic is missing the Gmail publisher grant — see `docs/SETUP.md` §5. |
| Blank window on Linux/WSL | A known WSLg compositor issue; the app renders fine on native Windows/macOS. |

For deeper Google-side issues, see the troubleshooting table at the bottom of
`docs/SETUP.md`.
