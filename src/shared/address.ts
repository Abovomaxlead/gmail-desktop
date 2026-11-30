/**
 * Minimal RFC 5322 address helpers: extract a display name from an
 * `"Name" <addr>`-style string, extract/normalize the bare lowercase email,
 * and split a comma-separated address string into trimmed parts. Good enough
 * for display and reply prefill.
 * Known v1 limit: splitAddresses breaks on quoted names containing commas —
 * see addressList.ts for a parser that handles that case.
 */

export function displayName(addr: string): string {
  const m = addr.match(/^\s*"?([^"<]*?)"?\s*<.*>\s*$/)
  const name = m?.[1]?.trim()
  return name || addr.replace(/[<>]/g, '').trim()
}

export function emailOf(addr: string): string {
  const m = addr.match(/<([^>]+)>/)
  return (m ? m[1] : addr).trim().toLowerCase()
}

/**
 * Build a header/display form from a name + address pair: `Name <a@b>`, with the
 * name quoted when it carries a character that would otherwise break the
 * address parse (a comma, a quote, or an angle bracket). Returns the bare
 * address when there is no name. Callers that write this into a real mail header
 * are responsible for RFC 2047 encoding a non-ASCII name (see mime.ts).
 */
export function formatAddress(a: { name?: string; email: string }): string {
  const name = (a.name ?? '').trim()
  if (!name) return a.email
  const needsQuotes = /[",<>:;@\\]/.test(name)
  const inner = needsQuotes ? `"${name.replace(/([\\"])/g, '\\$1')}"` : name
  return `${inner} <${a.email}>`
}

export function splitAddresses(s: string): string[] {
  return s
    .split(',')
    .map((x) => x.trim())
    .filter(Boolean)
}
