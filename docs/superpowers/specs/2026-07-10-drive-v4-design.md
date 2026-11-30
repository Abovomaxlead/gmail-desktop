# Google Drive Client (v4) — Design

Date: 2026-07-10
Status: Approved (brainstorm with Luca)
Builds on: v2 architecture; v3 nav rail (`2026-07-10-calendar-v3-design.md`)

## Summary

A full Google Drive client inside gmail-native: browse/search/preview,
upload/download/organize, sharing, and mail integration (save attachments to
Drive, attach Drive files as links, oversized-attachment offload) — per
connected account. Unlike mail/calendar, Drive is **on-demand + cache**: no
sync loop; the API is queried live with a SQLite metadata cache for instant
back-navigation, Recent, and Starred.

## Decisions made

| Decision | Choice |
|---|---|
| Depth | Full client, third entry in the nav rail (Mail / Calendar / Drive) |
| Data flow | **On-demand + SQLite metadata cache**; no changes-feed sync loop |
| v4 scope | Browse + search + preview, upload/download/organize, sharing, mail integration — all four |
| Shared Drives | Read-only browsing in v4; managing content inside them is out of scope |

## Auth

- New OAuth scope: `https://www.googleapis.com/auth/drive` (full — required
  to organize and share files the app didn't create). One re-consent per
  account via the existing reconnect flow (can ride the same re-consent as
  v3's calendar scope if built in sequence).

## Architecture

```
main/
  gdrive/      typed Drive REST client (files, permissions, resumable uploads)
  store/       drive_files metadata cache, drive_transfers queue
  sync/        upload/download worker (queue pattern from outbox/transfers)
  ipc          folder listing, search, file ops, share ops, transfer control
renderer/
  Drive view: folder tree + file list + toolbar, preview modal, share dialog
```

The renderer never talks to Google; file bytes stream only through the main
process.

## Data model

- `drive_files` (cache) — account_id, id, name, mime_type, parents (JSON),
  size, modified_at, starred, trashed, web_view_link, icon_link,
  can_download/can_share flags, cached_at
- `drive_listings` (cache) — account_id, folder_id (or synthetic key:
  `recent`, `starred`, `shared-with-me`, `search:<q>`), file_ids (JSON),
  cached_at — a folder view renders instantly from cache, refreshes live in
  the background (stale-while-revalidate; TTL ~5 min)
- `drive_transfers` (queue) — direction (upload/download), account_id,
  local_path or source file_id, target folder, state
  pending/active/done/failed, bytes_done/bytes_total, resumable session
  URI, attempts, last_error

## Browse, search, preview

- Left tree: My Drive, Shared with me, Recent, Starred, Trash, plus Shared
  Drives (read-only). File list shows name/owner/size/modified with sort.
- Search: Gmail-style bar scoped to Drive (`name contains` + full-text
  `fullText contains`, `type:` filter chips); results are live queries,
  cached under a synthetic listing key.
- Preview: images and PDFs render in-app (streamed to a temp file,
  displayed in a sandboxed viewer); Google Docs/Sheets/Slides and other
  types open `webViewLink` in the system browser.

## Upload / download / organize

- Upload via toolbar or drag & drop onto the file list; folders upload
  recursively. Uses **resumable upload sessions** in the main-process
  queue: progress events to the UI, retry with backoff, visible
  failed-with-retry state (outbox doctrine), resumable across app restarts
  via the stored session URI.
- Download to a user-chosen location (or default Downloads) through the
  same queue with progress.
- Organize: rename, move (dialog with folder picker), star, trash/restore,
  new folder — all server-first, cache patched after the API accepts.

## Sharing

- Share dialog per file/folder: current permissions listed
  (`permissions.list`), add people by email with roles
  viewer/commenter/editor (`permissions.create`, optional notify message),
  remove access, and link sharing (get/copy `webViewLink`, toggle
  anyone-with-link viewer via permission create/delete).

## Mail integration

- **Save to Drive** on every attachment row in ThreadReader: fetches the
  attachment (existing `attachment:get` path) and uploads it via the queue
  (target folder picker, defaults to My Drive root).
- **Attach from Drive** in the composer: a picker modal (browse + search)
  inserts selected files as links into the body; files not shared get a
  warning chip with a one-click "anyone with link can view" fix.
- **Oversized attachments**: adding local files over 25 MB to the composer
  offers Drive upload + link instead (Gmail's own behavior).

## Testing

Vitest + fixtures, never live Google: cache layer (TTL,
stale-while-revalidate key handling), transfer-queue state machine
(resumable resume, retry/backoff, interrupted-on-startup recovery), Drive
query-string builder, permission mapping, picker link insertion.

## Milestones

1. **Shell + Browse** — drive scope + re-consent, tree + file list from
   cache-backed live listings, Recent/Starred/Shared-with-me.
2. **Preview + Download** — image/PDF viewer, download queue with progress.
3. **Upload + Organize** — resumable upload queue, drag & drop, rename/
   move/star/trash/new folder.
4. **Share** — permissions dialog + link sharing.
5. **Mail bridge** — save-to-Drive, attach-from-Drive picker, oversized
   offload. ← *daily-usable line*

## Out of scope for v4

Offline file contents, Docs/Sheets/Slides editing, Shared Drive content
management (browse only), file version history, comments, OCR/preview for
exotic formats, desktop folder sync (this is a client, not Backup & Sync).

## Known risks

- **Full `drive` scope** is sensitive; Google verification (if the OAuth
  app ever leaves testing mode) is much heavier with it. Testing mode is
  fine for personal use.
- **Resumable-upload edge cases** (session expiry ~1 week, network flaps)
  make the queue's resume logic the trickiest component; fixtures must
  cover mid-file resume.
- **Large folders** (thousands of children) need paginated listings in the
  UI; the cache stores pages, not unbounded lists.
- **Workspace admin controls** may gate the Drive API for the work account.
