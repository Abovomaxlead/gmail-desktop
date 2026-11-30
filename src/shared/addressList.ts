/**
 * RFC 5322-lite address-list parser. Unlike shared/address.ts's
 * splitAddresses, this respects quoted display names that contain commas
 * (`"Doe, John" <j@d>`) so a header string can be split into individual
 * { name, email } entries. Anything that doesn't yield a syntactically valid
 * email is dropped, so garbage input parses to [].
 */

export interface ParsedAddress {
  name: string | null
  email: string
}

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

// Split on commas that are NOT inside a double-quoted display name.
function splitEntries(header: string): string[] {
  const out: string[] = []
  let buf = ''
  let inQuotes = false
  for (const ch of header) {
    if (ch === '"') {
      inQuotes = !inQuotes
      buf += ch
    } else if (ch === ',' && !inQuotes) {
      out.push(buf)
      buf = ''
    } else {
      buf += ch
    }
  }
  out.push(buf)
  return out
}

function parseEntry(raw: string): ParsedAddress | null {
  const entry = raw.trim()
  if (!entry) return null

  const angle = entry.match(/<([^>]*)>/)
  if (angle) {
    const email = angle[1].trim()
    if (!EMAIL_RE.test(email)) return null
    const rawName = entry.slice(0, angle.index).trim().replace(/^"|"$/g, '').trim()
    return { name: rawName || null, email }
  }

  const bare = entry.replace(/^"|"$/g, '').trim()
  if (EMAIL_RE.test(bare)) return { name: null, email: bare }
  return null
}

export function parseAddressList(header: string): ParsedAddress[] {
  if (!header) return []
  const result: ParsedAddress[] = []
  for (const entry of splitEntries(header)) {
    const parsed = parseEntry(entry)
    if (parsed) result.push(parsed)
  }
  return result
}
