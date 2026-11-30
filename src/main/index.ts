/**
 * Electron main-process entry point. Bootstraps the app: single-instance lock,
 * `mailto:` link handling (argv/second-instance/open-url), the main BrowserWindow
 * (with hardened navigation/window-open policies), the SQLite store, OAuth config,
 * IPC registration, the background sync/send/transfer loops, and notification wiring.
 */

import { app, BrowserWindow, Menu, shell } from 'electron'
import path from 'node:path'
import { readFileSync } from 'node:fs'
import { openDb } from './store/db'
import { recoverInterrupted } from './store/outbox'
import { recoverInterruptedTransfers } from './store/transfers'
import { loadOAuthConfig } from './auth/client-config'
import { safeStorageCipher } from './auth/token-cipher'
import { broadcast, clientFor, notifyTransferDone, registerIpc, providerFor } from './ipc'
import { startSyncLoop } from './sync/loop'
import { startSenderLoop } from './sync/sender'
import { processTransfers } from './sync/transfer'
import { createNotifier } from './notify'
import { loadPushConfig } from './push/config'
import { startPushManager } from './push/manager'
import { listAccounts } from './store/accounts'
import { getSettings } from './store/settings'
import { notificationsAllowed } from '../shared/notifyGate'
import { applyAutoStart } from './autostart'
import { findMailtoArg, mailtoToComposeSeed } from './shell-mailto'
import type { ComposeSeed } from '../shared/types'
import { initPanes, setNotificationGate } from './shell/panes'
import type { AppContext } from './context'

function focusMainWindow(): BrowserWindow | undefined {
  const win = BrowserWindow.getAllWindows()[0]
  if (!win) return undefined
  win.show()
  win.focus()
  return win
}

// Shared by second-instance/open-url (window already up) and first launch
// (window still loading — deferred to did-finish-load so the renderer's
// 'shell:mailto' listener is registered before we send).
function deliverMailtoSeed(win: BrowserWindow, seed: ComposeSeed): void {
  if (win.webContents.isLoadingMainFrame()) {
    win.webContents.once('did-finish-load', () => win.webContents.send('shell:mailto', seed))
  } else {
    win.webContents.send('shell:mailto', seed)
  }
}

function createWindow(initialMailtoUrl: string | undefined): BrowserWindow {
  // Drop Electron's default application menu so its built-in accelerators
  // (notably CmdOrCtrl+R "reload") don't shadow the app's own shortcuts —
  // Ctrl+R is bound to Reply in the shortcut schemes. The menu bar is already
  // hidden; on Windows/Linux clipboard shortcuts keep working without it.
  Menu.setApplicationMenu(null)
  const win = new BrowserWindow({
    width: 1200,
    height: 800,
    autoHideMenuBar: true,
    webPreferences: {
      preload: path.join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  })
  win.webContents.setWindowOpenHandler(({ url }) => {
    void shell.openExternal(url)
    return { action: 'deny' }
  })
  win.webContents.on('will-frame-navigate', (event) => {
    if (event.frame === win.webContents.mainFrame) return
    // Subframes may navigate only to our own blob: URLs (attachment previews)
    // and the Chromium PDF viewer extension's internal frame. Mail content
    // can't mint blob URLs — the message iframe never runs script — so any
    // blob: navigation originates from the app's own renderer code.
    if (event.url.startsWith('blob:') || event.url.startsWith('chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/')) return
    event.preventDefault()
  })
  // Embedded Chat/Meet panes (main-process WebContentsViews). Registers the
  // shell:* IPC handlers and window resize listeners.
  initPanes(win)
  if (process.env['ELECTRON_RENDERER_URL']) {
    void win.loadURL(process.env['ELECTRON_RENDERER_URL'])
  } else {
    void win.loadFile(path.join(__dirname, '../renderer/index.html'))
  }
  const seed = initialMailtoUrl ? mailtoToComposeSeed(initialMailtoUrl) : null
  if (seed) deliverMailtoSeed(win, seed)
  return win
}

// macOS cold-launch queue: 'open-url' fires before app.whenReady() (and thus
// before any BrowserWindow exists), so focusMainWindow() returns undefined
// and the seed can't be delivered immediately. Stashed here and delivered
// once whenReady's createWindow() has produced a window.
let pendingMailtoSeed: ComposeSeed | null = null

// Single-instance lock: a second launch (e.g. the OS invoking us again for a
// `mailto:` link) hands its argv to the 'second-instance' listener below and
// exits, instead of opening a second window.
// WSLg's GPU process bridge is flaky (ContextResult::kTransientFailure spam,
// occasionally blank WebContentsView panes). Fall back to software rendering
// under WSL, or when ELECTRON_DISABLE_GPU=1 is set explicitly. Packaged
// Windows/macOS builds keep hardware acceleration.
function isWsl(): boolean {
  if (process.platform !== 'linux') return false
  try {
    return readFileSync('/proc/version', 'utf8').toLowerCase().includes('microsoft')
  } catch {
    return false
  }
}
if (process.env['ELECTRON_DISABLE_GPU'] === '1' || isWsl()) app.disableHardwareAcceleration()

const gotLock = app.requestSingleInstanceLock()
if (!gotLock) {
  app.quit()
} else {
  app.on('second-instance', (_event, argv) => {
    const win = focusMainWindow()
    const mailtoArg = findMailtoArg(argv)
    const seed = mailtoArg ? mailtoToComposeSeed(mailtoArg) : null
    if (win && seed) deliverMailtoSeed(win, seed)
  })

  // macOS delivers mailto: (registered as the default handler) via 'open-url'
  // rather than argv/second-instance.
  app.on('open-url', (event, url) => {
    event.preventDefault()
    const win = focusMainWindow()
    const seed = mailtoToComposeSeed(url)
    if (!seed) return
    if (win) deliverMailtoSeed(win, seed)
    else pendingMailtoSeed = seed // no window yet (cold launch) — replay after createWindow()
  })

  app.whenReady().then(() => {
    const ctx: AppContext = {
      db: openDb(path.join(app.getPath('userData'), 'gmail-native.db')),
      cfg: loadOAuthConfig(app.getAppPath()),
      cipher: safeStorageCipher(),
      broadcast,
    }
    registerIpc(ctx)
    recoverInterrupted(ctx.db)
    recoverInterruptedTransfers(ctx.db)
    applyAutoStart(getSettings(ctx.db).autoStart) // reconcile with the OS on every startup
    // Read settings fresh from the store at each dispatch (not a cached copy)
    // so a DND flip or quiet-hours edit takes effect immediately.
    const notifier = createNotifier(
      undefined,
      () => notificationsAllowed(getSettings(ctx.db), new Date()),
      () => getSettings(ctx.db).notifClick,
      undefined,
      () => getSettings(ctx.db).notifyMarketing,
    )
    // Embedded Chat/Meet web-notification permission checks obey the same
    // DND/quiet-hours gate as native inbox notifications.
    setNotificationGate(() => notificationsAllowed(getSettings(ctx.db), new Date()))
    const pushConfig = loadPushConfig()
    const syncLoop = startSyncLoop(
      ctx,
      (accountId) => clientFor(ctx, accountId),
      {
        onNewMail: (accountId, news) => {
          const account = listAccounts(ctx.db).find((a) => a.id === accountId)
          if (account) notifier(account, news)
        },
        onSnoozeWake: (accountId, threadId, subject) => {
          const account = listAccounts(ctx.db).find((a) => a.id === accountId)
          if (account) notifier(account, [{ threadId, messageId: '', from: '⏰ Snoozed', subject, snippet: 'is back in your inbox', date: Date.now(), labelIds: [] }])
        },
      },
      pushConfig ? 300_000 : 45_000, // push covers realtime; poll is only a fallback when configured
    )
    ctx.syncNow = syncLoop.tickNow
    if (pushConfig) {
      startPushManager({
        config: pushConfig,
        connectedAccountIds: () =>
          listAccounts(ctx.db).filter((a) => a.connectionState === 'connected').map((a) => a.id),
        accessToken: (accountId) => providerFor(ctx, accountId).getAccessToken(),
        armWatch: async (accountId) => {
          await clientFor(ctx, accountId).watch(pushConfig.topicName)
        },
        onSync: (accountId) => syncLoop.tickAccount(accountId),
      })
    }
    startSenderLoop(ctx, (accountId) => clientFor(ctx, accountId))
    setInterval(() => {
      void processTransfers(ctx.db, (id) => clientFor(ctx, id), () => ctx.broadcast({ scope: 'transfers' }), Date.now(), (done) => notifyTransferDone(ctx, done))
        .catch((e) => console.warn('[transfer]', e))
    }, 15_000)
    const argvMailtoUrl = findMailtoArg(process.argv)
    const win = createWindow(argvMailtoUrl)
    // If both a first-launch argv seed and a queued macOS open-url seed are
    // somehow present, the argv seed wins: createWindow() already delivered
    // it synchronously above, so the queued one is dropped to avoid a
    // double-delivered compose window.
    if (!argvMailtoUrl && pendingMailtoSeed) deliverMailtoSeed(win, pendingMailtoSeed)
    pendingMailtoSeed = null
  })

  app.on('window-all-closed', () => app.quit())
}
