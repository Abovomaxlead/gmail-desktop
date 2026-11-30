# Profile photos in recipient suggestions — design

**Date:** 2026-07-14
**Status:** Approved (scope: directory photos + enrich history matches; no new OAuth scope)

## Goal

Recipient-autocomplete rows show the person's Google profile photo where available, falling back to the existing colored-initials treatment. No new OAuth scope: photos come from the directory search the app already performs.

## Data

- `people:searchDirectoryPeople` gains `photos` in its `readMask`. `mapDirectoryResponse` maps the first non-default photo (`photos[].default === true` means Google's placeholder silhouette — treat as none) to `photoUrl: string | null` on `DirectoryPerson`.
- `ContactSuggestion` gains `photoUrl: string | null`; the contacts store always produces `null` (mail contains no photos).
- `mergeSuggestions` carries directory `photoUrl` into appended rows AND enriches deduped local rows: when a local suggestion's email case-insensitively matches a directory result, the local row (which wins the dedupe) gets that result's `photoUrl`. This is the "domain-match": history contacts who are in the org directory get their photo with zero extra API calls.

## Photo loading

Photo URLs are Google-hosted and may require auth. The renderer never hotlinks:
- New IPC `avatar:get(accountId, url)` in the main process — fetches with the account's bearer token, 3s timeout, returns a `data:` URL (or `null` on any failure, silently). Guard: only `https://` URLs on `googleusercontent.com` hosts are fetched; anything else → `null`.
- Per-account in-memory LRU (cap 100) keyed by URL; evicted on account remove/reconnect alongside the directory cache.
- Renderer: a small `Avatar` piece in RecipientField renders the photo when `avatar:get` resolves, else the `hashColor` initials circle (same pattern as ThreadReader's sender avatar). No layout shift: fixed-size circle either way.

## Testing

- `mapDirectoryResponse` photo cases: photo present, default-flagged photo → null, no photos array → null.
- `mergeSuggestions`: photoUrl carried on appended rows; local row enriched on dedupe match; local row without directory match stays null.
- IPC/DOM wiring manual: photos visible for colleagues, initials for externals, no broken-image flash offline.

## Out of scope

Other Contacts API (external contacts' photos — extra scope), photos in the thread reader/list, disk caching.
