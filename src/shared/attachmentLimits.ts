/**
 * Gmail's outgoing message size limit and the arithmetic around it: how many
 * bytes a set of compose attachments really is (they are held base64-encoded, so
 * the encoded length overstates it by a third), and whether adding more would
 * push the message past what Gmail accepts. Pure — used by the composer to
 * refuse an oversized attachment while the draft is still open, instead of
 * letting the send fail in the outbox.
 */

// Gmail refuses messages over 25 MB. The value counts the attachment payload,
// which dominates; body text is negligible against a 25 MB budget.
export const MAX_MESSAGE_BYTES = 25 * 1024 * 1024

// Decoded byte length of a base64 payload, without decoding it: every 4
// characters carry 3 bytes, minus one per '=' of padding.
export function base64Bytes(b64: string): number {
  const len = b64.length
  if (len === 0) return 0
  const padding = b64.endsWith('==') ? 2 : b64.endsWith('=') ? 1 : 0
  return Math.floor((len * 3) / 4) - padding
}

export function totalAttachmentBytes(attachments: { contentBase64: string }[]): number {
  return attachments.reduce((sum, a) => sum + base64Bytes(a.contentBase64), 0)
}

// Bytes still available before the message would be rejected. Never negative, so
// a caller can format it without special-casing an already-oversized draft.
export function remainingBytes(attachments: { contentBase64: string }[]): number {
  return Math.max(0, MAX_MESSAGE_BYTES - totalAttachmentBytes(attachments))
}

/**
 * Would adding `incoming` (raw file sizes in bytes, straight from the File
 * objects) push the draft past Gmail's limit? Checked before reading the files,
 * so a 300 MB video is refused without being base64-encoded into memory first.
 */
export function wouldExceedLimit(current: { contentBase64: string }[], incoming: number[]): boolean {
  const addition = incoming.reduce((sum, n) => sum + n, 0)
  return totalAttachmentBytes(current) + addition > MAX_MESSAGE_BYTES
}
