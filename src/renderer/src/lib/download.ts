/**
 * Attachment download helpers. Saves an in-memory Blob to disk via a
 * temporary anchor element, and fetches an attachment's bytes over IPC
 * (base64) before handing them to the save routine as a properly-typed Blob.
 */

import type { AttachmentMeta } from '../../../shared/types'
import { api } from '../api'

// Trigger a save-to-disk for a blob via a temporary anchor. Revocation is
// deferred: revoking synchronously can race the browser's download handoff
// for the just-clicked link, especially in Electron/Chromium where the
// download start is scheduled rather than immediate.
export function saveBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}

// Fetch-then-save: base64 over IPC -> Blob with the attachment's real MIME
// type -> anchor download. Used by the chip hover icon and by the overlay
// when it hasn't fetched the bytes yet (no-preview card / >20 MB guard).
export async function downloadAttachment(accountId: number, messageId: string, att: AttachmentMeta): Promise<void> {
  const base64 = await api.getAttachment(accountId, messageId, att.attachmentId)
  const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))
  saveBlob(new Blob([bytes], { type: att.mimeType || 'application/octet-stream' }), att.filename)
}
