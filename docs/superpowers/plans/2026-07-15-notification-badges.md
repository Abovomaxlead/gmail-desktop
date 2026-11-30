# Notification Badges & Per-Account Sound Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show a real OS taskbar badge with the total unread Inbox count across badge-enabled accounts, give each account its own notification sound (or silence), and consolidate all per-account notification controls into the Inbox settings tab.

**Architecture:** The renderer already computes the aggregate unread total (`aggregateUnreadBadge`, respecting per-account `badgeEnabled`). We reuse it: on every change the renderer draws a numbered overlay icon on a canvas and hands it to the main process, which sets it on the taskbar (`setOverlayIcon` on Windows, `setBadgeCount` on macOS/Linux). Notification sound becomes a per-account `accounts` column; the main-process notifier fires a `silent` OS notification and asks the renderer to play the account's chosen synthesized tone. The "Badge" toggle moves from the Accounts tab to the Inbox tab, joined by a new per-account Sound picker.

**Tech Stack:** Electron 42 (main), React 19 + Tailwind 4 (renderer), `better-sqlite3` (SQLite), Web Audio API (sound synthesis), Vitest (tests). Main in `src/main/`, renderer in `src/renderer/src/`, shared code in `src/shared/`.

## Global Constraints

- **i18n:** every user-visible string goes through `useT()` / `t(key)`; every new key MUST be added to BOTH `src/renderer/src/i18n/en.ts` and `src/renderer/src/i18n/nl.ts`. English copy is authoritative.
- **Migrations are append-only:** never edit a shipped migration in `src/main/store/db.ts`; add a new entry to the `MIGRATIONS` array (each entry bumps `user_version` by one).
- **Per-account settings pattern:** DB column on `accounts` → `RawAccount`/`ACCOUNT_COLUMNS`/`toAccount` + setter in `src/main/store/accounts.ts` → `AccountRow` field in `src/shared/types.ts` → IPC handler in `src/main/ipc.ts` (broadcast `{ scope: 'accounts' }`) → method in `src/renderer/src/api.ts`.
- **Test runner:** `npx vitest run <file>` for a single file; `npm test` for the full suite. Tests live in `tests/` at the repo root.
- **Commit style:** Conventional Commits, type-only, no scope (`feat: …`, `test: …`, `refactor: …`). Imperative, ≤72 chars. No `git add -A`/`.` — stage explicit paths.
- **Branch:** all work lands on `feature/notification-badges` (already checked out).

---

### Task 1: Per-account `notifySound` column, type, store, IPC & API

Adds the persisted per-account sound choice end to end (no UI yet). Establishes the `NotifySoundId` type both later tasks depend on.

**Files:**
- Create: `src/shared/sound.ts`
- Modify: `src/shared/types.ts` (add field to `AccountRow`, ~line 33-46)
- Modify: `src/main/store/db.ts` (append migration, `MIGRATIONS` array ~line 137-139)
- Modify: `src/main/store/accounts.ts` (`RawAccount`, `ACCOUNT_COLUMNS`, `toAccount`, new setter)
- Modify: `src/main/ipc.ts` (import setter ~line 4; add handler near `accounts:setBadgeEnabled` ~line 426)
- Modify: `src/renderer/src/api.ts` (add `setNotifySound` ~line 129)
- Test: `tests/accounts.test.ts`
- Fixtures to update: `tests/notify.test.ts:9-16`, `tests/drop-targets.test.ts:6`

**Interfaces:**
- Produces:
  - `type NotifySoundId = 'chime' | 'ding' | 'pop' | 'none'`
  - `const NOTIFY_SOUND_IDS: NotifySoundId[]`
  - `const DEFAULT_NOTIFY_SOUND: NotifySoundId` (`'chime'`)
  - `function isNotifySoundId(v: unknown): v is NotifySoundId`
  - `AccountRow.notifySound: NotifySoundId`
  - `setNotifySound(db: DB, accountId: number, sound: NotifySoundId): void`
  - `api.setNotifySound(accountId: number, sound: NotifySoundId): Promise<void>` → IPC `accounts:setNotifySound`

- [ ] **Step 1: Create the shared sound module**

Create `src/shared/sound.ts`:

```ts
// The built-in notification-sound identities. Sounds are synthesized in the
// renderer (Web Audio) — see src/renderer/src/lib/sound.ts. 'none' means the
// account fires a silent notification with no tone.
export type NotifySoundId = 'chime' | 'ding' | 'pop' | 'none'

export const NOTIFY_SOUND_IDS: NotifySoundId[] = ['chime', 'ding', 'pop', 'none']

export const DEFAULT_NOTIFY_SOUND: NotifySoundId = 'chime'

export function isNotifySoundId(v: unknown): v is NotifySoundId {
  return typeof v === 'string' && (NOTIFY_SOUND_IDS as string[]).includes(v)
}
```

- [ ] **Step 2: Add the failing store test**

In `tests/accounts.test.ts`, add `setNotifySound` to the import block and append:

```ts
test('a freshly inserted account defaults to notifySound=chime', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('t'))
  expect(a.notifySound).toBe('chime')
})

test('setNotifySound persists the chosen sound', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('t'))
  setNotifySound(db, a.id, 'pop')
  expect(getAccountByEmail(db, 'a@example.com')?.notifySound).toBe('pop')
  setNotifySound(db, a.id, 'none')
  expect(getAccountByEmail(db, 'a@example.com')?.notifySound).toBe('none')
})
```

Add to the import at the top of the file (alongside `setBadgeEnabled`):

```ts
  setNotifySound,
```

- [ ] **Step 3: Run the test to verify it fails**

Run: `npx vitest run tests/accounts.test.ts`
Expected: FAIL — `setNotifySound` is not exported / `notifySound` is undefined.

- [ ] **Step 4: Add the migration**

In `src/main/store/db.ts`, append a new entry to the end of the `MIGRATIONS` array (after the `sort_order` entry at ~line 138):

```ts
  `
  ALTER TABLE accounts ADD COLUMN notify_sound TEXT NOT NULL DEFAULT 'chime';
  `,
```

- [ ] **Step 5: Wire the column through the accounts store**

In `src/main/store/accounts.ts`:

Add the field to `RawAccount`:

```ts
interface RawAccount {
  id: number
  email: string
  connection_state: string
  notifications_muted: number
  color: string | null
  badge_enabled: number
  notify_sound: string
}
```

Extend `ACCOUNT_COLUMNS`:

```ts
const ACCOUNT_COLUMNS =
  'id, email, connection_state, notifications_muted, color, badge_enabled, notify_sound'
```

Import the guard/default at the top of the file:

```ts
import { DEFAULT_NOTIFY_SOUND, isNotifySoundId, type NotifySoundId } from '../../shared/sound'
```

Map it in `toAccount`:

```ts
function toAccount(r: RawAccount): AccountRow {
  return {
    id: r.id,
    email: r.email,
    connectionState: r.connection_state as AccountRow['connectionState'],
    notificationsMuted: r.notifications_muted === 1,
    color: r.color,
    badgeEnabled: r.badge_enabled === 1,
    notifySound: isNotifySoundId(r.notify_sound) ? r.notify_sound : DEFAULT_NOTIFY_SOUND,
  }
}
```

Add the setter next to `setBadgeEnabled`:

```ts
export function setNotifySound(db: DB, accountId: number, sound: NotifySoundId): void {
  db.prepare(`UPDATE accounts SET notify_sound = ? WHERE id = ?`).run(sound, accountId)
}
```

- [ ] **Step 6: Add the field to the shared type**

In `src/shared/types.ts`, add the import near the top:

```ts
import type { NotifySoundId } from './sound'
```

Add to `AccountRow` (after `badgeEnabled`):

```ts
  // Per-account notification sound. 'none' = silent. Synthesized in the
  // renderer (Web Audio); see src/renderer/src/lib/sound.ts.
  notifySound: NotifySoundId
```

- [ ] **Step 7: Run the store test to verify it passes**

Run: `npx vitest run tests/accounts.test.ts`
Expected: PASS.

- [ ] **Step 8: Update the two AccountRow fixtures so the type-check passes**

In `tests/notify.test.ts`, add to the `account` literal (after `badgeEnabled: true,`):

```ts
  notifySound: 'chime',
```

In `tests/drop-targets.test.ts` line 6, add `notifySound: 'chime'` to the returned object:

```ts
  return { id, email, connectionState: 'connected', notificationsMuted: false, color: null, badgeEnabled: true, notifySound: 'chime' }
```

- [ ] **Step 9: Add the IPC handler**

In `src/main/ipc.ts`, add `setNotifySound` to the accounts-store import (line 4):

```ts
import { listAccounts, removeAccount, reorderAccounts, setBadgeEnabled, setColor, setNotifySound, setNotificationsMuted, upsertAccount } from './store/accounts'
```

Add the type import (near the other shared-type imports, e.g. after line 9):

```ts
import type { NotifySoundId } from '../shared/sound'
```

Add the handler directly after the `accounts:setBadgeEnabled` handler (~line 430):

```ts
  ipcMain.handle('accounts:setNotifySound', (_e, accountId: number, sound: NotifySoundId) => {
    setNotifySound(ctx.db, accountId, sound)
    ctx.broadcast({ scope: 'accounts' })
  })
```

- [ ] **Step 10: Add the renderer API method**

In `src/renderer/src/api.ts`, add the type import (after the `Settings` import, line 28):

```ts
import type { NotifySoundId } from '../../shared/sound'
```

Add the method after `setAccountBadgeEnabled` (~line 129):

```ts
  setNotifySound: (accountId: number, sound: NotifySoundId) =>
    invoke<void>('accounts:setNotifySound', accountId, sound),
```

- [ ] **Step 11: Run the full suite to confirm no fixtures broke**

Run: `npm test`
Expected: PASS (all existing tests + the two new `notifySound` tests).

- [ ] **Step 12: Commit**

```bash
git add src/shared/sound.ts src/shared/types.ts src/main/store/db.ts src/main/store/accounts.ts src/main/ipc.ts src/renderer/src/api.ts tests/accounts.test.ts tests/notify.test.ts tests/drop-targets.test.ts
git commit -m "feat: persist a per-account notification sound"
```

---

### Task 2: `badgeText` count-formatting helper

Extracts the `99+` formatting into a tested pure helper reused by the in-app badge and (Task 3) the taskbar overlay.

**Files:**
- Modify: `src/renderer/src/lib/unreadBadge.ts`
- Modify: `src/renderer/src/components/AccountSwitcher.tsx` (line 4 import, line 172)
- Test: `tests/unread-badge.test.ts`

**Interfaces:**
- Produces: `function badgeText(count: number): string` — `''` for `count <= 0`, `'99+'` for `count > 99`, else the number as a string.

- [ ] **Step 1: Add the failing test**

Append to `tests/unread-badge.test.ts`:

```ts
import { aggregateUnreadBadge, badgeText } from '../src/renderer/src/lib/unreadBadge'

test('badgeText caps at 99+ and hides zero', () => {
  expect(badgeText(0)).toBe('')
  expect(badgeText(7)).toBe('7')
  expect(badgeText(99)).toBe('99')
  expect(badgeText(100)).toBe('99+')
  expect(badgeText(4213)).toBe('99+')
})
```

(Replace the existing top-of-file `import { aggregateUnreadBadge } from ...` line with the combined import above — do not add a duplicate import.)

- [ ] **Step 2: Run the test to verify it fails**

Run: `npx vitest run tests/unread-badge.test.ts`
Expected: FAIL — `badgeText` is not exported.

- [ ] **Step 3: Implement the helper**

Append to `src/renderer/src/lib/unreadBadge.ts`:

```ts
/**
 * Formats an unread total for a badge: empty when zero (badge hidden), the
 * number up to 99, and '99+' above that. Shared by the in-app account-switcher
 * badge and the OS taskbar overlay so both cap identically.
 */
export function badgeText(count: number): string {
  if (count <= 0) return ''
  return count > 99 ? '99+' : String(count)
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `npx vitest run tests/unread-badge.test.ts`
Expected: PASS.

- [ ] **Step 5: Reuse the helper in the account switcher**

In `src/renderer/src/components/AccountSwitcher.tsx`, extend the import at line 4:

```ts
import { aggregateUnreadBadge, badgeText } from '../lib/unreadBadge'
```

Replace line 172 (`{badgeTotal > 99 ? '99+' : badgeTotal}`) with:

```tsx
              {badgeText(badgeTotal)}
```

- [ ] **Step 6: Run the suite**

Run: `npm test`
Expected: PASS.

- [ ] **Step 7: Commit**

```bash
git add src/renderer/src/lib/unreadBadge.ts src/renderer/src/components/AccountSwitcher.tsx tests/unread-badge.test.ts
git commit -m "refactor: extract badgeText count formatter"
```

---

### Task 3: OS taskbar badge

Draws a numbered overlay icon in the renderer and applies it to the taskbar in the main process. Fires whenever the accounts list or unread counts change.

**Files:**
- Create: `src/renderer/src/lib/badge.ts`
- Modify: `src/renderer/src/api.ts` (add `setBadge`)
- Modify: `src/renderer/src/App.tsx` (import + effect)
- Modify: `src/main/ipc.ts` (import `nativeImage`; add `badge:set` handler)

**Interfaces:**
- Consumes: `aggregateUnreadBadge` (Task 2 baseline), `badgeText` (Task 2).
- Produces:
  - `function renderBadgeIcon(count: number): string | null` — a PNG `data:` URL for a red circle with the count, or `null` when `count <= 0`.
  - `api.setBadge(count: number, dataUrl: string | null): Promise<void>` → IPC `badge:set`.

- [ ] **Step 1: Create the overlay-icon renderer**

Create `src/renderer/src/lib/badge.ts`:

```ts
import { badgeText } from './unreadBadge'

/**
 * Renders the taskbar overlay icon: a filled red circle with the unread count
 * (capped '99+'). Returns a PNG data URL, or null when there is nothing to show
 * (count <= 0) so the caller can clear the overlay. Canvas-based, renderer-only.
 */
export function renderBadgeIcon(count: number): string | null {
  const text = badgeText(count)
  if (!text) return null
  const size = 32
  const canvas = document.createElement('canvas')
  canvas.width = size
  canvas.height = size
  const g = canvas.getContext('2d')
  if (!g) return null
  g.fillStyle = '#d93025'
  g.beginPath()
  g.arc(size / 2, size / 2, size / 2, 0, Math.PI * 2)
  g.fill()
  g.fillStyle = '#ffffff'
  g.font = `bold ${text.length > 2 ? 15 : 20}px sans-serif`
  g.textAlign = 'center'
  g.textBaseline = 'middle'
  g.fillText(text, size / 2, size / 2 + 1)
  return canvas.toDataURL('image/png')
}
```

- [ ] **Step 2: Add the API method**

In `src/renderer/src/api.ts`, add after `syncNow` (~line 125):

```ts
  setBadge: (count: number, dataUrl: string | null) => invoke<void>('badge:set', count, dataUrl),
```

- [ ] **Step 3: Add the main-process handler**

In `src/main/ipc.ts`, extend the electron import (line 1):

```ts
import { app, BrowserWindow, ipcMain, nativeImage } from 'electron'
```

Add the handler next to the other account/unread handlers (e.g. after the `unread:counts` handler ~line 235):

```ts
  // Renderer computes the aggregate unread total (respecting per-account
  // badgeEnabled) and hands us a pre-rendered overlay icon. Windows shows it as
  // a taskbar overlay; setBadgeCount covers macOS/Linux (no-op on Windows).
  ipcMain.handle('badge:set', (e, count: number, dataUrl: string | null) => {
    app.setBadgeCount(count)
    const win = BrowserWindow.fromWebContents(e.sender)
    if (!win) return
    const overlay = dataUrl ? nativeImage.createFromDataURL(dataUrl) : null
    win.setOverlayIcon(overlay, count > 0 ? `${count} unread` : '')
  })
```

- [ ] **Step 4: Drive the badge from the renderer**

In `src/renderer/src/App.tsx`, add to the imports:

```ts
import { aggregateUnreadBadge } from './lib/unreadBadge'
import { renderBadgeIcon } from './lib/badge'
```

Add an effect alongside the other top-level effects (e.g. just after the initial-load effect that ends ~line 340, at the same indentation as the other `useEffect(` calls):

```ts
  // Keep the OS taskbar badge in sync with the aggregate unread total. Same
  // source of truth as the in-app badge (aggregateUnreadBadge honors each
  // account's badgeEnabled toggle).
  useEffect(() => {
    const total = aggregateUnreadBadge(accounts, unreadCounts)
    void api.setBadge(total, renderBadgeIcon(total))
  }, [accounts, unreadCounts])
```

- [ ] **Step 5: Verify the build type-checks and tests still pass**

Run: `npm test`
Expected: PASS (no new unit tests here — the pure `badgeText` formatting is covered in Task 2; canvas/Electron overlay is verified in the running app).

- [ ] **Step 6: Verify in the running app**

Launch the app (see `memory/windows-native-run.md` for the native-Windows recipe). With an account that has unread Inbox mail and "Badge" enabled, confirm a red numbered overlay appears on the taskbar icon; mark everything read and confirm it disappears; toggle "Badge" off for an account and confirm the total drops.

- [ ] **Step 7: Commit**

```bash
git add src/renderer/src/lib/badge.ts src/renderer/src/api.ts src/renderer/src/App.tsx src/main/ipc.ts
git commit -m "feat: show unread total on the taskbar badge"
```

---

### Task 4: Per-account notification sound playback

Synthesizes the chosen tone in the renderer and wires the main-process notifier to request it (silent OS notification + play-sound IPC), respecting mute, DND/quiet-hours, and `'none'`.

**Files:**
- Create: `src/renderer/src/lib/sound.ts`
- Modify: `src/main/notify.ts`
- Modify: `src/preload/index.ts` (add listener)
- Modify: `src/renderer/src/api.ts` (declare + export `onNotificationSound`)
- Modify: `src/renderer/src/App.tsx` (subscribe → `playSound`)
- Test: `tests/notify.test.ts`, `tests/sound.test.ts` (new)

**Interfaces:**
- Consumes: `NotifySoundId`, `NOTIFY_SOUND_IDS`, `AccountRow.notifySound` (Task 1).
- Produces:
  - `function playSound(id: NotifySoundId): void` and `const RECIPES: Record<Exclude<NotifySoundId,'none'>, Recipe>` in `lib/sound.ts`.
  - `function notificationOptions(account, n): { title: string; body: string; silent: boolean }` in `notify.ts`.
  - `createNotifier` gains a 4th param `emitSound: (account: AccountRow) => void`.
  - `onNotificationSound(cb: (id: NotifySoundId) => void): () => void` in `api.ts`; preload channel `notification:sound`.

- [ ] **Step 1: Add the failing notifier tests**

In `tests/notify.test.ts`, extend the imports and append these tests. `notificationOptions` is new; `createNotifier`'s 4th arg (`emitSound`) is new.

```ts
import { createNotifier, notificationOptions, selectNotifications } from '../src/main/notify'
```

```ts
test('builds a silent notification (own sound plays instead of the OS default)', () => {
  const opts = notificationOptions(account, mail({}))
  expect(opts.silent).toBe(true)
  expect(opts.title).toBe('Bob <bob@y.com> — me@x.com')
})

test('dispatch seam: plays the account sound when a notification fires', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0))
  const db = openDb(':memory:')
  vi.spyOn(Notification.prototype, 'show')
  const emit = vi.fn()
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()), () => 'open', emit)
  notifier(account, [mail({ threadId: 'snd-1' })])
  expect(emit).toHaveBeenCalledWith(account)
})

test('dispatch seam: no sound for a muted account', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0))
  const db = openDb(':memory:')
  vi.spyOn(Notification.prototype, 'show')
  const emit = vi.fn()
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()), () => 'open', emit)
  notifier({ ...account, notificationsMuted: true }, [mail({ threadId: 'snd-2' })])
  expect(emit).not.toHaveBeenCalled()
})

test('dispatch seam: no sound when the account chose none', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0))
  const db = openDb(':memory:')
  vi.spyOn(Notification.prototype, 'show')
  const emit = vi.fn()
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()), () => 'open', emit)
  notifier({ ...account, notifySound: 'none' }, [mail({ threadId: 'snd-3' })])
  expect(emit).not.toHaveBeenCalled()
})
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run tests/notify.test.ts`
Expected: FAIL — `notificationOptions` is not exported and `createNotifier` ignores the 4th arg.

- [ ] **Step 3: Refactor `notify.ts` for silent notifications + sound seam**

Rewrite `src/main/notify.ts` to:

```ts
import { BrowserWindow, Notification } from 'electron'
import type { AccountRow } from '../shared/types'
import type { NewInboxMessage } from './sync/delta'
import { emailOf } from '../shared/address'
import type { NotifClick } from '../shared/settings'

export function selectNotifications(
  account: AccountRow,
  news: NewInboxMessage[],
  recentlyNotified: Set<string>,
): NewInboxMessage[] {
  if (account.notificationsMuted) return []
  const out: NewInboxMessage[] = []
  for (const n of news) {
    if (emailOf(n.from) === account.email.toLowerCase()) continue
    const key = `${account.id}:${n.threadId}`
    if (recentlyNotified.has(key)) continue
    recentlyNotified.add(key)
    setTimeout(() => recentlyNotified.delete(key), 60_000)
    out.push(n)
  }
  return out
}

// silent: true suppresses the OS default sound — we play the account's chosen
// synthesized tone in the renderer instead (or nothing, for 'none').
export function notificationOptions(
  account: AccountRow,
  n: NewInboxMessage,
): { title: string; body: string; silent: boolean } {
  return {
    title: `${n.from} — ${account.email}`,
    body: `${n.subject}\n${n.snippet}`,
    silent: true,
  }
}

export function createNotifier(
  getWindow: () => BrowserWindow | undefined = () => BrowserWindow.getAllWindows()[0],
  isAllowed: () => boolean = () => true,
  // Read fresh on every click (not captured at notifier-construction time) so
  // a setting change takes effect for notifications already on screen.
  getNotifClick: () => NotifClick = () => 'open',
  // Asks the renderer to play the account's chosen sound. Injected in tests.
  emitSound: (account: AccountRow) => void = (account) =>
    getWindow()?.webContents.send('notification:sound', account.notifySound),
): (account: AccountRow, news: NewInboxMessage[]) => void {
  const recent = new Set<string>()
  return (account, news) => {
    if (!isAllowed()) return
    const selected = selectNotifications(account, news, recent)
    for (const n of selected) {
      const notification = new Notification(notificationOptions(account, n))
      notification.on('click', () => {
        const win = getWindow()
        if (!win) return
        win.show()
        win.focus()
        // 'focus' just brings the window forward; 'open' (default) also
        // switches account and opens the thread, per the existing behavior.
        if (getNotifClick() === 'focus') return
        win.webContents.send('open-thread', { accountId: account.id, threadId: n.threadId })
      })
      notification.show()
    }
    // One tone per batch that actually surfaced a notification; muted accounts
    // yield an empty `selected` above, so they never reach here.
    if (selected.length > 0 && account.notifySound !== 'none') emitSound(account)
  }
}
```

- [ ] **Step 4: Run the notifier tests to verify they pass**

Run: `npx vitest run tests/notify.test.ts`
Expected: PASS (new tests + the existing DND/quiet-hours/live-settings tests).

- [ ] **Step 5: Create the sound library**

Create `src/renderer/src/lib/sound.ts`:

```ts
import type { NotifySoundId } from '../../../../shared/sound'

interface Recipe {
  type: OscillatorType
  freqs: number[]
  step: number // seconds between successive notes
  duration: number // per-note length in seconds
}

// Short, pleasant synthesized tones — no bundled audio assets, no licensing.
export const RECIPES: Record<Exclude<NotifySoundId, 'none'>, Recipe> = {
  chime: { type: 'sine', freqs: [880, 1318.5], step: 0.12, duration: 0.5 },
  ding: { type: 'sine', freqs: [1046.5], step: 0, duration: 0.6 },
  pop: { type: 'triangle', freqs: [660, 330], step: 0.05, duration: 0.16 },
}

let ctx: AudioContext | null = null
function audio(): AudioContext {
  if (!ctx) ctx = new AudioContext()
  return ctx
}

// Plays the tone for the given sound id. 'none' is a no-op. Safe to call
// repeatedly (each note gets its own oscillator, garbage-collected on stop).
export function playSound(id: NotifySoundId): void {
  if (id === 'none') return
  const recipe = RECIPES[id]
  const ac = audio()
  if (ac.state === 'suspended') void ac.resume()
  recipe.freqs.forEach((freq, i) => {
    const start = ac.currentTime + i * recipe.step
    const osc = ac.createOscillator()
    const gain = ac.createGain()
    osc.type = recipe.type
    osc.frequency.value = freq
    gain.gain.setValueAtTime(0.0001, start)
    gain.gain.exponentialRampToValueAtTime(0.25, start + 0.01)
    gain.gain.exponentialRampToValueAtTime(0.0001, start + recipe.duration)
    osc.connect(gain).connect(ac.destination)
    osc.start(start)
    osc.stop(start + recipe.duration)
  })
}
```

- [ ] **Step 6: Add the sound-library test**

Create `tests/sound.test.ts`:

```ts
import { expect, test } from 'vitest'
import { NOTIFY_SOUND_IDS } from '../src/shared/sound'
import { RECIPES, playSound } from '../src/renderer/src/lib/sound'

test('every non-none sound id has a synth recipe', () => {
  for (const id of NOTIFY_SOUND_IDS) {
    if (id === 'none') continue
    expect(RECIPES[id]).toBeDefined()
  }
})

test('playSound(none) is a no-op and never touches Web Audio', () => {
  // No AudioContext in the test env; 'none' must return before constructing one.
  expect(() => playSound('none')).not.toThrow()
})
```

Run: `npx vitest run tests/sound.test.ts`
Expected: PASS.

- [ ] **Step 7: Expose the sound channel through preload**

In `src/preload/index.ts`, add to the `api` object (after `onOpenThread`, ~line 19):

```ts
  onNotificationSound: (cb: (id: string) => void): (() => void) => {
    const listener = (_: unknown, id: string) => cb(id)
    ipcRenderer.on('notification:sound', listener)
    return () => {
      ipcRenderer.removeListener('notification:sound', listener)
    }
  },
```

- [ ] **Step 8: Declare and export `onNotificationSound` in the renderer API**

In `src/renderer/src/api.ts`, add to the `Window.gmailNative` interface (after `onOpenThread`, ~line 39):

```ts
      onNotificationSound: (cb: (id: string) => void) => () => void
```

Add the exported wrapper (after the `onOpenThread` export, ~line 55):

```ts
export const onNotificationSound = (cb: (id: NotifySoundId) => void): (() => void) =>
  window.gmailNative.onNotificationSound((id) => cb(id as NotifySoundId))
```

- [ ] **Step 9: Subscribe in App and play the sound**

In `src/renderer/src/App.tsx`, add `onNotificationSound` to the `./api` import (line 28) and import `playSound`:

```ts
import { api, onMailtoSeed, onNotificationSound, onOpenThread, onPaneChanged, onPaneFallback, onStoreChanged, onTransferDone } from './api'
import { playSound } from './lib/sound'
```

Add an effect alongside the other subscriptions (same indentation as the other `useEffect(` calls, e.g. near the badge effect from Task 3):

```ts
  // The main process fires this when a notification is shown; play the
  // account's chosen tone. DND/quiet-hours and mute are already enforced in the
  // main-process notifier, so anything that arrives here should sound.
  useEffect(() => onNotificationSound((id) => playSound(id)), [])
```

- [ ] **Step 10: Run the full suite**

Run: `npm test`
Expected: PASS.

- [ ] **Step 11: Verify in the running app**

With one account set to `chime` and another to `none`, trigger new mail (or use a second account to send). Confirm the chime plays for the first, silence for the second, and no sound while DND/quiet hours are active or the account is muted.

- [ ] **Step 12: Commit**

```bash
git add src/main/notify.ts src/renderer/src/lib/sound.ts src/preload/index.ts src/renderer/src/api.ts src/renderer/src/App.tsx tests/notify.test.ts tests/sound.test.ts
git commit -m "feat: play a per-account notification sound"
```

---

### Task 5: Move Badge + add Sound picker into the Inbox tab

Relocates the "Badge" toggle from the Accounts tab to the Inbox tab's "Notifications by account" section, and adds a per-account Sound dropdown with a preview button. Wires the new callbacks and adds all i18n keys.

**Files:**
- Modify: `src/renderer/src/components/settings/InboxPanel.tsx`
- Modify: `src/renderer/src/components/settings/InboxTab.tsx`
- Modify: `src/renderer/src/components/settings/AccountsTab.tsx` (remove badge)
- Modify: `src/renderer/src/components/SettingsView.tsx` (re-route the badge prop; add sound prop)
- Modify: `src/renderer/src/App.tsx` (pass `onSetNotifySound`)
- Modify: `src/renderer/src/i18n/en.ts` and `src/renderer/src/i18n/nl.ts`

**Interfaces:**
- Consumes: `api.setAccountBadgeEnabled` (exists), `api.setNotifySound` (Task 1), `playSound` (Task 4), `NOTIFY_SOUND_IDS`/`NotifySoundId` (Task 1).
- Produces: `InboxPanel`/`InboxTab` gain props `onSetBadgeEnabled(accountId, enabled)` and `onSetNotifySound(accountId, sound)`. `AccountsTab` and its `AccountSettingsRow` drop `onSetBadgeEnabled`.

- [ ] **Step 1: Add the i18n keys (English)**

In `src/renderer/src/i18n/en.ts`, in the inbox block (after `'inbox.muteFor'`, ~line 319) add:

```ts
  'inbox.badge': 'Badge',
  'inbox.badgeFor': 'Show unread badge for {email}',
  'inbox.sound': 'Sound',
  'inbox.soundFor': 'Notification sound for {email}',
  'inbox.soundPreview': 'Preview sound',
  'sound.chime': 'Chime',
  'sound.ding': 'Ding',
  'sound.pop': 'Pop',
  'sound.none': 'Off',
```

- [ ] **Step 2: Add the i18n keys (Dutch)**

In `src/renderer/src/i18n/nl.ts`, in the inbox block (after `'inbox.muteFor'`, ~line 320) add:

```ts
  'inbox.badge': 'Badge',
  'inbox.badgeFor': 'Badge met ongelezen tonen voor {email}',
  'inbox.sound': 'Geluid',
  'inbox.soundFor': 'Meldingsgeluid voor {email}',
  'inbox.soundPreview': 'Geluid beluisteren',
  'sound.chime': 'Klokje',
  'sound.ding': 'Ding',
  'sound.pop': 'Plop',
  'sound.none': 'Uit',
```

- [ ] **Step 3: Extend `InboxPanel` with Badge + Sound controls**

In `src/renderer/src/components/settings/InboxPanel.tsx`:

Add imports near the top:

```ts
import { NOTIFY_SOUND_IDS, type NotifySoundId } from '../../../../shared/sound'
import { playSound } from '../../lib/sound'
```

Extend the component props (destructuring + type):

```ts
export function InboxPanel({
  settings,
  onChange,
  accounts,
  onSetMuted,
  onSetBadgeEnabled,
  onSetNotifySound,
}: {
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  accounts: AccountRow[]
  onSetMuted: (accountId: number, muted: boolean) => void
  onSetBadgeEnabled: (accountId: number, enabled: boolean) => void
  onSetNotifySound: (accountId: number, sound: NotifySoundId) => void
}) {
```

Replace the single `<label>` mute control inside the per-account row (the block currently at lines 180-188, starting `<label style={{ display: 'flex', flex: 'none', alignItems: 'center', gap: 8, ...`) with a controls group:

```tsx
          <div style={{ display: 'flex', flex: 'none', alignItems: 'center', gap: 16 }}>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, color: 'var(--text-2)' }}>
              {t('inbox.mute')}
              <input
                type="checkbox"
                aria-label={t('inbox.muteFor', { email: a.email })}
                checked={a.notificationsMuted}
                onChange={(e) => onSetMuted(a.id, e.target.checked)}
              />
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, color: 'var(--text-2)' }}>
              {t('inbox.badge')}
              <input
                type="checkbox"
                aria-label={t('inbox.badgeFor', { email: a.email })}
                checked={a.badgeEnabled}
                onChange={(e) => onSetBadgeEnabled(a.id, e.target.checked)}
              />
            </label>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <select
                aria-label={t('inbox.soundFor', { email: a.email })}
                value={a.notifySound}
                onChange={(e) => onSetNotifySound(a.id, e.target.value as NotifySoundId)}
                style={selectStyle}
              >
                {NOTIFY_SOUND_IDS.map((id) => (
                  <option key={id} value={id}>
                    {t(`sound.${id}`)}
                  </option>
                ))}
              </select>
              <button
                type="button"
                aria-label={t('inbox.soundPreview')}
                title={t('inbox.soundPreview')}
                onClick={() => playSound(a.notifySound)}
                disabled={a.notifySound === 'none'}
                style={{
                  flex: 'none',
                  border: '1px solid var(--hairline-strong)',
                  borderRadius: 8,
                  background: 'var(--surface)',
                  color: a.notifySound === 'none' ? 'var(--text-2)' : 'var(--text-1)',
                  cursor: a.notifySound === 'none' ? 'default' : 'pointer',
                  padding: '6px 10px',
                  fontSize: 13,
                }}
              >
                ▶
              </button>
            </div>
          </div>
```

- [ ] **Step 4: Pass the new props through `InboxTab`**

Replace `src/renderer/src/components/settings/InboxTab.tsx` with:

```tsx
import type { Settings } from '../../../../shared/settings'
import type { AccountRow } from '../../../../shared/types'
import type { NotifySoundId } from '../../../../shared/sound'
import { InboxPanel } from './InboxPanel'

// Reading pane, page size, and per-account notifications (mute / badge / sound).
export function InboxTab({
  settings,
  onChange,
  accounts,
  onSetMuted,
  onSetBadgeEnabled,
  onSetNotifySound,
}: {
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  accounts: AccountRow[]
  onSetMuted: (accountId: number, muted: boolean) => void
  onSetBadgeEnabled: (accountId: number, enabled: boolean) => void
  onSetNotifySound: (accountId: number, sound: NotifySoundId) => void
}) {
  return (
    <InboxPanel
      settings={settings}
      onChange={onChange}
      accounts={accounts}
      onSetMuted={onSetMuted}
      onSetBadgeEnabled={onSetBadgeEnabled}
      onSetNotifySound={onSetNotifySound}
    />
  )
}
```

- [ ] **Step 5: Remove the Badge control from the Accounts tab**

In `src/renderer/src/components/settings/AccountsTab.tsx`:

Delete the badge `<label>` block (lines 154-162, `<label style={{ display: 'flex', flex: 'none', ... }}>{t('accounts.badge')} … </label>`).

Remove `onSetBadgeEnabled` from `AccountSettingsRow`'s destructured params (line 38) and its prop type (line 39).

Remove `onSetAccountBadgeEnabled` from `AccountsTab`'s destructured params (line 196) and its prop type (line 203).

Remove the `onSetBadgeEnabled={(enabled) => onSetAccountBadgeEnabled(a.id, enabled)}` line passed to `<AccountSettingsRow>` (line 231).

- [ ] **Step 6: Re-route the props in `SettingsView`**

In `src/renderer/src/components/SettingsView.tsx`:

Add a prop for the sound setter. Add to the destructured params (after `onSetAccountBadgeEnabled`, ~line 54):

```ts
  onSetNotifySound,
```

Add its type (after the `onSetAccountBadgeEnabled` type, ~line 76), and the `NotifySoundId` import (with the other type imports at the top):

```ts
import type { NotifySoundId } from '../../../shared/sound'
```

```ts
  onSetNotifySound: (accountId: number, sound: NotifySoundId) => void
```

Update the `InboxTab` usage (~line 158) to pass badge + sound:

```tsx
          {tab === 'Inbox' && (
            <InboxTab
              settings={settings}
              onChange={onChange}
              accounts={accounts}
              onSetMuted={onSetMuted}
              onSetBadgeEnabled={onSetAccountBadgeEnabled}
              onSetNotifySound={onSetNotifySound}
            />
          )}
```

Update the `AccountsTab` usage (~line 160) to drop the badge prop:

```tsx
          {tab === 'Accounts' && (
            <AccountsTab
              accounts={accounts}
              onSetAccountColor={onSetAccountColor}
              onRemoveAccount={onRemoveAccount}
              onReorderAccounts={onReorderAccounts}
            />
          )}
```

(`onSetAccountBadgeEnabled` stays in `SettingsView`'s props — it now feeds the Inbox tab.)

- [ ] **Step 7: Pass `onSetNotifySound` from App**

In `src/renderer/src/App.tsx`, in the `<SettingsView …>` block (~line 1264, next to `onSetAccountBadgeEnabled`), add:

```tsx
              onSetNotifySound={(accountId, sound) => void api.setNotifySound(accountId, sound)}
```

- [ ] **Step 8: Run the full suite and type-check**

Run: `npm test`
Expected: PASS. (If the project has a separate typecheck script such as `npm run typecheck`, run it too and expect no errors — the removed/added props must line up.)

- [ ] **Step 9: Verify in the running app**

Open Settings → Inbox. Confirm each account row shows Mute, Badge, and a Sound dropdown with a ▶ preview; changing the sound and pressing ▶ plays it; toggling Badge updates the taskbar total. Open Settings → Accounts and confirm the Badge checkbox is gone (colors + delete remain).

- [ ] **Step 10: Commit**

```bash
git add src/renderer/src/components/settings/InboxPanel.tsx src/renderer/src/components/settings/InboxTab.tsx src/renderer/src/components/settings/AccountsTab.tsx src/renderer/src/components/SettingsView.tsx src/renderer/src/App.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: move badge toggle and add sound picker to the inbox tab"
```

---

## Notes for the implementer

- **Do not** leave the old `accounts.badge` / `accounts.badgeFor` i18n keys wired to any component after Task 5 — they become unused. Leaving the key definitions in place is harmless (no parity test enforces removal); removing their *usage* from `AccountsTab` is what matters.
- The app must be rebuilt/relaunched to pick up main-process changes (`notify.ts`, `ipc.ts`, `db.ts` migration). The `notify_sound` migration runs automatically on next `openDb`.
- Windows shows no numeric dock badge; the overlay icon (Task 3) is the mechanism. `app.setBadgeCount` is kept for macOS/Linux parity and is a harmless no-op on Windows.
