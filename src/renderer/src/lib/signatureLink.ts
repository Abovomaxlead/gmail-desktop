/**
 * Validates and normalizes a URL typed into the signature editor's link
 * prompt. Only http/https are allowed (a bare host is assumed https);
 * unsafe schemes like javascript:/data:/mailto: are rejected so the toolbar
 * can never inject an active/unsafe href. Returns the WHATWG-normalized
 * href, or null when the input can't be a safe link.
 */

// Validates a URL typed into the signature editor's link prompt. Only http and
// https are allowed — a bare host (no scheme) is assumed https, and anything
// carrying another scheme (javascript:, mailto:, data:, ftp: …) is rejected so
// the toolbar can never inject an active/unsafe href. Returns the WHATWG-
// normalized href on success, or null when the input can't be a safe link.
const SCHEME_RE = /^[a-z][a-z0-9+.-]*:/i

export function validateSignatureUrl(raw: string): string | null {
  const trimmed = raw.trim()
  if (!trimmed) return null
  const candidate = SCHEME_RE.test(trimmed) ? trimmed : `https://${trimmed}`
  let url: URL
  try {
    url = new URL(candidate)
  } catch {
    return null
  }
  if (url.protocol !== 'http:' && url.protocol !== 'https:') return null
  return url.href
}
