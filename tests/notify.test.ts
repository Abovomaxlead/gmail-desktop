// Tests: Notification system — filtering stale, muted, and marketing messages.

import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { Notification } from 'electron'
import { createNotifier, notificationOptions, selectNotifications, NOTIFICATION_MAX_AGE_MS } from '../src/main/notify'
import { openDb } from '../src/main/store/db'
import { getSettings, setSettings } from '../src/main/store/settings'
import { notificationsAllowed } from '../src/shared/notifyGate'
import type { AccountRow } from '../src/shared/types'

const account: AccountRow = {
  id: 1,
  email: 'me@x.com',
  connectionState: 'connected',
  notificationsMuted: false,
  color: null,
  badgeEnabled: true,
  notifySound: 'chime',
}
const mail = (over: object) => ({
  threadId: 't1', messageId: 'm1', from: 'Bob <bob@y.com>', subject: 'Hi', snippet: 'hello',
  date: Date.now(), labelIds: ['INBOX'], ...over,
})

test('passes fresh mail from others', () => {
  expect(selectNotifications(account, [mail({})], new Set())).toHaveLength(1)
})

test('suppresses stale backlog mail older than the max age (startup flood guard)', () => {
  const now = 1_700_000_000_000
  const stale = mail({ date: now - NOTIFICATION_MAX_AGE_MS - 1 })
  expect(selectNotifications(account, [stale], new Set(), { now })).toHaveLength(0)
  const fresh = mail({ date: now - 1_000 })
  expect(selectNotifications(account, [fresh], new Set(), { now })).toHaveLength(1)
})

test('suppresses marketing/social categories unless notifyMarketing is on', () => {
  const now = 1_700_000_000_000
  const promo = mail({ threadId: 'p', labelIds: ['INBOX', 'CATEGORY_PROMOTIONS'], date: now })
  const social = mail({ threadId: 's', labelIds: ['INBOX', 'CATEGORY_SOCIAL'], date: now })
  const primary = mail({ threadId: 'pr', labelIds: ['INBOX'], date: now })
  // Default (off): marketing/social dropped, primary kept.
  expect(selectNotifications(account, [promo], new Set(), { now, notifyMarketing: false })).toHaveLength(0)
  expect(selectNotifications(account, [social], new Set(), { now, notifyMarketing: false })).toHaveLength(0)
  expect(selectNotifications(account, [primary], new Set(), { now, notifyMarketing: false })).toHaveLength(1)
  // Opted in: everything notifies.
  expect(selectNotifications(account, [promo], new Set(), { now, notifyMarketing: true })).toHaveLength(1)
})

test('drops self-sent, muted, and already-notified threads', () => {
  expect(selectNotifications(account, [mail({ from: 'Me <me@x.com>' })], new Set())).toHaveLength(0)
  expect(selectNotifications({ ...account, notificationsMuted: true }, [mail({})], new Set())).toHaveLength(0)
  const seen = new Set<string>()
  expect(selectNotifications(account, [mail({})], seen)).toHaveLength(1)
  expect(selectNotifications(account, [mail({ messageId: 'm2' })], seen)).toHaveLength(0) // same thread
})

// Integrated dispatch-seam test: the notifier returned by createNotifier() is
// the one place inbox notifications actually get shown. Gate it with the
// settings-store-backed notificationsAllowed check the same way index.ts
// wires it, and confirm settings are read live (not a cached snapshot).
beforeEach(() => {
  vi.useFakeTimers()
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
})

test('dispatch seam: DND suppresses notifications', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0)) // broad daylight — quiet hours would allow
  const db = openDb(':memory:')
  setSettings(db, { dnd: true })
  const shown = vi.spyOn(Notification.prototype, 'show')
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()))

  notifier(account, [mail({ threadId: 'dnd-1' })])

  expect(shown).not.toHaveBeenCalled()
})

test('dispatch seam: quiet hours suppress notifications inside the window', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 23, 0)) // inside 22:00-08:00
  const db = openDb(':memory:')
  setSettings(db, { quietHours: { enabled: true, start: '22:00', end: '08:00' } })
  const shown = vi.spyOn(Notification.prototype, 'show')
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()))

  notifier(account, [mail({ threadId: 'quiet-1' })])

  expect(shown).not.toHaveBeenCalled()
})

test('dispatch seam: notification emitted when allowed', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0))
  const db = openDb(':memory:')
  const shown = vi.spyOn(Notification.prototype, 'show')
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()))

  notifier(account, [mail({ threadId: 'allowed-1' })])

  expect(shown).toHaveBeenCalledTimes(1)
})

test('dispatch seam: the gate reads settings live from the store, not a cached copy', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 23, 0)) // inside the default quiet-hours window
  const db = openDb(':memory:')
  const shown = vi.spyOn(Notification.prototype, 'show')
  const notifier = createNotifier(() => undefined, () => notificationsAllowed(getSettings(db), new Date()))

  // Default settings (dnd off, quiet hours disabled) -> allowed even at 23:00.
  notifier(account, [mail({ threadId: 'live-1' })])
  expect(shown).toHaveBeenCalledTimes(1)
  shown.mockClear()

  // Flip quiet hours on via the store, reusing the SAME notifier closure —
  // the very next dispatch must see the change immediately.
  setSettings(db, { quietHours: { enabled: true, start: '22:00', end: '08:00' } })
  notifier(account, [mail({ threadId: 'live-2' })])
  expect(shown).not.toHaveBeenCalled()

  // Move the clock outside the window -> allowed again.
  vi.setSystemTime(new Date(2026, 0, 1, 9, 0))
  notifier(account, [mail({ threadId: 'live-3' })])
  expect(shown).toHaveBeenCalledTimes(1)
  shown.mockClear()

  // DND wins regardless of time.
  setSettings(db, { dnd: true })
  notifier(account, [mail({ threadId: 'live-4' })])
  expect(shown).not.toHaveBeenCalled()
})

test('dispatch seam: marketing mail suppressed until the setting opts in (read live)', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0))
  const db = openDb(':memory:')
  const shown = vi.spyOn(Notification.prototype, 'show')
  const notifier = createNotifier(
    () => undefined,
    () => notificationsAllowed(getSettings(db), new Date()),
    () => 'open',
    undefined,
    () => getSettings(db).notifyMarketing,
  )

  // Default: notifyMarketing is off, so a promotional message is silenced.
  notifier(account, [mail({ threadId: 'promo-1', labelIds: ['INBOX', 'CATEGORY_PROMOTIONS'] })])
  expect(shown).not.toHaveBeenCalled()

  // Flip the setting on via the store — the same notifier closure must see it.
  setSettings(db, { notifyMarketing: true })
  notifier(account, [mail({ threadId: 'promo-2', labelIds: ['INBOX', 'CATEGORY_PROMOTIONS'] })])
  expect(shown).toHaveBeenCalledTimes(1)
})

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

// Regression: Task 3 made the sync loop call the notifier once per new
// message instead of once per batch. Toasts should stay per-message, but the
// sound must coalesce to one tone per account within a short window —
// otherwise N messages in one tick fire N overlapping sounds.
test('dispatch seam: coalesces the sound per account within the window, but every message still toasts', () => {
  vi.setSystemTime(new Date(2026, 0, 1, 12, 0))
  const db = openDb(':memory:')
  const shown = vi.spyOn(Notification.prototype, 'show')
  const emit = vi.fn()
  let clock = 0
  const now = () => clock
  const notifier = createNotifier(
    () => undefined,
    () => notificationsAllowed(getSettings(db), new Date()),
    () => 'open',
    emit,
    () => true,
    now,
  )

  // Two notifier calls for the same account, close together in injected time.
  notifier(account, [mail({ threadId: 'coal-1' })])
  clock += 500
  notifier(account, [mail({ threadId: 'coal-2' })])

  expect(shown).toHaveBeenCalledTimes(2) // every message still toasts
  expect(emit).toHaveBeenCalledTimes(1) // sound coalesced to one

  // Advance the clock past the coalescing window: the sound plays again.
  clock += 2001
  notifier(account, [mail({ threadId: 'coal-3' })])

  expect(shown).toHaveBeenCalledTimes(3)
  expect(emit).toHaveBeenCalledTimes(2)
})
