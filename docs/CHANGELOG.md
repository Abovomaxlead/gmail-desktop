# Changelog

## Unreleased

### Changed

- The app is now a native Rust application drawn with GPUI instead of Electron + React; it starts faster and uses far less memory
- Mail is rendered natively instead of in an embedded browser; "Open in browser" shows a message exactly as sent
- The composer writes with Markdown-style formatting (bold, italic, strike-through, links, lists, quotes, code) instead of a rich-text editor
- Existing mail, labels and settings carry over; every account must be reconnected once

## 0.4.0 — 2026-07-14

### Added

- App renamed to Gmail
- Full interface localization in English and Dutch with App-language setting
- Message reader now sizes to the full length of the mail
- Attachment previews — click to preview images, PDFs, text, audio, or video before downloading; hover the icon to download directly
- Recipient autocomplete from your mail history while composing
- Organisation directory autocomplete via the Google People API (accounts need one reconnect for the new permission)

## 0.3.0 — 2026-07-13

### Added

- App rail with built-in Chat and Meet
- Desktop settings (auto-start, default mail app, theme, notification behavior, do-not-disturb, quiet hours)
- Full dark mode
- Per-account color and badge controls
- About & What's New

## 0.2.0 — 2026-07-13

### Added

- Gmail redesign (header, sidebar, thread list with date groups, reader, composer, toasts)
- Archive view and per-view counts
- Selection + bulk actions
- Pagination
- Settings (density, reading pane, accent, signature)
- Keyboard shortcuts

## 0.1.0 — 2026-07-10

### Added

- Native Gmail client — multi-account OAuth, history-delta sync with 90-day backfill, local full-text search, labels, drafts, snooze, undo send, notifications, cross-account thread copy
