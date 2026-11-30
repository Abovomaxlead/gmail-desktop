# Meet Calls Open Externally, the Meet App Stays In-App — Design

Date: 2026-07-15
Status: Approved (with Luca)
Supersedes: `2026-07-15-meet-in-app-design.md` (the reversed in-app-pane idea)

## Summary

Google Meet stays usable **inside** the app as an embedded pane — you can open
the Meet pane and see your meetings. But **joining an actual meeting room** opens
in the **external browser**, never in the pane. The distinction is the URL:

- `meet.google.com/` and the Meet app routes → load in the in-app Meet pane.
- `meet.google.com/<code>` (a real meeting room, Google's `xxx-yyyy-zzz`
  format) → open in the default browser.

So it is only the *call* that leaves the app, not the whole Meet pane.

(History, all 2026-07-15: this reversed twice. First plan embedded the call in a
pane; then "Meet always external"; then the launcher (no pane at all). Luca's
final clarification: keep the Meet pane, send only the joined meeting external.)

## Behavior

- **Meet rail button / Meet pane** — unchanged from the pane machinery: clicking
  Meet in the rail opens the embedded Meet pane on `meet.google.com`. Camera/mic
  (`media`) permission stays granted to `meet.google.com` so the Meet app works
  normally in-pane.
- **Joining a meeting** — whenever a navigation targets a meeting-room url
  (`isMeetMeetingUrl`), it opens in the external browser instead of loading in
  the pane. This holds from every embedded pane, **including the Meet pane
  itself**, and via both interception paths:
  - *In-place navigation* (`will-navigate`) — bounced by
    `shouldBounceMeetExternal` (below).
  - *Popup / `window.open`* — already handled: the pane view's
    `setWindowOpenHandler` sends any non-`accounts` host (so any meeting-room
    popup) to `shell.openExternal`.
  - *Meet-pane reset* — when the bounce fires from the Meet pane, the Meet web
    app has already flipped to its "joining…" overlay; because the in-pane
    navigation is blocked it would hang there. After `openExternal`, the Meet
    pane is reloaded to its start screen (`PANE_URLS.meet`, deferred via
    `setImmediate` to avoid re-entering navigation inside `will-navigate`).
- **Email / Calendar links** — a meeting-room link opens externally through the
  same paths (the reader popup hits the main window handler; a Calendar "Join"
  popup hits the pane window-open handler). Unchanged.

## Pure predicates (`src/main/shell/panes.ts`, unit-tested)

- **`isMeetUrl(url)`** — `true` iff the url parses, is `https`, and its host is
  exactly `meet.google.com`. Same URL-API parsing as `isAllowedPaneUrl`, so
  look-alikes (`meet.google.com.evil`, `notmeet.google.com`) and userinfo tricks
  are rejected.
- **`isMeetMeetingUrl(url)`** — `isMeetUrl(url)` **and** the pathname matches
  `/^\/[a-z]{3}-[a-z]{4}-[a-z]{3}$/` (a meeting room code). The Meet home (`/`),
  `/landing`, `/new`, and malformed codes do not match.
- **`shouldBounceMeetExternal(pane, state, action, url)`** — `true` iff the guard
  is on a real pane (`pane !== undefined`; auth popups pass none), the state is
  `strict` (never mid-`auth`, so a federated sign-in landing on a Google host is
  not diverted), the resolved `action` is `allow`, and `isMeetMeetingUrl(url)`.
  Note there is **no** Meet-pane exemption — joining a room from the Meet pane
  is bounced too.

`attachNavGuard`'s `will-navigate` calls `shouldBounceMeetExternal`; on `true` it
`preventDefault`s and `shell.openExternal(url)`.

## Testing

Pure predicates, in `tests/panes.test.ts` (matching the existing style):

- `isMeetUrl` — `meet.google.com` host → true; other Google hosts, look-alikes,
  userinfo tricks, `http://`, garbage → false.
- `isMeetMeetingUrl` — `.../abc-defg-hij` → true; `/`, `/landing`, `/new`, `/abc`,
  `/abcd-efgh-ijkl`, other hosts → false.
- `shouldBounceMeetExternal` — a meeting from meet/calendar/chat panes → true;
  the Meet home from any pane → false; mid-auth → false; non-Meet url → false;
  non-`allow` action → false; no pane (popup) → false.

Electron wiring stays a thin shell over the predicates (electron is stubbed
under vitest), consistent with the rest of `initPanes`.

## Out of scope

- Non-code meeting entry points (`/lookup/<alias>` nicknamed meetings) — treated
  as app routes and left in-pane; they redirect to a `<code>` room, which is then
  bounced. Only the canonical `xxx-yyyy-zzz` code is matched directly.
- `did-navigate` (post-commit) interception — a server-side redirect that commits
  a room url in place cannot be bounced. The realistic trigger is a click, caught
  by `will-navigate`.
