# Attachment previews — design

**Date:** 2026-07-14
**Status:** Approved (click opens preview overlay; hover icon downloads directly)

## Goal

Attachments are currently download-only (click → base64 over IPC → blob → save). Users should be able to preview everything the platform can render — PDF, images, text, audio, video — before deciding to download, Gmail-style.

## Behavior

- **Click on an attachment chip** → preview overlay opens.
- **Hover download icon on each chip** → immediate download, exactly today's path.
- **Overlay:** filename + human size in the header, Download button, × button; Escape closes (capture-phase listener, same pattern as LabelsMenu, so App's shortcut router never also closes the thread on the same press).
- **Non-previewable types** (docx/xlsx/zip/unknown): the overlay shows a file-type card — icon, filename, size, "No preview available for this file type" — with a prominent Download button. Click behavior stays consistent: everything opens the overlay.

## Preview rendering by type

A pure helper decides the renderer — `previewKind(mimeType: string, filename: string): 'image' | 'pdf' | 'text' | 'audio' | 'video' | null` (extension fallback for the generic `application/octet-stream` Gmail sometimes reports):

| Kind | Match | Renderer |
|---|---|---|
| image | `image/*` | `<img>` with object-fit contain, zoom-to-fit |
| pdf | `application/pdf`, `.pdf` | `<iframe>` on a blob URL — Chromium's built-in PDF viewer. Verify the BrowserWindow allows the PDF plugin; if the viewer is unavailable the kind degrades to `null` (no-preview card) |
| text | `text/*`, `application/json`, `.csv .log .md .xml` | decoded into a scrollable `<pre>` (monospace), rendering at most the first 1 MB with a localized "truncated — download for the full file" note |
| audio | `audio/*` | `<audio controls>` |
| video | `video/*` | `<video controls>` |
| null | everything else | no-preview card |

## Data flow

Reuses `api.getAttachment` (base64 over IPC) → `Blob` with the attachment's real MIME type → `URL.createObjectURL`. The object URL is revoked when the overlay closes or the previewed attachment changes. Fetched bytes are kept for the overlay's Download button so a preview-then-download costs one fetch.

- **Loading state:** spinner + filename while the IPC fetch runs; fetch errors show a localized error line with a Retry button.
- **Size guard:** above 20 MB the overlay does not auto-fetch; it shows the file card with "Preview" (explicit) and Download buttons — protects against giant videos over base64 IPC.

## Security

Preview content is attacker-controlled (mail attachments):

- Images/audio/video/PDF render from blob URLs — no remote fetches, no script execution surface beyond Chromium's own media/PDF handling.
- Text previews are rendered as text content (`<pre>` via React text node) — never `dangerouslySetInnerHTML`; an HTML attachment previews as its source text, not rendered HTML.
- No new IPC surface; `attachment:get` is unchanged.

## i18n

All strings via the localizing-ui-strings standard (en + nl): overlay title pattern, Download, Close, "No preview available…", size formatting sentence, loading/error/Retry, the >20 MB notice, chip hover tooltips.

## Testing

- `previewKind`: table-driven tests — every MIME family, extension fallbacks, octet-stream cases, unknowns → null.
- Size formatting helper (if not already covered by attachmentLabel work).
- Overlay behavior beyond that is DOM-bound; verified manually in the running app (images, a PDF, a .txt, a .docx no-preview case).

## Out of scope

- Office-format rendering (docx/xlsx/pptx) — no native renderer; deliberate no-preview card.
- Inline thumbnails in the reader body, multi-attachment gallery paging, print-from-preview.
