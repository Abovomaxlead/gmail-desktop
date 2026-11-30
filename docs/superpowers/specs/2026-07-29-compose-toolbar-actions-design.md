# Compose toolbar: make the remaining buttons work

Date: 2026-07-29
Status: approved
Branch: `worktree-compose-redesign` (PR #20)

## Context

The compose redesign (PR #20) rebuilt the bottom toolbar to match a Gmail reference
screenshot. Several buttons shipped as visual parity only. Verified state on this branch
as of today:

| Control | State |
|---|---|
| Aa (formatting), attach, emoji, discard | works |
| Insert link | works (in-app popover, commit `6c7af46`) |
| Insert signature | works (`insertSignature`, seeded from the live sendAs signature) |
| More options menu | works — full screen, plain text, print, spell check |
| Insert photo (by URL) | **broken** — calls `window.prompt()`, which Electron does not support |
| Insert from Drive | **dead** — no handler |
| Confidential mode | **dead** — no handler |
| Select layout | **dead** — no handler |
| Set up a time to meet | **dead** — no handler |
| Labels (row in more menu) | **dead** — a greyed-out `<div>`, not a button |

`Composer.tsx` is 889 lines and already owns every popover inline.

## Decisions

Confirmed with the user before writing this spec:

1. **Confidential mode is removed, not implemented.** The Gmail API has no support for
   creating confidential-mode messages; the feature exists only in Google's own clients.
   Keeping a disabled button would preserve pixel parity at the cost of a control that can
   never work, so the button and its `Confidential` icon go.
2. **Drive inserts a link, never an attachment.** No download, no 25 MB ceiling, no
   share-permission handling. Matches Gmail's default.
3. **The Meet button becomes "propose times", not "create a meeting".** See the fidelity
   note below.
4. **Layout offers both** a built-in gallery and user-saved templates.
5. **Labels** becomes a real submenu that applies labels to the sent message.

### Meet fidelity limitation (explicitly accepted)

In Gmail, "offer times you're free" is partly server-side: the recipient clicks a slot and
Google books it, and the slot then disappears for everyone else. That booking loop needs a
Google backend this app does not have.

What we build instead: read the sender's calendar via `freebusy.query`, let the sender tick
open slots, and insert them as a formatted list where each slot links to a prefilled
`calendar.google.com/calendar/render?action=TEMPLATE` URL. The recipient gets a one-click
"add to calendar" per slot. **Slots are not held or invalidated when someone books one** —
two recipients can pick the same time. The user accepted this trade-off.

## Scope

### 1. Remove confidential mode

Delete the button from the toolbar, drop the `Confidential` export from `icons.tsx` if it
has no other consumer, and remove the `composer.confidentialMode` key from `nl.ts`/`en.ts`.
i18n parity is TS-enforced (`nl: Record<keyof typeof en, string>`), so both files must move
together.

### 2. Fix insert photo

Replace the `prompt()` call with a popover built the same way as the existing link popover:

- Single "image address" field, plus Cancel / Apply.
- Enter applies, Escape cancels.
- Stash the in-body caret `Range` on open (`bodyRef.current?.contains(sel.anchorNode)`
  guard, as `openLinkDialog` does), restore it before inserting.
- Bare addresses get `https://` prepended; the `src` is attribute-escaped.
- **Only `http:` and `https:` are accepted.** Anything else — `javascript:`, `data:`,
  `file:` — is rejected and the popover shows an inline error instead of inserting.
  (`data:` is excluded deliberately: it is legitimate for inline images in general, but
  insert-by-URL is an address field, and accepting it would let a paste embed an arbitrary
  multi-megabyte payload in the message body.)

The scheme guard becomes a small shared helper, `src/shared/urls.ts`, used by both the
image and link popovers. Note for later: `worktree-ai-assistant-spec` has an equivalent
`safeHref` in its markdown renderer, which does **not** exist on this branch. The two
should be collapsed into this shared helper whenever those branches meet — do not try to
import across branches now.

### 3. Drive picker (link only)

**Scope:** `https://www.googleapis.com/auth/drive.readonly` (new).

**Main process** — new `src/main/drive/client.ts`:

- `listRecent(accountId, pageSize)` → `files.list` ordered by `modifiedTime desc`.
- `search(accountId, query)` → `files.list` with `name contains '<q>'`.
- Both request `fields=files(id,name,mimeType,modifiedTime,webViewLink,iconLink)`.
- Reuse the existing per-account token path (`providerFor(ctx, id).getAccessToken()`),
  including `AuthNeededError` handling, so an account without the new scope surfaces the
  normal reconnect prompt rather than a raw 403.

**IPC:** `drive:listRecent`, `drive:search`, mirrored on the preload `api`.

**Renderer** — `DrivePicker` popover: search field, result rows (type icon, name, modified
date). Selecting a file inserts a Gmail-style chip into the body: an anchor to
`webViewLink` carrying the file icon and name, `target="_blank" rel="noopener noreferrer"`.
Name is HTML-escaped; href is attribute-escaped.

Recipients without access see Google's normal request-access page. We do not inspect or
change sharing.

### 4. Propose times

**Scope:** `https://www.googleapis.com/auth/calendar.readonly` (new). This is a subset of
the full `calendar` scope that `worktree-agenda-sideview` (#15) adds, so the two branches
do not conflict — whichever merges second, the union is still valid and Google's consent
screen deduplicates.

**Main process** — new `src/main/calendar/freebusy.ts`:

- `queryFreeBusy(accountId, timeMin, timeMax)` → Calendar `freebusy.query` on the primary
  calendar.
- `openSlots(busy, opts)` — **pure function, the testable core.** Given busy intervals plus
  `{ workdayStart, workdayEnd, slotMinutes, days, timeZone }`, return the free slots. Handles
  overlapping and adjacent busy blocks, skips weekends, skips slots already in the past, and
  drops remainders shorter than `slotMinutes`.

Defaults: next 7 calendar days, 09:00–17:00 local, 30-minute slots. Not user-configurable in
this iteration.

**IPC:** `calendar:openSlots`.

**Renderer** — `TimeSlotPicker` popover: day columns with checkbox slots, a running count,
and Insert. Inserting writes an `<ul>` where each item is
`<a href="https://calendar.google.com/calendar/render?action=TEMPLATE&text=…&dates=…">`,
with `dates` as `YYYYMMDDTHHMMSSZ/YYYYMMDDTHHMMSSZ` in UTC and `text` seeded from the
compose subject. All query parameters are URL-encoded; the visible slot label is localized
and HTML-escaped.

The button's tooltip and aria-label change from "set up a meeting" to "propose times"
(`composer.setUpMeeting` → `composer.proposeTimes`, both locales).

### 5. Layout picker

Two tabs in one popover.

**Built-in gallery** — 5 templates in `src/renderer/src/components/compose/templates.ts`
as plain HTML strings: blank/business, announcement, newsletter, invitation, thank-you. No
external images or fonts; inline styles only, so they survive Gmail's sanitizer and the
app's own rendering. Localized display names; the template bodies themselves ship in both
locales.

**Saved templates** — new table, migration index 11 on this branch:

```sql
CREATE TABLE IF NOT EXISTS compose_templates (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  html TEXT NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
```

`IF NOT EXISTS` is deliberate. `worktree-ai-assistant-spec` adds `ai_chats` at the same
index 11, so a database carried between branches can sit at a `user_version` that skips this
migration — the drift `src/main/store/db.ts:199` documents. Guarding the DDL keeps the open
path idempotent either way.

Store module `src/main/store/compose_templates.ts` (list / create / rename / delete) and IPC
`templates:*`. The picker offers "save current message as template", rename, and delete.

**Applying a template replaces the body but preserves the signature.** Today the signature
is unmarked: `App.newComposeSeed` (App.tsx:1160) returns `<br><br>${signatureHtml}` and
`Composer.insertSignature` inserts `<br>${signatureHtml}`, so there is nothing in the DOM
that identifies where the signature starts. Preserving it therefore needs a marker first:

- Wrap the signature at both insertion points in `<div data-signature="1">…</div>`.
- On template apply, query `[data-signature="1"]` in the body, detach it, replace the body
  with the template HTML, then re-append it.
- If no marker is found (an old draft, or a signature the user hand-edited out of its
  wrapper), replace the body without re-appending — do not guess at the boundary by
  matching text.

The wrapper ships in the sent MIME, which is harmless and matches what other clients do.

### 6. Labels submenu

Turn the greyed-out row into a real submenu listing the account's user labels with
checkboxes. Selection is held in composer state, persisted onto the draft so it survives a
restart, and applied after send via `messages.modify` with the chosen `labelIds`. This needs
no new scope — `gmail.modify` is already granted.

If the modify call fails, the message has still been sent; surface a non-blocking toast
rather than an error dialog, and do not retry automatically.

### 7. Structural change

Four more inline popovers would push `Composer.tsx` past 1,300 lines. Extract to
`src/renderer/src/components/compose/`:

`LinkPopover`, `ImagePopover`, `DrivePicker`, `TimeSlotPicker`, `LayoutPicker`, `LabelMenu`.

Each takes a narrow prop interface — current value(s), `onApply`, `onClose` — and owns no
composer state. `Composer.tsx` stays the state owner and the only place that touches
`bodyRef`/`format()`; popovers hand back plain values and never reach into the editable
body themselves. Moving the existing link popover out is part of this work, not a separate
refactor.

Every new file gets a header comment per the `documenting-files` convention, and every new
user-visible string goes through `t()` in both locales per `localizing-ui-strings`.

## Out of scope

- Confidential mode (impossible via the API).
- Drive files as real attachments; Drive permission management.
- Holding, expiring, or invalidating proposed time slots when a recipient books one.
- Configurable working hours, slot length, or calendar selection for the slot finder.
- Non-primary calendars.
- Rich template editing — saved templates capture the current body verbatim.

## Testing

Vitest, node environment, `tests/*.test.ts`. This project has no React component tests
(zero `.tsx` test files) by convention, so UI correctness is covered by typecheck, build,
and the user's manual smoke.

Unit tests:

- `openSlots` — the main target. Overlapping busy blocks, adjacent blocks, all-day busy,
  empty calendar, past slots, sub-minimum remainders, weekend skipping, DST boundary.
- Calendar template URL construction — UTC date formatting, parameter encoding.
- Drive chip HTML — name escaping, href escaping.
- `src/shared/urls.ts` — bare host gets `https://`, existing scheme preserved,
  `javascript:` / `data:` / `file:` rejected, case and whitespace variations
  (`JavaScript:`, leading control characters) rejected too.
- Template HTML application — signature preserved via the `data-signature` marker, body
  replaced, and the no-marker fallback replaces without re-appending.
- `compose_templates` store CRUD and the migration.
- Label application after send, including the failure path.

Regression risk to watch: adding a migration has previously broken `db.test.ts`'s
`user_version` assertion and the settings-store fixture. Run the **full** suite after each
task — focused runs have missed exactly this before.

## Phasing

Independent enough to land as separate commits on PR #20, in this order:

1. Remove confidential mode; fix insert photo. (No new scope, no backend.)
2. Extract existing popovers into `components/compose/`. (Pure refactor, suite must stay green.)
3. Layout picker + `compose_templates` migration. (No new scope.)
4. Labels submenu. (No new scope.)
5. `drive.readonly` scope + Drive picker.
6. `calendar.readonly` scope + propose times.

Steps 1–4 need no reconnect. Steps 5–6 add scopes, so the user reconnects once after both
land rather than twice.
