# Organisation-directory autocomplete — design

**Date:** 2026-07-14
**Status:** Approved (user enabled the People API on the GCP project)

## Goal

Recipient autocomplete currently suggests only addresses mined from synced mail (`contacts:suggest`), so colleagues the user never corresponded with don't appear. Add the Google Workspace **domain directory** as a second suggestion source so everyone in the organisation is findable while composing.

## Data source

Google People API directory search:

```
GET https://people.googleapis.com/v1/people:searchDirectoryPeople
    ?query=<typed text>
    &readMask=names,emailAddresses
    &sources=DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE
    &pageSize=10
Authorization: Bearer <existing account token>
```

- New OAuth scope appended to `GMAIL_SCOPES` (src/main/auth/oauth.ts:10): `https://www.googleapis.com/auth/directory.readonly`.
- Scope addition follows the existing precedent (gmail.settings.basic): existing accounts keep working for mail; directory search returns 403 until the user reconnects, surfaced by the existing per-account reconnect machinery. No new banner work.

## Behavior

- RecipientField (composer To/Cc) already queries `contacts:suggest` as the user types. From 2 typed characters it ALSO calls a new `contacts:searchDirectory` IPC in parallel.
- Merge for display: **local-history suggestions first (existing ranking untouched), then directory-only results**, deduplicated case-insensitively by email address. Directory results never outrank someone the user actually mails — muscle memory wins.
- A pure `mergeSuggestions(local, directory)` function owns dedupe + ordering (unit-tested; node-env vitest).
- Dropdown rendering unchanged (name + email are data, not UI copy). No new user-facing strings expected; if any label is added it goes through i18n en+nl per the localizing-ui-strings skill.

## Main process

- New `src/main/google/people.ts`: `searchDirectory(token, query): Promise<DirectoryPerson[]>` — thin fetch wrapper, maps `people[].names[0].displayName` + `people[].emailAddresses[].value` to `{ name, email }`, tolerating missing names.
- New IPC `contacts:searchDirectory(accountId, query)` beside `contacts:suggest` (src/main/ipc.ts:238), reusing the account token provider the Gmail client uses.
- **Caching:** per-account LRU keyed by normalized query, 60 s TTL (mirror the `contacts:suggest` cache pattern). Queries shorter than 2 chars return `[]` without a network call.

## Failure handling (silent degradation — composing must never break)

- 403 (scope missing pre-reconnect, People API disabled, or admin directory sharing off) → return `[]`, log once per account per session.
- Non-Workspace/consumer account (no domain directory) → same as above.
- Network errors/timeouts (3 s cap) → `[]`; local suggestions still shown.

## Testing

- `mergeSuggestions`: table-driven — dedupe (local wins), ordering, case-insensitive email compare, empty inputs.
- People response mapping: fixture JSON → `{name,email}[]`, missing-name tolerance, empty `people` array.
- Cache/short-query guard if extracted as pure logic; IPC/fetch wiring verified manually (directory results appear after reconnect; graceful empty before).

## Out of scope

- Admin SDK directory (needs admin consent), profile photos, org-unit/job-title display, offline directory sync.
