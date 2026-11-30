# gmail-native

A **native desktop Gmail client** built directly on the Gmail REST API — no
webview for mail, no embedded gmail.com. The UI is drawn with **GPUI**
(`gpui-kit`: gpui + gpui-component); a local SQLite database is the source of
truth for what you see, and a background sync engine keeps it reconciled with
Gmail.

Written in **Rust** as a Cargo workspace. Mail bodies are rendered natively
(HTML → GPUI elements); only the embedded Chat/Meet/Calendar panes, attachment
previews of PDF/audio/video, and printing use WebView2 (via `wry`).

> **Security model:** the UI never talks to Google. Only `gn-google` holds tokens
> and calls Google APIs; the UI reaches the backend only through the
> `gn_core::MailBackend` trait. Keep it that way.

---

## Quick start

Prerequisites: **Rust 1.98+** (stable, MSVC toolchain on Windows), the WebView2
runtime (ships with Windows 11), and a Google Cloud OAuth desktop client (see
[Configuration & secrets](#configuration--secrets)).

```bash
# Create oauth.client.json in the repo root — see SETUP.md:
#   { "clientId": "…apps.googleusercontent.com", "clientSecret": "GOCSPX-…" }

cargo run            # debug build of the app (crates/app is the default member)
cargo run --release  # optimised build
```

On first launch, sign in with a Google (Workspace) account; the app runs its
initial backfill and then keeps syncing in the background.

**Coming from the Electron build?** The app opens the same database
(`%APPDATA%/gmail-native/gmail-native.db`), so cached mail, labels and settings
are there at once. Each account must be reconnected once: the Electron build
encrypted refresh tokens with Chromium's safeStorage, which Rust cannot read;
the new tokens are encrypted with Windows DPAPI.

---

## How the app is put together

| Crate | Location | Responsibility |
|-------|----------|----------------|
| **gn-core** | `crates/core` | Domain types, pure logic, and the `MailBackend` trait (the UI/backend contract). No I/O. |
| **gn-store** | `crates/store` | SQLite persistence (rusqlite), append-only migrations shared with the Electron build. |
| **gn-google** | `crates/google` | OAuth (PKCE loopback), DPAPI token cipher, Gmail/People/Drive/Calendar REST clients (blocking `ureq`). **Only crate that touches Google and secrets.** |
| **gn-sync** | `crates/sync` | Sync engine: history deltas, backfill, inbox/label refresh, actions + offline queue, outbox, snooze, transfers. |
| **gn-backend** | `crates/backend` | `Backend`, the `MailBackend` implementation: background threads, notifications, autostart, `mailto:` handler, single instance. |
| **gmail-native** | `crates/app` | The GPUI UI and the `gmail-native` binary. |

The data flow in one sentence: **Gmail ⇄ gn-sync ⇄ SQLite ⇄ MailBackend ⇄ GPUI**.
The UI reads from SQLite through the backend (fast, offline-friendly); the sync
engine reconciles SQLite with Gmail and pushes `BackendEvent`s so views reload.

For a complete file-by-file breakdown, see **[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)**.

---

## Development

| Command | What it does |
|---------|--------------|
| `cargo run` | Build and start the app. |
| `cargo test --workspace` | Run every crate's tests (no network, no real accounts). |
| `cargo test -p <crate>` | One crate's tests, e.g. `-p gn-store`. |
| `cargo clippy --workspace --all-targets` | Lints; the tree is kept warning-free. |
| `cargo build --release` | Optimised build (`target/release/gmail-native.exe`). |

The dev profile optimises dependencies (gpui is unusable unoptimised) and turns
their debug assertions off, because with them on gpui asks for the DirectX debug
layer and window creation fails on machines without it.

Environment variables:

| Variable | Effect |
|----------|--------|
| `RUST_LOG` | Log level for `env_logger` (e.g. `info`, `gn_sync=debug`). |
| `GN_DATA_DIR` | Use another data folder (database, single-instance port file) instead of `%APPDATA%/gmail-native` — handy for testing next to a real install. |

---

## Testing

Each crate has unit tests next to the code (and integration tests under its
`tests/` folder where useful). Gmail is stubbed with a local HTTP server and
SQLite runs in memory, so no network or real accounts are needed.

When you add a feature or fix a bug, add or update the matching test in the same
change (see [Conventions](#conventions-for-contributors)).

---

## Configuration & secrets

All Google Cloud / Workspace admin steps — enabling APIs, the OAuth consent
screen, creating the client, Pub/Sub for push, and domain-wide delegation for
advanced features — are documented in **[`SETUP.md`](SETUP.md)**.

| File / value | Purpose | Committed? |
|--------------|---------|-----------|
| `oauth.client.json` (repo root in dev, next to the exe when installed) | Desktop-app sign-in (`{ clientId, clientSecret }`) | **No — gitignored** |
| Service-account keys (relay, forwarding, delegation) | Server-side backends only | **No — never** |
| Local SQLite DB (`*.db`) | Per-machine cache of your mailbox | **No — gitignored** |

---

## Conventions for contributors

These are encoded as Claude Code skills under `.claude/skills/`:

- **`documenting-files`** — every new source file opens with a `//!` header
  saying what it is and what it does, plus a row in `docs/ARCHITECTURE.md`.
- **`localizing-ui-strings`** — every user-visible string lives in
  `crates/app/src/i18n_en.rs` **and** `i18n_nl.rs`, keyed by a dotted name.

Additional conventions:

- **Commits** use Conventional Commits, type-only, imperative mood.
- **Keep the crate boundaries.** The UI depends on `gn-core` only through
  `MailBackend` (plus `gn-backend` in `main.rs`); `gn-core` does no I/O; only
  `gn-google` touches Google.
- **Database migrations are append-only** (`crates/store/src/db.rs`); never edit
  a shipped migration. The schema stays compatible with the Electron build.
- **Bigger features start from a design doc** in `docs/superpowers/specs/` and a
  plan in `docs/superpowers/plans/`; notable changes go in `docs/CHANGELOG.md`.

---

## Troubleshooting

| Symptom | Fix |
|---------|-----|
| Window fails to open with DXGI `0x887A002D` | A dependency was built with debug assertions; keep the workspace `[profile.dev.package."*"]` settings. |
| Every account says "needs reconnect" after switching from Electron | Expected once: reconnect each account (tokens are re-encrypted with DPAPI). |
| Sign-in fails / "Cannot find oauth.client.json" | Put `oauth.client.json` in the repo root (dev) or next to `gmail-native.exe`; see `SETUP.md`. |
| Chat/Meet/Calendar pane stays blank | Install the Microsoft Edge WebView2 runtime. |
