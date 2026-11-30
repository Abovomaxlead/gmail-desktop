# Gmail Settings Parity — Design

User request (2026-07-13): "Search online what settings the original gmail
site has. Rebuilt all the settings in this app." Executed under the
standing no-questions directive; decisions below are the controller's,
grounded in research.

## Research summary (grounding)

Gmail web ("See all settings") tabs: **General, Labels, Inbox, Accounts
and Import, Filters and Blocked Addresses, Forwarding and POP/IMAP,
Add-ons, Chat and Meet, Advanced, Offline, Themes.**

Gmail API surface usable by THIS app (normal consumer OAuth client, no
domain-wide authority), scope `gmail.settings.basic`:
- `users.settings.getVacation/updateVacation` — vacation responder
  (enableAutoReply, responseSubject, responseBodyPlainText/Html,
  restrictToContacts, startTime, endTime).
- `users.settings.filters` — create/delete/get/list (criteria: from, to,
  subject, query, negatedQuery, hasAttachment, size; action:
  addLabelIds, removeLabelIds, forward).
- `users.settings.getImap/updateImap`, `getPop/updatePop`.
- `users.settings.getLanguage/updateLanguage`.
- `users.settings.sendAs` get/list/update on the PRIMARY address
  (signature editing works with settings.basic; creating/verifying
  aliases and updating non-primary addresses require domain-wide
  authority — out of reach).
- `users.settings.getAutoForwarding` — READ works; UPDATE requires the
  restricted `gmail.settings.sharing` scope → read-only display.

Sources: developers.google.com Gmail API reference (users.settings.*),
vacation settings guide, sendAs reference; support.google.com settings
docs.

## Decisions (controller, binding)

1. **Tabbed settings, Gmail-style.** The settings view becomes a
   left-tabbed (or top-tabbed per available width — design task decides,
   default top tabs like Gmail) page with tabs:
   **General · Labels · Inbox · Accounts · Filters & Blocked ·
   Forwarding & POP/IMAP · Appearance · App**.
   Gmail's Add-ons/Advanced/Offline/Chat&Meet tabs are OMITTED (no API /
   not applicable; Chat & Meet live on the rail already). "Themes" maps
   to our **Appearance** tab (theme/accent/density/reading pane).
   **App** is our desktop-specific tab (auto-start, default mail app,
   notifications incl. DND/quiet hours + notification-click, keyboard
   shortcuts toggle, About & What's New).
2. **New OAuth scope `gmail.settings.basic`** added to the auth flow.
   Existing account tokens lack it: any settings API call returning 403
   insufficient-scope marks that account "reconnect to enable Gmail
   settings" (non-blocking banner inside the affected tab; the rest of
   the app is untouched). Reconnect = existing re-auth flow.
3. **Server-side settings are per account** — every server-backed tab
   shows an account switcher strip (reuse account avatars) or applies to
   the ACTIVE account with a clear header ("Settings for x@gmail.com").
   Decision: ACTIVE-account model, one header line, matching how the rest
   of the app works.
4. **Signature migrates to the server.** The Gmail signature (sendAs
   primary) becomes the signature; the existing local `signature` k/v
   setting becomes a per-account CACHE of it (offline display + compose
   seeding). Editing writes server-first (sendAs.update), then cache.
   Accounts without the scope keep the local signature (labeled "local
   only — reconnect to sync with Gmail").
5. **Vacation responder** (General tab): full editor — on/off, subject,
   plain-text body, first-day/last-day (optional), restrictToContacts.
   Server-first via updateVacation.
6. **Filters & Blocked** tab: list existing filters rendered
   human-readably ("Matches: from:foo → Do this: Skip Inbox, Apply
   label X"); create filter (criteria: from/to/subject/has words/
   doesn't have/has attachment + actions: archive (removeLabel INBOX),
   mark read (removeLabel UNREAD), star, apply label, delete (add
   TRASH), never spam (remove SPAM)); delete filter. **Blocked
   addresses** = filters with `from:<addr>` + action addLabelIds TRASH
   presented as a simple blocked-list UI (add/remove). Server-first;
   local store caches the filter list for display.
7. **Forwarding & POP/IMAP** tab: forwarding status read-only (from
   getAutoForwarding; explain why editing needs Gmail web); IMAP and POP
   toggles editable (updateImap/updatePop: enabled/disabled; expunge
   behavior and window fixed to sane defaults, not exposed).
8. **General tab** (server + client mix): language (get/updateLanguage,
   a select of common locales), vacation responder (5), server signature
   (4), plus existing client-side send behaviors that fit Gmail's
   General tab: undo-send window display (informational — the v2
   10s window; make it a select of 5/10/20/30s stored in k/v and used by
   the outbox delay), keyboard shortcuts toggle moves to App tab.
9. **Labels tab**: embeds the EXISTING LabelManager UI (system+user
   label visibility is Gmail-web-only; we show our label management:
   create/rename/delete/color) — restyle to fit the tab, no rebuild.
10. **Inbox tab**: density lives in Appearance; Inbox tab carries
    reading-pane toggle, page-size select (25/50/100 — wires to the
    existing pagination THREADS_PAGE_SIZE, becomes a setting), and
    desktop notifications for new mail (the existing per-account mute
    matrix as checkboxes).
11. **Accounts tab**: the existing per-account rows (avatar color,
    badge, remove) + per-account mute + "Add account".
12. **No migration for k/v settings** (new keys: language cache,
    signature cache per account, undoSendSeconds, pageSize). Filters
    cache: new table `filters_cache` (migration 6, append-only) or
    in-memory per session — DECISION: in-memory per session (filters
    are fetched per tab open; no offline need). NO new migration.
13. **Doctrine unchanged**: renderer never talks to Google; all new API
    calls live in main (`src/main/gmail/settings.ts` client extension +
    IPC per operation); server-first with local cache update after
    success; per-account 403-insufficient-scope detection.

## Out of scope (documented for the user)

- Add-ons, Advanced (experimental features), Offline — Gmail-web-only.
- Inbox category tabs (Primary/Social/Promotions), importance markers,
  stars variants, snippets/personal-level indicators — no public API.
- Send-as aliases creation/verification, delegates, forwarding WRITES,
  S/MIME — require domain-wide authority or restricted scopes.
- Gmail "Themes" backgrounds — our Appearance (dark/accent) stands in.
- Language: UI strings stay English; the language setting edits the
  GMAIL display language server-side only.

## Testing

- TDD pure logic: filter⇄human-readable description mapping,
  blocked-address⇄filter conversion, vacation payload validation
  (start<=end), undo-send seconds wiring, 403-scope-detection predicate.
- Store: settings client methods against the existing fake Gmail client
  harness (server-first ordering per house pattern).
- UI wiring: typecheck/build/suite; GUI verify deferred to user.

## Risks

- `gmail.settings.basic` is a sensitive scope: fine for this personal
  OAuth client in testing mode; a published app would need verification.
  Documented, accepted.
- Re-consent friction: every account needs one reconnect before
  server-backed tabs work. The per-tab banner keeps it non-blocking.
- Filters model impedance: Gmail filter actions are label-set edits; the
  curated action list (6) covers the common cases; arbitrary filters
  display faithfully even if not creatable here.
