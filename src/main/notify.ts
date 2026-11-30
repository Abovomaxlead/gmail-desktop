/**
 * Native OS notifications for new inbox mail and snooze wake-ups. Filters out
 * self-sent mail, stale backlog (age gate), marketing/social categories (unless
 * opted in), and duplicate notifications for the same thread, then builds and
 * shows Electron Notification objects, wiring click-to-open and the account's
 * chosen notification sound.
 */

import { BrowserWindow, Notification } from 'electron'
import type { AccountRow } from '../shared/types'
import type { NewInboxMessage } from './sync/delta'
import { emailOf } from '../shared/address'
import type { NotifClick } from '../shared/settings'

// Mail older than this (relative to now) never notifies. Guards against the
// startup "backlog flood": after the app has been closed for a while, the first
// history sync returns every message that arrived meanwhile — without this gate
// they would all pop up at once. Genuinely new mail is at most one poll
// interval (45s) old by the time it reaches here.
export const NOTIFICATION_MAX_AGE_MS = 5 * 60_000

// Gmail category labels treated as "marketing / social". Suppressed unless the
// user opts back in via the notifyMarketing setting.
const MARKETING_CATEGORIES = ['CATEGORY_PROMOTIONS', 'CATEGORY_SOCIAL']

export function selectNotifications(
  account: AccountRow,
  news: NewInboxMessage[],
  recentlyNotified: Set<string>,
  opts: { now?: number; notifyMarketing?: boolean } = {},
): NewInboxMessage[] {
  if (account.notificationsMuted) return []
  const now = opts.now ?? Date.now()
  const notifyMarketing = opts.notifyMarketing ?? true
  const out: NewInboxMessage[] = []
  for (const n of news) {
    if (emailOf(n.from) === account.email.toLowerCase()) continue
    // Stale backlog (e.g. the app was closed for hours) — never notify.
    if (now - n.date > NOTIFICATION_MAX_AGE_MS) continue
    // Marketing / social mail — skip unless the user opted in.
    if (!notifyMarketing && (n.labelIds ?? []).some((l) => MARKETING_CATEGORIES.includes(l))) continue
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

// Task 3 moved to a per-message notifier call (one toast per message, for
// latency). Toasts staying per-message is fine and wanted; but the sound must
// still read as "one tone per batch" — so multiple notifier calls for the
// same account in quick succession (e.g. several messages in one sync tick)
// coalesce to a single tone within this window.
const SOUND_COALESCE_MS = 2000

export function createNotifier(
  getWindow: () => BrowserWindow | undefined = () => BrowserWindow.getAllWindows()[0],
  isAllowed: () => boolean = () => true,
  // Read fresh on every click (not captured at notifier-construction time) so
  // a setting change takes effect for notifications already on screen.
  getNotifClick: () => NotifClick = () => 'open',
  // Asks the renderer to play the account's chosen sound. Injected in tests.
  emitSound: (account: AccountRow) => void = (account) =>
    getWindow()?.webContents.send('notification:sound', account.notifySound),
  // Read fresh on every dispatch so a settings flip takes effect immediately.
  getNotifyMarketing: () => boolean = () => true,
  // Injected clock for testability — do not call Date.now() directly below.
  now: () => number = () => Date.now(),
): (account: AccountRow, news: NewInboxMessage[]) => void {
  const recent = new Set<string>()
  const lastSoundAt = new Map<number, number>()
  return (account, news) => {
    if (!isAllowed()) return
    const selected = selectNotifications(account, news, recent, { notifyMarketing: getNotifyMarketing() })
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
    // yield an empty `selected` above, so they never reach here. Additionally
    // coalesced per-account within SOUND_COALESCE_MS so several notifier calls
    // in quick succession (per-message dispatch) still play a single tone.
    if (selected.length > 0 && account.notifySound !== 'none') {
      const t = now()
      const last = lastSoundAt.get(account.id)
      if (last === undefined || t - last >= SOUND_COALESCE_MS) {
        lastSoundAt.set(account.id, t)
        emitSound(account)
      }
    }
  }
}
