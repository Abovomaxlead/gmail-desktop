# Open Meet Links in the Meet Pane — Design

Date: 2026-07-15
Status: ABANDONED (2026-07-15) — Luca reversed the decision: Meet links must
always open in the external browser, never in an in-app pane. The Meet rail
pane stays, but loose Meet links (including in-place navigation) are bounced to
the default browser. See `2026-07-15-meet-always-external-design.md`.
Builds on: `2026-07-14-calendar-pane-design.md` (the embedded-pane machinery)

## Summary

When the user opens a Google Meet link anywhere in the app, load it inside the
in-app **Meet pane** instead of handing it to the external browser. A single
pure predicate (`isMeetUrl`) is applied at every point where the app currently
calls `shell.openExternal` for a link the user clicked; a Meet URL is routed to
the Meet pane via a new `openInMeetPane(url)`. If the Meet pane already shows an
active meeting, a native confirmation dialog warns before leaving it.

## Current behavior

Meet links (`meet.google.com/...`) always open in the external browser today:

- **From an email** — the reader iframe uses `<base target="_blank">`, so every
  link opens as a popup. The main window's `setWindowOpenHandler`
  (`src/main/index.ts`) does `shell.openExternal(url)` and denies the window.
- **From the Calendar/Chat pane** — "Join with Google Meet" opens a new tab
  (`window.open`), caught by the pane view's `setWindowOpenHandler`
  (`src/main/shell/panes.ts`); a non-`accounts.google.com` host falls through to
  `shell.openExternal(url)`. In-place navigations to a Meet URL would instead
  hijack the current pane (via `navDecision` → `allow`).

## Decision

Scope (confirmed with Luca): **any `meet.google.com` link, from anywhere in the
app**, routes to the Meet pane. One uniform rule at every interception point.

## Architecture

`initPanes(win)` returns a small controller `{ openInMeetPane }`. The Meet
`WebContentsView`, the `views` map and `setPane` live in the `initPanes`
closure, so `openInMeetPane` is defined there and exposed for callers outside
the module (the main-window handler in `index.ts`). Everything else stays as it
is.

### New pure predicates (`src/main/shell/panes.ts`, unit-tested)

- `isMeetUrl(url)` — `true` iff the URL parses, is `https`, and its host is
  exactly `meet.google.com` (case-insensitive). Same URL-API parsing as
  `isAllowedPaneUrl`, so userinfo@ and suffix-confusion look-alikes
  (`meet.google.com.evil`, `notmeet.google.com`) are rejected.
- `isMeetMeetingUrl(url)` — `isMeetUrl(url)` **and** the path is a Google
  meeting code, matching `/^\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/`. The Meet
  home/landing (`meet.google.com/`) does not match.
- `shouldWarnBeforeMeet(currentMeetUrl, newUrl)` — `true` iff `currentMeetUrl`
  is a meeting URL (`isMeetMeetingUrl`) **and** `newUrl` is a *different*
  meeting than the current one. Returns `false` when there is no current
  meeting (null / home / non-meeting URL) or when the incoming URL is the same
  meeting. This is the pure decision behind the "you're in a call" warning;
  detecting an actual in-progress call from outside the web app is not possible,
  so the loaded meeting-code URL is the heuristic.

### `openInMeetPane(url)` (impure wiring inside `initPanes`)

1. Read the Meet view's current URL (if a Meet view exists), else `null`.
2. If `shouldWarnBeforeMeet(currentUrl, url)`, show a native confirmation
   dialog (`dialog.showMessageBox`, type `question`, two buttons). On cancel,
   do nothing — the current meeting stays; do not switch panes.
3. Otherwise (or on confirm): ensure the Meet view exists, `loadURL(url)` the
   specific meeting into it, and `setPane('meet')` to bring it forward.

A native OS dialog is used deliberately: the Meet pane is a `WebContentsView`
that paints over the renderer, so a renderer-side modal would be hidden beneath
it. The native dialog sits above the window.

### Interception points — same rule everywhere: Meet URL → pane, else unchanged

1. **Main window** `setWindowOpenHandler` (`src/main/index.ts`) — email links.
   `index.ts` keeps the controller returned by `initPanes` and, for a Meet URL,
   calls `openInMeetPane(url)` (still returning `{ action: 'deny' }`); all other
   URLs keep `shell.openExternal`.
2. **Pane view** `setWindowOpenHandler` (`panes.ts`, `wireView`) — Calendar/Chat
   "Join with Meet" popups. `accounts.google.com` still opens the auth popup; a
   Meet URL now calls `openInMeetPane`; anything else still `shell.openExternal`.
3. **In-place navigation** (`panes.ts`, `attachNavGuard` `will-navigate`) — a
   safety net for a Meet link that navigates in place rather than via popup.
   Only when the guard is in `strict` state (never mid-auth) **and** the pane is
   not already `meet` **and** the target `isMeetUrl`: `preventDefault` and
   `openInMeetPane(url)`. This never fires inside the Meet pane itself, so
   normal Meet navigation is untouched.

### Deliberately unchanged

- The fallback banner's "Open in browser" button (`shell:openExternal` IPC in
  `panes.ts`) stays a literal external open. Rerouting it would loop: the pane
  just failed, so sending its URL back into the pane would fail again.
- `PANE_URLS.meet` (the root the Meet pane loads when opened from the rail) is
  unchanged; `openInMeetPane` overrides the loaded URL only for a specific
  meeting.

## Testing

Pure predicates, exhaustively (matching the existing `panes.test.ts` style):

- `isMeetUrl` — `https://meet.google.com/`, `.../abc-defg-hij` → true; other
  Google hosts (`chat`/`calendar`/`accounts`), `meet.google.com.evil`,
  `notmeet.google.com`, `http://`, userinfo tricks, garbage → false.
- `isMeetMeetingUrl` — meeting-code path → true; root, `/landing`, non-Meet
  host → false.
- `shouldWarnBeforeMeet` — current meeting + different meeting → true; current
  meeting + same meeting → false; null / home / non-meeting current → false.

The Electron wiring (window-open handlers, the dialog, `loadURL`/`setPane`)
stays a thin shell over these predicates, consistent with the rest of
`initPanes` (electron is stubbed under vitest, so the wiring is not unit-tested;
the routing *decisions* are).

## Out of scope

- Generalizing to "open any Google-app link in its matching pane"
  (chat→chat, calendar→calendar). The predicate/controller shape leaves room for
  it, but only Meet is wired now.
- Detecting a genuine in-progress call (mic/camera active) — not observable from
  outside the embedded web app; the loaded meeting-code URL is the heuristic.
- A styled in-app warning modal instead of the native dialog.

## Known risks

- **Heuristic warning** — `shouldWarnBeforeMeet` keys off the loaded URL, not
  real call state. Opening a second meeting while merely *sitting on* a meeting
  page (not actively joined) still warns; accepted as the safe default.
- **Meeting-code pattern drift** — if Google changes its meeting-URL shape, the
  warning heuristic (and only the warning) degrades to "never warn" for the new
  shape. Routing still works, since it keys off `isMeetUrl`, not the code.
