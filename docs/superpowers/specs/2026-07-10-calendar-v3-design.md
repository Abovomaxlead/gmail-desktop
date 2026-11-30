# Google Calendar Client (v3) — Design

Date: 2026-07-10
Status: Superseded (2026-07-14) by `2026-07-14-calendar-pane-design.md` — the
embedded-pane approach was chosen instead. Kept for history and as the starting
point should a native calendar client be revisited.
Builds on: v2 sync-engine architecture (`2026-07-10-gmail-native-v2-design.md`)

## Summary

A full Google Calendar client inside gmail-native: month/week/day views,
event CRUD with recurrence, invites & RSVP (including RSVP cards on invite
mail in the reader), reminder notifications, and multiple/shared calendars —
per connected account. Same discipline as mail: **the renderer never talks
to Google**; events live in SQLite, kept fresh by a syncToken delta loop in
the main process.

## Decisions made

| Decision | Choice |
|---|---|
| Depth | Full client (not a sidebar companion) |
| Order | Calendar is v3; Drive follows as v4 |
| Data flow | **Sync engine like mail**: SQLite + Calendar API `syncToken` delta loop; UI reads the store |
| v3 scope | Views + event CRUD, invites/RSVP + mail cards, reminders/notifications, multiple & shared calendars — all four |
| App shell | New left **nav rail**: Mail / Calendar (Drive joins in v4); each product a top-level view |

## Auth

- New OAuth scope: `https://www.googleapis.com/auth/calendar` (calendar list
  + events read/write, covers RSVP). Added to the consent request; existing
  accounts flip to `reconnect_needed` once on upgrade and re-consent via the
  existing one-click flow.
- Same token store, cipher, and refresh dedup as mail.

## Architecture

```
main/
  gcal/        typed Calendar REST client (reuses retry/backoff + GmailApiError pattern)
  store/       calendars, events, calendar_sync_state tables
  sync/        calendar delta loop (syncToken), reminder wake scheduler
  ipc          queries (events in range, calendar list) + commands (CRUD, RSVP, toggle calendar)
renderer/
  nav rail; Calendar view: month/week/day grids, event dialog, calendar rail
```

## Data model

- `calendars` — account_id, id, summary, color, access_role, selected
  (local toggle), is_primary
- `events` — account_id, calendar_id, id, summary, location, description,
  start_at / end_at (epoch ms) + all_day flag, status, organizer,
  attendees (JSON incl. self responseStatus), recurring_event_id,
  recurrence (JSON, series master only), reminders (JSON overrides +
  use_default flag), updated_at
- `calendar_sync_state` — per (account, calendar): sync_token,
  window_synced flag
- Recurring events are stored as **expanded instances**
  (`singleEvents=true`) so views render straight from SQL; the series
  master's rule is kept for "edit whole series".

## Sync

- Window: **90 days back → 12 months forward**.
- Per account each tick (reuses the v2 sync loop cadence): refresh
  `calendarList`; for each selected calendar run the delta:
  `events.list(syncToken)` → upsert/delete instances → store new token.
- First run (or token expired, HTTP **410 GONE**): full windowed fetch
  (`timeMin/timeMax`, paginated) then capture the fresh token — the
  re-baseline path is first-class, like mail's 404 handling.
- Writes are **server-first**: create/update/delete/RSVP call the API, then
  update the store, then notify — never optimistic-ahead-of-Google.

## Views & CRUD

- Month, week, day grids; click/drag on the grid creates a draft event;
  clicking an event opens the editor (title, calendar, start/end + all-day,
  location, description, attendees, recurrence, reminders).
- Recurrence editing offers **"this event"** (instance patch) and
  **"all events"** (series master patch); "this and following" is out of
  scope for v3.
- Calendar rail: all calendars color-coded with checkboxes; toggling
  `selected` includes/excludes them from views and sync.
- Deleting an event you organize offers cancellation notices to attendees
  (`sendUpdates=all`).

## Invites & RSVP

- Events where the user is an attendee show **Accept / Maybe / Decline**;
  responding patches the user's own attendee `responseStatus`
  (server-first) with `sendUpdates=all`.
- **Mail RSVP cards:** messages containing a `text/calendar` part or `.ics`
  attachment render a card in ThreadReader (summary, time, organizer,
  current response state) with the same three buttons. The card resolves
  the event by iCalUID (`events.list(iCalUID=…)`); if Google hasn't
  auto-added it, `events.import` first. ICS parsing is a pure shared
  module with fixture tests.
- Creating events with attendees sends real Google invites
  (`sendUpdates=all`).

## Reminders & notifications

- A wake scheduler (same pattern as v2 snooze) scans upcoming instances'
  effective reminders (event overrides, else the calendar's defaults) and
  fires desktop notifications via the v2 notifier; click opens the event in
  Calendar view. Overdue reminders from a closed-app period fire once on
  startup (capped to the last hour to avoid stale spam).

## Testing

Vitest + fixtures, never live Google: sync reducer (delta apply, 410
re-baseline), windowed range queries, ICS parser, RSVP state mapping,
reminder scheduler (overrides vs defaults, overdue-on-startup, DST
boundaries via fixed zones).

## Milestones

1. **Shell + Auth** — nav rail, calendar scope + re-consent, calendarList
   sync, calendar rail with toggles.
2. **Read** — events sync (delta + re-baseline), month/week/day views.
3. **Write** — event CRUD incl. recurrence (instance/series), invites sent.
4. **RSVP** — in-calendar responses + ICS cards in the mail reader.
5. **Remind** — reminder scheduler + notifications. ← *daily-usable line*

## Out of scope for v3

Google Tasks, appointment schedules, "find a time"/suggested times, meeting
rooms/resources, Google Meet conference creation, print, drag-to-move
events on the grid (edit via dialog first), "this and following" recurrence
edits.

## Known risks

- **Scope re-consent**: adding the calendar scope forces one reconnect per
  account (testing-mode 7-day expiry already makes this familiar).
- **Recurrence** is the highest-complexity area even with expanded
  instances; instance-vs-series edit paths need careful fixtures.
- **Workspace admin controls** may gate the Calendar API for the work
  account like they can for Gmail.
- The 12-month forward window means far-future events are invisible; noted
  in UI when navigating past the window (with on-demand fetch as a
  fast-follow).
