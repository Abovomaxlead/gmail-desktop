/**
 * Parser for `mailto:` links (RFC 6068 basics only):
 * `mailto:addr[,addr...][?subject=&body=&cc=]`. Percent-decoding applies to
 * every component; unlike application/x-www-form-urlencoded, '+' is a
 * literal character here, NOT a space, so decodeURIComponent is used
 * deliberately instead of URLSearchParams.
 */
export interface MailtoResult {
  to: string
  subject?: string
  body?: string
  cc?: string
}

function decodeComponent(s: string): string {
  try {
    return decodeURIComponent(s)
  } catch {
    return s
  }
}

export function parseMailto(url: string): MailtoResult | null {
  if (!url.startsWith('mailto:')) return null

  const rest = url.slice('mailto:'.length)
  const qIndex = rest.indexOf('?')
  const addrPart = qIndex === -1 ? rest : rest.slice(0, qIndex)
  const query = qIndex === -1 ? '' : rest.slice(qIndex + 1)

  const to = addrPart
    .split(',')
    .map((a) => decodeComponent(a.trim()))
    .filter(Boolean)
    .join(', ')

  const result: MailtoResult = { to }
  if (query) {
    for (const pair of query.split('&')) {
      if (!pair) continue
      const eq = pair.indexOf('=')
      const key = eq === -1 ? pair : pair.slice(0, eq)
      const rawValue = eq === -1 ? '' : pair.slice(eq + 1)
      const value = decodeComponent(rawValue)
      if (key === 'subject') result.subject = value
      else if (key === 'body') result.body = value
      else if (key === 'cc') result.cc = value
    }
  }
  return result
}
