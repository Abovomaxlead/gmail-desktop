/**
 * Normalises and guards user-entered web addresses (compose insert-link and
 * insert-photo). Strips C0 control characters that can hide a scheme, allows
 * only http/https, prepends https to a bare host, and treats a colon followed
 * by digits (e.g. "localhost:3000") as a port rather than a scheme. Pure — no
 * DOM.
 */

// C0 controls and DEL. Browsers ignore several of these inside a scheme, so
// "java\tscript:" navigates as javascript:. Strip before inspecting.
const CONTROL_CHARS = /[\x00-\x1F\x7F]/g

export function normalizeWebUrl(raw: string): string | null {
  const cleaned = raw.replace(CONTROL_CHARS, '').trim()
  if (!cleaned) return null
  const scheme = /^([a-z][a-z0-9+.-]*):(\/\/)?/i.exec(cleaned)
  if (!scheme) return `https://${cleaned}`
  // "host:8080/path" is not a scheme — a colon followed by digits is a port.
  if (!scheme[2] && /^[a-z][a-z0-9+.-]*:\d+($|[/?#])/i.test(cleaned)) {
    return `https://${cleaned}`
  }
  return /^https?$/i.test(scheme[1]) ? cleaned : null
}
