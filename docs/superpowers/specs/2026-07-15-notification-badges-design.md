# Notification badges & per-account sound — Design

**Date:** 2026-07-15
**Branch:** `feature/notification-badges`

## Goal

Make notification badges actually work and give each account its own sound:

1. **OS taskbar badge** — show, on the app's taskbar icon, the total number of unread
   Inbox conversations across all accounts that have "Badge" enabled.
2. **Consolidate notification settings** — move the per-account "Badge" toggle out of the
   Accounts tab into the Inbox tab, next to the existing Mute toggle, so there is one clear
   place to manage notifications.
3. **Per-account sound** — each account can pick its own notification sound (from a small
   built-in set) or turn sound off, with a preview button.

## Decisions (confirmed with user)

- Taskbar badge shows a **single total** = sum of unread Inbox conversations across accounts
  where `badgeEnabled` is on. Per-account numbers stay visible **in-app** (as today).
- The badge counts **unread conversations in the Inbox** (the existing `inboxUnreadCount`
  semantics: `unread=1` AND thread has the `INBOX` label). Other labels/archived do not count.
- Sound is a **built-in list + "Off"**, chosen per account, with a preview (▶) button.
- Sounds are **synthesized tones** (Web Audio API) — no bundled audio files, no licensing.
- Badge and sound **respect DND / quiet hours**: sound only plays when a notification is
  actually allowed to fire (main gates via `notificationsAllowed` and per-account mute).
  The badge itself is silent and always reflects the current total.

## Current state (baseline)

- **No OS taskbar/dock badge exists.** Only an in-app aggregate number in `AccountSwitcher`.
  - `src/renderer/src/lib/unreadBadge.ts` — `aggregateUnreadBadge(accounts, counts)` sums
    per-account unread but skips accounts where `badgeEnabled === false`.
  - Consumed in `src/renderer/src/components/AccountSwitcher.tsx`.
- **Notifications** — `src/main/notify.ts` (`selectNotifications`, `createNotifier`), wired in
  `src/main/index.ts` (~lines 136–153) from the sync loop's `onNewMail`. Per-account muting via
  `account.notificationsMuted`. Notification currently uses the OS default sound.
- **"Badge" toggle** — lives in `src/renderer/src/components/settings/AccountsTab.tsx`
  (`AccountSettingsRow`), persisted to `accounts.badge_enabled` column.
- **Inbox tab** — `src/renderer/src/components/settings/InboxPanel.tsx` already has a
  "Notifications by account" section rendering a per-account **Mute** checkbox
  (`account.notificationsMuted`).
- **Sound** — none. No assets, no playback.
- **Per-account settings** are real columns on the `accounts` table
  (`notifications_muted`, `color`, `badge_enabled`, `sort_order`), added by migrations in
  `src/main/store/db.ts`; mapped in `src/main/store/accounts.ts` (`RawAccount`,
  `ACCOUNT_COLUMNS`, `toAccount`, setters); typed in `AccountRow` (`src/shared/types.ts`);
  reached via IPC in `src/main/ipc.ts` and `src/renderer/src/api.ts`.
- **Unread source** — `inboxUnreadCount(db, accountId)` in `src/main/store/threads.ts`,
  exposed via `unread:counts` IPC and `api.unreadCounts()`.

## Design

### Part 1 — OS taskbar badge

Reuse the renderer's existing total. The renderer already recomputes `aggregateUnreadBadge`
reactively whenever `accounts` or `unreadCounts` change.

- **Renderer:** when the badge total changes, draw a small overlay icon (the number inside a
  colored circle; ">99" shown as `99+`, `0` = no icon) onto an offscreen `<canvas>`, export a
  `dataURL`, and send `{ count, dataUrl }` to main via a new IPC (`badge:set`). When count is
  0, send `{ count: 0, dataUrl: null }`.
- **Main:** new IPC handler in `src/main/ipc.ts`:
  - `app.setBadgeCount(count)` — effective on macOS/Linux, no-op on Windows (harmless).
  - On Windows: `win.setOverlayIcon(image, description)` where `image` is
    `nativeImage.createFromDataURL(dataUrl)` (or clear with `null` when count is 0).
    `description` = accessible text like `"N unread"`.
- Single source of truth for the number stays the existing `aggregateUnreadBadge` (respecting
  `badgeEnabled`). No duplicate count logic in main.

### Part 2 — Consolidate notification settings into the Inbox tab

- Move the **Badge** toggle from `AccountsTab` into the "Notifications by account" section of
  `InboxPanel`. Each account row there gets: **Mute** (existing), **Badge**, **Sound**
  (dropdown + ▶ preview).
- Remove the Badge checkbox from `AccountsTab`; keep color swatches + delete there.
- Existing callbacks (`onSetAccountBadgeEnabled`, `onSetMuted`) are reused; only the rendering
  location moves. Wire the badge callback through to `InboxPanel` where needed.
- All new/moved labels get i18n keys in **both** `src/renderer/src/i18n/en.ts` and `nl.ts`.

### Part 3 — Per-account sound

- **Persistence:** new column `notify_sound TEXT` on `accounts` (migration in `db.ts`,
  default `'chime'`). Value is a sound id from the built-in set, or `'none'` for off.
  Update `RawAccount`, `ACCOUNT_COLUMNS`, `toAccount`, add `setNotifySound` setter in
  `accounts.ts`; add `notifySound` to `AccountRow`; add IPC handler
  (`accounts:setNotifySound`) and `api.setNotifySound(...)`.
- **Sound library:** a shared module defining the built-in set — id, label (i18n), and a
  synth recipe (Web Audio: oscillator type, frequency/-ies, envelope, duration). Initial set:
  `chime`, `ding`, `pop`, plus `none`. A `playSound(id)` helper in the renderer builds an
  `AudioContext` on demand and plays the recipe.
- **Playback trigger:** notifications become `silent: true` in `notify.ts` (suppress OS default
  sound). When main fires a notification for an account, it sends an IPC to the renderer
  (`notification:sound`) with the account's `notifySound` id; the renderer calls `playSound`.
  Because main only fires when `notificationsAllowed` is true and the account isn't muted,
  DND/quiet-hours and mute are respected automatically. `'none'` → no IPC / no-op.
- **Preview:** the ▶ button in the settings row calls `playSound(selectedId)` directly in the
  renderer (no main round-trip).

## Data flow

New mail → sync loop `onNewMail` → `notifier(account, news)` (main):
  - gated by `notificationsAllowed` (DND/quiet hours) + per-account mute
  - shows `Notification({ silent: true, ... })`
  - sends `notification:sound` IPC with `account.notifySound` → renderer `playSound`

Unread totals → `unread:counts` IPC → renderer state → `aggregateUnreadBadge`
  (respects `badgeEnabled`) → on change: draw overlay → `badge:set` IPC → main
  `setOverlayIcon` / `setBadgeCount`.

## Testing

- Extend `tests/unread-badge.test.ts`: total respects `badgeEnabled`; `99+` formatting;
  `0` clears.
- `tests/accounts.test.ts` (or new): `notify_sound` persists, default `'chime'`, setter works.
- `tests/notify.test.ts`: notifier requests the account's sound id; muted account → no sound;
  `'none'` → no sound; notification is `silent: true`.
- Sound library: recipe map has an entry for every non-`none` id; `playSound('none')` no-op.

## Out of scope

- Custom user-supplied sound files.
- Per-account taskbar badges (one app icon = one taskbar entry).
- Changing what "unread" means (keeps existing Inbox semantics).
