# Google Calendar Embedded Pane — Design

Date: 2026-07-14
Status: Approved (brainstorm with Luca)
Supersedes: `2026-07-10-calendar-v3-design.md` (the full native-client ambition)

## Summary

Add Google Calendar ("Google Agenda") to gmail-native as a fourth embedded
pane, loading the real `calendar.google.com` web app in a `WebContentsView`
on the existing isolated Google-web session — exactly the pattern already
used for Chat and Meet. No native calendar data, no sync engine, no event
CRUD; the pane *is* the live Google Calendar. The renderer still never talks
to Google directly.

## Decision vs. the v3 native spec

The earlier v3 spec proposed a full native client (local SQLite, `syncToken`
delta loop, event CRUD, RSVP cards, reminder scheduler). That is deliberately
**not** what we're building. WebContentsView with the current pane wiring is
enough: it renders the full Google Calendar UI, handles its own auth via the
shared session, and inherits the login-wall fallback. This spec supersedes the
v3 spec, which is marked superseded rather than deleted (kept for history).

## Architecture

Reuse `src/main/shell/panes.ts` wholesale. Calendar is a new `Pane` value that
loads `https://calendar.google.com` in a `WebContentsView` on the
`persist:google-web` partition, alongside `chat` and `meet`. The existing
machinery covers everything else:

- **URL policy** — `isAllowedPaneUrl` already permits any `https` `*.google.com`
  host, so calendar navigations stay in-pane and non-Google hops go to the
  default browser. No change needed.
- **Auth** — `navDecision`'s auth-chain state machine already handles
  `accounts.google.com` sign-in and federated Workspace IdP round-trips. The
  shared session means Calendar is already signed in if Chat/Meet are.
- **Login-wall / load fallback** — Calendar inherits `signalFallback` and the
  `PaneFallbackBanner` "Open in browser" recovery path unchanged.

## Changes

1. **`src/shared/types.ts`** — extend `Pane` to
   `'mail' | 'chat' | 'meet' | 'calendar'`.
2. **`src/main/shell/panes.ts`**
   - Add `calendar: 'https://calendar.google.com'` to `PANE_URLS`.
   - In `permissionDecision`, extend the `notifications` branch to include
     `calendar.google.com` (still gated by `gate()`), so event-reminder
     notifications from the embedded calendar are allowed. `media` stays
     Meet-only; all other permissions stay denied.
3. **`src/renderer/src/components/Rail.tsx`** — add a `CalendarIcon` (same
   1.8-stroke line-icon style as the others) and a
   `{ id: 'calendar', labelKey: 'rail.calendar', icon: CalendarIcon }` entry.
4. **i18n** — add the `rail.calendar` string in every locale, via the
   localizing-ui-strings skill (do not hand-edit locale files ad hoc).

## Rail order

**Mail · Calendar · Chat · Meet** — Calendar is the highest-use companion to
mail, so it sits directly after it. Order is a one-line array change if we
revisit.

## Testing

The pure predicates are already exhaustively unit-tested; extend them:

- **`permissionDecision`** — `notifications` is granted for
  `calendar.google.com` when the gate is open, and denied when the gate is
  closed. Confirm `media` is still denied for `calendar.google.com`.
- **Rail** — the calendar entry renders with its label and clicking it fires
  `onSelectPane('calendar')`.

No sync/store/API tests: there is no native calendar data to reduce over.

## Out of scope

Everything in the v3 native spec: local event storage, event CRUD, recurrence
editing, invites/RSVP, mail RSVP cards, reminder scheduler, multiple-calendar
toggles. Also: a calendar-specific unread/agenda badge on the rail. If any of
these is wanted later, the v3 spec is the starting point for a native build.

## Known risks

- **Embedded sign-in wall** — Google may block embedded sign-in on
  `calendar.google.com` for some accounts (as it can for Chat/Meet). The
  existing fallback banner handles this; the risk is only that Calendar is
  browser-only for those accounts, not a crash.
- **Notification noise** — allowing notifications means the embedded calendar
  can pop reminders even when the pane is backgrounded. This is intended, and
  still subject to the app-wide notification gate.
