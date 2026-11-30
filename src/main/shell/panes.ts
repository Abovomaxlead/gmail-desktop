/**
 * Manages the embedded Google Chat/Meet/Calendar panes as main-process
 * WebContentsViews on an isolated session, separate from the OAuth-backed mail
 * path (the mail renderer itself never loads Google content). Implements pure,
 * unit-testable navigation/permission policy (allowed hosts, federated
 * auth-chain tracking, Meet meeting-room bounce-to-browser) plus the Electron
 * wiring that positions panes, handles auth popups, and recovers from load
 * failures via a fallback banner.
 */

import { app, BrowserWindow, ipcMain, session, shell, WebContentsView } from 'electron'
import { RAIL_WIDTH, type Pane } from '../../shared/types'

// Embedded panes: the only web content Gmail ever loads. The mail renderer
// never touches Google; Chat/Meet run as main-process WebContentsViews on an
// isolated persistent session, kept well away from the OAuth-backed mail path.
//
// The security surface — which URLs a pane may navigate to, and which
// permissions each Google origin may hold — is factored into the three PURE
// predicates below (paneBounds/isAllowedPaneUrl/permissionDecision) so it can
// be unit-tested exhaustively. Everything under initPanes is Electron wiring
// (electron is stubbed under vitest), kept deliberately thin and delegating to
// those predicates for every decision.

type EmbeddedPane = Exclude<Pane, 'mail'>

const GOOGLE_WEB_PARTITION = 'persist:google-web'

const PANE_URLS: Record<EmbeddedPane, string> = {
  chat: 'https://chat.google.com',
  meet: 'https://meet.google.com',
  calendar: 'https://calendar.google.com',
}

// URL substrings Google appends to accounts.google.com when it refuses an
// embedded/unsupported user-agent. Seeing any of these means the embedded
// login wall has been hit and we should offer to open in the real browser.
const LOGIN_WALL_MARKERS = ['deniedsigninrejected', 'disallowed_useragent']

// Banner copy: the sign-in wall (accounts.google.com marker) gets the
// embedded-sign-in explanation; a generic load failure (did-fail-load, e.g.
// a network drop) gets neutral copy rather than misattributing it to Google.
const SIGNIN_FALLBACK_MESSAGE = 'Google blocked embedded sign-in for this service.'
const LOAD_FALLBACK_MESSAGE = 'This pane failed to load.'

// Injectable notification gate (Task 5 wires notificationsAllowed() into this
// at integration to avoid a cross-worktree import). Defaults to allow.
let notificationGate: () => boolean = () => true
export function setNotificationGate(fn: () => boolean): void {
  notificationGate = fn
}

// PURE: the embedded pane fills the content area to the right of the rail.
export function paneBounds(
  winW: number,
  winH: number,
): { x: number; y: number; width: number; height: number } {
  return { x: RAIL_WIDTH, y: 0, width: winW - RAIL_WIDTH, height: winH }
}

// PURE: may a pane navigate to this URL in-place? Only https on google.com or
// a *.google.com subdomain. Parsing via the URL API neutralises userinfo@
// tricks (the credential host is not the hostname) and the leading-dot check
// on the suffix defeats look-alikes like evil-google.com / google.com.evil.x.
export function isAllowedPaneUrl(url: string): boolean {
  let parsed: URL
  try {
    parsed = new URL(url)
  } catch {
    return false
  }
  if (parsed.protocol !== 'https:') return false
  const host = parsed.hostname.toLowerCase()
  return host === 'google.com' || host.endsWith('.google.com')
}

// PURE: is this the Google Meet host? Same URL parsing as isAllowedPaneUrl
// (userinfo@ and suffix look-alikes are neutralised), but the host must be
// exactly meet.google.com — not a subdomain, not another Google app.
export function isMeetUrl(url: string): boolean {
  let parsed: URL
  try {
    parsed = new URL(url)
  } catch {
    return false
  }
  return parsed.protocol === 'https:' && parsed.hostname.toLowerCase() === 'meet.google.com'
}

// PURE: does this url point at an actual Google Meet MEETING room (as opposed
// to the Meet app/home)? A room is meet.google.com/<code> where <code> is
// Google's `xxx-yyyy-zzz` three-group format. The Meet home (`/`) and app
// routes (`/landing`, `/new`, …) do not match. This is the "you are joining a
// call" signal that sends only the call — not the whole Meet app — to the
// external browser.
export function isMeetMeetingUrl(url: string): boolean {
  if (!isMeetUrl(url)) return false
  let parsed: URL
  try {
    parsed = new URL(url)
  } catch {
    return false
  }
  return /^\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/.test(parsed.pathname)
}

export type NavState = 'auth' | 'strict'
export type NavAction = 'allow' | 'external' | 'deny'

// How long an armed auth chain stays trusted. A federated sign-in never takes
// this long; a chain still armed after it has almost certainly been abandoned
// (or is being abused to keep hopping to arbitrary https hosts in-pane), so we
// stop trusting it and fall back to strict policy.
export const AUTH_MAX_MS = 10 * 60 * 1000

// PURE: given whether a view is currently traversing an auth chain (`state`)
// and the URL it wants to navigate to, decide what to do and what the view's
// next auth state becomes.
//
// The wrinkle this solves: a Google Workspace sign-in can FEDERATE to an
// arbitrary corporate IdP (login.microsoftonline.com, ADFS, Okta, Ping…). Once
// accounts.google.com hands off to that IdP, the chain traverses hosts we do
// not own and carries POST continuations. Bouncing any of those to the default
// browser (openExternal) replays a mid-auth URL as a bare GET, which the IdP
// rejects (e.g. Entra's AADSTS900561 "endpoint only accepts POST"). So while
// in the auth chain we keep every https hop IN the pane; a hostname allowlist
// of specific IdPs would be futile since the set is open-ended.
//
//   strict + google (non-accounts)      -> allow / strict
//   strict + accounts.google.com        -> allow / auth      (arm the chain)
//   strict + other https / non-https    -> external / strict (current policy)
//   auth   + any https                  -> allow / auth      (stay in the chain)
//   auth   + google (non-accounts)      -> allow / strict    (chain landed home)
//   auth   + non-https                  -> deny  / auth       (never leave https)
//
// `armedAtExceeded` (wired from the clock at the call site) collapses a stale
// auth chain back to strict: when the chain has been armed longer than
// AUTH_MAX_MS we evaluate this hop under strict policy so it can no longer keep
// itself alive by hopping across foreign https hosts in-pane.
export function navDecision(
  state: NavState,
  url: string,
  armedAtExceeded = false,
): { action: NavAction; nextState: NavState } {
  // An expired auth chain is treated exactly as strict from here on.
  const effective: NavState = state === 'auth' && armedAtExceeded ? 'strict' : state
  let parsed: URL
  try {
    parsed = new URL(url)
  } catch {
    // Unparseable: outside the chain this matches the strict "not an allowed
    // Google URL -> hand to the browser" policy; inside the chain we refuse to
    // hand off at all, so deny.
    return effective === 'auth' ? { action: 'deny', nextState: 'auth' } : { action: 'external', nextState: 'strict' }
  }
  const isHttps = parsed.protocol === 'https:'
  const isAccounts = parsed.hostname.toLowerCase() === 'accounts.google.com'
  const allowedGoogle = isAllowedPaneUrl(url) // implies https + a google.com host

  if (effective === 'auth') {
    if (!isHttps) return { action: 'deny', nextState: 'auth' }
    // Landing back on a non-accounts Google host means the federated round-trip
    // is done — disarm and resume strict policy. accounts.google.com and any
    // foreign IdP host keep the chain armed.
    if (allowedGoogle && !isAccounts) return { action: 'allow', nextState: 'strict' }
    return { action: 'allow', nextState: 'auth' }
  }

  // strict
  if (allowedGoogle) return { action: 'allow', nextState: isAccounts ? 'auth' : 'strict' }
  return { action: 'external', nextState: 'strict' }
}

// PURE: should a would-be in-pane navigation be bounced to the external browser
// instead of joining the call in the app? Meet stays usable in-app for browsing
// (the Meet pane, seeing your meetings), but actually JOINING a meeting room
// opens in the real browser. So this fires for a meeting-room url
// (isMeetMeetingUrl) reached from any embedded pane — INCLUDING the Meet pane
// itself — while the Meet home/app (a non-meeting meet.google.com url) is left
// to load in the pane. Gated on:
//   - a real pane (auth popups pass no pane and are left alone);
//   - strict state only — never mid-auth, where a Google host legitimately
//     lands a federated sign-in chain back home;
//   - the resolved action is 'allow' (an in-pane navigation was about to happen)
//     and the target is a Meet meeting room.
export function shouldBounceMeetExternal(
  pane: EmbeddedPane | undefined,
  state: NavState,
  action: NavAction,
  url: string,
): boolean {
  return pane !== undefined && state === 'strict' && action === 'allow' && isMeetMeetingUrl(url)
}

// PURE: did an auth popup finish signing in? The popup's nav guard starts in
// 'auth' and navDecision disarms to 'strict' exactly once — when the popup
// lands back on an allowed non-accounts Google host (the federated round-trip
// completed). That auth->strict edge is the single, unambiguous "sign-in done"
// signal; every other transition (staying armed, arming, or an ordinary strict
// hop) is not a completion. Callers use this to tear the popup down and reload
// the parent pane instead of letting the popup become a detached app window.
export function popupCompletion(prevState: NavState, nextState: NavState): boolean {
  return prevState === 'auth' && nextState === 'strict'
}

// PURE: should the session grant `permission` to a request from `host`?
// media → meet only; notifications → chat/mail/calendar only AND the gate is
// open (calendar for event reminders); everything else denied.
export function permissionDecision(permission: string, host: string, gate: () => boolean): boolean {
  const h = host.toLowerCase()
  if (permission === 'media') return h === 'meet.google.com'
  if (permission === 'notifications') {
    return (h === 'chat.google.com' || h === 'mail.google.com' || h === 'calendar.google.com') && gate()
  }
  return false
}

function hostOf(url: string | undefined): string {
  if (!url) return ''
  try {
    return new URL(url).hostname.toLowerCase()
  } catch {
    return ''
  }
}

// Strip the Electron and app-name tokens from the default UA so Google sees a
// stable Chrome UA (rather than hardcoding a Chrome version that would rot).
function chromeLikeUserAgent(rawUa: string): string {
  const appName = app.getName().replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return rawUa
    .replace(new RegExp(`\\s*${appName}/\\S+`, 'i'), '')
    .replace(/\s*Electron\/\S+/i, '')
    .replace(/\s{2,}/g, ' ')
    .trim()
}

// Wire the isolated Google-web session: Chrome-like UA + permission policy.
function configureGoogleSession(sess: Electron.Session, uaSource: Electron.WebContents): void {
  sess.setUserAgent(chromeLikeUserAgent(uaSource.getUserAgent()))

  sess.setPermissionRequestHandler((wc, permission, callback, details) => {
    const host = hostOf(details.requestingUrl || wc?.getURL())
    callback(permissionDecision(permission, host, notificationGate))
  })
  sess.setPermissionCheckHandler((_wc, permission, requestingOrigin) => {
    return permissionDecision(permission, hostOf(requestingOrigin), notificationGate)
  })
}

export function initPanes(win: BrowserWindow): void {
  const sess = session.fromPartition(GOOGLE_WEB_PARTITION)
  configureGoogleSession(sess, win.webContents)

  const views = new Map<EmbeddedPane, WebContentsView>()
  let activePane: Pane = 'mail'

  function signalFallback(pane: EmbeddedPane, url: string, message: string): void {
    // Detach the offending view so the block/error page stops covering the
    // renderer, letting the DOM "Open in browser" banner show through. Also
    // drop it from `views` and tear down its webContents so this pane has a
    // recovery path: the next shell:setPane for `pane` finds no entry in the
    // map and falls into ensureView's create-and-loadURL branch, i.e. a
    // genuinely fresh WebContentsView instead of re-attaching the same dead
    // Chromium error page. Electron 42 exposes WebContents#close() for
    // tearing down a webContents that isn't (or is no longer) hosted by a
    // BrowserWindow, which is exactly this case once removeChildView has run
    // — wrapped in try/catch since teardown must never throw out of an
    // did-fail-load/will-navigate handler.
    //
    // No separate "clear the banner" IPC message is needed here: setPane
    // re-attaches a view for `pane` synchronously (addChildView happens
    // right after ensureView returns, before loadURL resolves), and a
    // native WebContentsView always paints over the DOM fallback banner
    // underneath. So retrying the same faulted pane either (a) succeeds,
    // and the fresh content visually covers the stale banner, or (b) fails
    // again, and did-fail-load re-enters signalFallback, which re-sends
    // shell:paneFallback with the current message and detaches the view
    // again — the renderer's existing onPaneFallback listener overwrites
    // its fallback state either way, so it's never actually stale, only
    // (harmlessly) unchanged if the retry fails with the same message.
    const view = views.get(pane)
    if (view) {
      win.contentView.removeChildView(view)
      views.delete(pane)
      try {
        view.webContents.close()
      } catch {
        // Best-effort teardown only; an already-destroyed webContents must
        // not crash the fallback path.
      }
    }
    win.webContents.send('shell:paneFallback', pane, url, message)
  }

  // Attach the auth-chain navigation guard (navDecision) to a webContents.
  // `initialState` seeds the per-view state machine ('strict' for panes;
  // 'auth' for auth popups, which may legitimately live on a federated IdP for
  // their whole lifetime). `pane` is supplied for embedded panes so the
  // login-wall fallback can fire; auth popups pass undefined (no fallback
  // banner, no pane to recover). Both will-navigate and did-navigate feed the
  // state machine: will-navigate is where we can still preventDefault, while
  // did-navigate catches server-side redirects (e.g. an initial load that 302s
  // straight to accounts.google.com) so the state stays in sync.
  //
  // `onComplete` (auth popups only) fires on the auth->strict edge — the popup
  // finished signing in and would otherwise navigate onward into the signed-in
  // Google app as a detached window. In will-navigate we preventDefault that
  // onward hop so the popup never becomes the app window; did-navigate catches
  // the same edge when Google 302s server-side after the last POST.
  function attachNavGuard(
    wc: Electron.WebContents,
    initialState: NavState,
    pane?: EmbeddedPane,
    onComplete?: () => void,
    now: () => number = Date.now,
  ): void {
    let state: NavState = initialState
    // When the chain was (re)armed. Popups start armed, so seed the clock now.
    let armedAt = initialState === 'auth' ? now() : 0

    // Advance the state machine for one hop, applying the disarm cap: an auth
    // chain armed longer than AUTH_MAX_MS is evaluated under strict policy, and
    // whenever we (re)enter auth mode the clock is reset so a fresh, legitimate
    // sign-in gets its full window.
    const step = (url: string): { action: NavAction; nextState: NavState; prev: NavState } => {
      const exceeded = state === 'auth' && now() - armedAt > AUTH_MAX_MS
      const prev = state
      const { action, nextState } = navDecision(state, url, exceeded)
      if (nextState === 'auth' && (state !== 'auth' || exceeded)) armedAt = now()
      state = nextState
      return { action, nextState, prev }
    }

    wc.on('will-navigate', (event, url) => {
      const { action, nextState, prev } = step(url)
      if (action === 'external') {
        event.preventDefault()
        void shell.openExternal(url)
        return
      }
      if (action === 'deny') {
        event.preventDefault()
        return
      }
      // action === 'allow'. If this is the popup's sign-in completion edge,
      // stop the onward navigation and hand off to onComplete (reload parent,
      // close popup) rather than letting the popup load the signed-in app.
      if (onComplete && popupCompletion(prev, nextState)) {
        event.preventDefault()
        onComplete()
        return
      }
      // Joining a Meet room launches the default browser instead of the call
      // running in-pane. `prev` is the state the hop was evaluated in, so a
      // Google host disarming a federated auth chain (prev === 'auth') is never
      // diverted.
      if (shouldBounceMeetExternal(pane, prev, action, url)) {
        event.preventDefault()
        void shell.openExternal(url)
        // In the Meet pane the web app has already flipped to its "joining…"
        // overlay; since we blocked the in-pane navigation it would hang there.
        // Send the pane back to the Meet start screen (deferred so we don't
        // re-enter navigation from inside will-navigate). Other panes simply
        // had their navigation cancelled and stay where they were.
        if (pane === 'meet') {
          setImmediate(() => {
            try {
              void wc.loadURL(PANE_URLS.meet)
            } catch {
              // A destroyed/racing webContents must not crash the bounce path.
            }
          })
        }
        return
      }
      // The navigation proceeds in-pane. The login-wall fallback still fires on
      // accounts.google.com markers, which remain observable here since
      // accounts.google.com is now allowed in-pane.
      if (pane !== undefined && hostOf(url) === 'accounts.google.com') {
        const lower = url.toLowerCase()
        if (LOGIN_WALL_MARKERS.some((m) => lower.includes(m))) signalFallback(pane, url, SIGNIN_FALLBACK_MESSAGE)
      }
    })

    // Post-commit: navigation already happened, so no preventDefault/openExternal
    // is possible or wanted — only track state and, for popups, fire the
    // completion edge that a server-side redirect landed us on.
    wc.on('did-navigate', (_event, url) => {
      const { nextState, prev } = step(url)
      if (onComplete && popupCompletion(prev, nextState)) onComplete()
    })
  }

  // Bring the parent pane back to its signed-in state after its auth popup
  // finishes. The popup and the pane share `sess`, so by the time we get here
  // the sign-in cookies are already in the session — reloading the pane's own
  // webContents is all it takes to flip it from logged-out to signed-in. A
  // successful reload repaints the native WebContentsView over any stale
  // fallback banner underneath (see signalFallback), so no extra clear-banner
  // IPC is needed for the same-pane case. If an earlier fallback had already
  // dropped this pane's view (recreate-on-fault path), there is nothing to
  // reload: recreate it via setPane, but only when this pane is the active one
  // — recreating a background pane would resurrect a view the user isn't
  // looking at and, worse, could steal the foreground (setPane calls
  // addChildView). setPane also emits shell:paneChanged for that recreate.
  function completePopup(pane: EmbeddedPane): void {
    const view = views.get(pane)
    if (view) {
      try {
        view.webContents.reload()
      } catch {
        // A destroyed/racing webContents must not crash the completion path.
      }
      return
    }
    if (activePane === pane) setPane(pane)
  }

  // Own an auth popup's lifecycle for the pane that spawned it. Two mutually
  // exclusive completion paths, deduped by a single `completed` flag so a
  // nav-completion that then closes the window doesn't reload the pane twice:
  //   (a) completion-by-navigation: the nav guard hits the auth->strict edge
  //       (onComplete) — reload the parent pane and close the popup so it never
  //       becomes a detached app window. popup.close() re-enters via 'closed',
  //       which the flag then no-ops.
  //   (b) completion-by-close: the user (or Google) closes the popup before any
  //       auth->strict edge — reload the parent pane once so it isn't stranded
  //       in the logged-out state.
  function handleAuthPopup(popup: BrowserWindow, pane: EmbeddedPane): void {
    // The popup gets a window-open policy of its own: it never spawns nested
    // windows. An allowed Google https URL (isAllowedPaneUrl — the same guard
    // as shell:openExternal) is handed to the default browser; anything else
    // is dropped outright. Always-deny is deliberately conservative: the auth
    // chain lives in this popup's in-place navigations (nav guard below), so a
    // window.open from mid-chain content is never something we need to host.
    popup.webContents.setWindowOpenHandler(({ url }) => {
      if (isAllowedPaneUrl(url)) void shell.openExternal(url)
      return { action: 'deny' }
    })

    let completed = false
    const complete = (viaNav: boolean): void => {
      if (completed) return
      completed = true
      completePopup(pane)
      if (viaNav) {
        try {
          popup.close()
        } catch {
          // Already-closing/destroyed popup: the 'closed' handler (guarded by
          // `completed`) is a no-op, so swallowing this is safe.
        }
      }
    }
    attachNavGuard(popup.webContents, 'auth', undefined, () => complete(true))
    popup.on('closed', () => complete(false))
  }

  function wireView(view: WebContentsView, pane: EmbeddedPane): void {
    const wc = view.webContents

    // Auth popups on accounts.google.com open as real windows (same session);
    // any other target goes to the user's default browser. Once created, the
    // popup's webContents gets the same auth-chain guard, seeded in auth mode
    // so a federated IdP redirect inside the popup stays in-pane too.
    wc.setWindowOpenHandler(({ url }) => {
      if (hostOf(url) === 'accounts.google.com') {
        return {
          action: 'allow',
          overrideBrowserWindowOptions: {
            webPreferences: { session: sess, contextIsolation: true, nodeIntegration: false, sandbox: true },
          },
        }
      }
      void shell.openExternal(url)
      return { action: 'deny' }
    })

    wc.on('did-create-window', (popup) => {
      handleAuthPopup(popup, pane)
    })

    // In-place navigation follows the auth-chain state machine: Google origins
    // in-pane, foreign hosts to the browser, but any https hop of a live
    // federation chain kept in-pane (see navDecision).
    attachNavGuard(wc, 'strict', pane)

    wc.on('did-fail-load', (_event, errorCode, _desc, validatedURL, isMainFrame) => {
      // -3 (ERR_ABORTED) fires on ordinary in-app navigations/redirects and is
      // not a real load failure — ignore it to avoid spurious fallback banners.
      if (isMainFrame && errorCode !== -3) signalFallback(pane, validatedURL || PANE_URLS[pane], LOAD_FALLBACK_MESSAGE)
    })
  }

  function ensureView(pane: EmbeddedPane): WebContentsView {
    const existing = views.get(pane)
    if (existing) return existing
    const view = new WebContentsView({
      webPreferences: { session: sess, sandbox: true, contextIsolation: true, nodeIntegration: false },
    })
    wireView(view, pane)
    void view.webContents.loadURL(PANE_URLS[pane])
    views.set(pane, view)
    return view
  }

  function reposition(): void {
    if (activePane === 'mail') return
    const view = views.get(activePane)
    if (!view) return
    const { width, height } = win.getContentBounds()
    view.setBounds(paneBounds(width, height))
  }

  function setPane(pane: Pane): void {
    activePane = pane
    if (pane === 'mail') {
      for (const view of views.values()) win.contentView.removeChildView(view)
    } else {
      const view = ensureView(pane)
      for (const [p, v] of views) if (p !== pane) win.contentView.removeChildView(v)
      win.contentView.addChildView(view)
      reposition()
    }
    win.webContents.send('shell:paneChanged', pane)
  }

  // A parallel task may register a stub shell:setPane; replace it either way.
  ipcMain.removeHandler('shell:setPane')
  ipcMain.handle('shell:setPane', (_event, pane: Pane) => {
    setPane(pane)
  })

  ipcMain.removeHandler('shell:openExternal')
  ipcMain.handle('shell:openExternal', (_event, url: string) => {
    if (isAllowedPaneUrl(url)) void shell.openExternal(url)
  })

  // Single bounds code path, re-run on every geometry change to avoid flicker.
  win.on('resize', reposition)
  win.on('maximize', reposition)
  win.on('unmaximize', reposition)
  win.on('restore', reposition)
  win.on('enter-full-screen', reposition)
  win.on('leave-full-screen', reposition)
}
