/**
 * Gmail-style search query tokenizer/parser: splits a query string into
 * quoted-aware tokens and extracts the operators the local store can evaluate
 * (from/to/cc/subject/label/in/category/filename, is:unread|read|starred|
 * important|muted, has:attachment, absolute after:/before: and relative
 * newer_than:/older_than: dates), `-` negation, and bare `OR` between free-text
 * terms. Anything unrecognized falls through as free text, so a query is never
 * rejected — and pressing Enter still runs the raw string against Gmail, where
 * the full operator set applies.
 */

export interface ParsedQuery {
  text: string[]
  /** Free-text terms the query excluded with a leading '-'. */
  notText: string[]
  /** True when the free-text terms should match ANY rather than ALL (bare `OR`). */
  anyText: boolean
  from?: string
  to?: string
  cc?: string
  subject?: string
  label?: string
  notLabel?: string
  /** Attachment filename fragment (`filename:report.pdf`). */
  filename?: string
  unread?: boolean
  starred?: boolean
  important?: boolean
  muted?: boolean
  hasAttachment?: boolean
  /**
   * `in:` scope. 'anywhere' means "do not restrict", which is how a search
   * reaches spam and trash; the other values map onto system labels.
   */
  scope?: 'inbox' | 'spam' | 'trash' | 'anywhere'
  after?: number
  before?: number
}

const SLASH_DATE = /^(\d{4})\/(\d{1,2})\/(\d{1,2})$/
const DASH_DATE = /^(\d{4})-(\d{1,2})-(\d{1,2})$/
// Gmail's relative age: 2d, 3m, 1y.
const RELATIVE = /^(\d+)([dmy])$/i

function parseDate(v: string): number | null {
  const m = SLASH_DATE.exec(v) ?? DASH_DATE.exec(v)
  return m ? Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : null
}

// Milliseconds in a relative age token, using approximate month/year lengths —
// close enough for "mail older than 3 months" and independent of the time zone.
function relativeMs(v: string): number | null {
  const m = RELATIVE.exec(v)
  if (!m) return null
  const n = Number(m[1])
  const unit = m[2].toLowerCase()
  const day = 86_400_000
  if (unit === 'd') return n * day
  if (unit === 'm') return n * 30 * day
  return n * 365 * day
}

// Tokenize on spaces, but keep op:"quoted value" together.
export function tokenize(q: string): string[] {
  return q.match(/(?:[^\s"]+"[^"]*"|"[^"]*"|[^\s"]+)+/g) ?? []
}

function unquote(v: string): string {
  return v.startsWith('"') && v.endsWith('"') ? v.slice(1, -1) : v
}

const SCOPES = new Set(['inbox', 'spam', 'trash', 'anywhere'])

/**
 * `self` is the signed-in address, used to resolve Gmail's `me` in
 * from/to/cc — the local store matches addresses literally, so without it a
 * `from:me` search (what the "From me" chip inserts) would find nothing.
 */
export function parseQuery(q: string, now: number = Date.now(), self?: string): ParsedQuery {
  const pq: ParsedQuery = { text: [], notText: [], anyText: false }
  const addr = (v: string): string => (self && v.toLowerCase() === 'me' ? self : v)
  for (const raw of tokenize(q.trim())) {
    // A bare OR (Gmail also accepts '|') makes the free-text terms alternatives.
    if (raw === 'OR' || raw === '|') {
      pq.anyText = true
      continue
    }
    if (raw === 'AND') continue // the default; accepted so a pasted query still works

    const negated = raw.startsWith('-') && raw.length > 1
    const tok = negated ? raw.slice(1) : raw
    const i = tok.indexOf(':')
    const op = i > 0 ? tok.slice(0, i).toLowerCase() : ''
    const value = i > 0 ? unquote(tok.slice(i + 1)) : ''

    if (negated) {
      // Only label negation can be inverted against the local store; every other
      // negated token is kept as an excluded text term rather than dropped.
      if (op === 'label' || op === 'in') pq.notLabel = value
      else pq.notText.push(unquote(tok))
      continue
    }

    switch (op) {
      case 'from': pq.from = addr(value); break
      case 'to': pq.to = addr(value); break
      case 'cc': pq.cc = addr(value); break
      case 'subject': pq.subject = value; break
      case 'label': pq.label = value; break
      case 'filename': pq.filename = value; break
      case 'category': pq.label = `CATEGORY_${value.toUpperCase()}`; break
      case 'in':
        if (SCOPES.has(value.toLowerCase())) pq.scope = value.toLowerCase() as ParsedQuery['scope']
        else pq.label = value // in:<label> filters by label in Gmail too
        break
      case 'is':
        switch (value.toLowerCase()) {
          case 'unread': pq.unread = true; break
          case 'read': pq.unread = false; break
          case 'starred': pq.starred = true; break
          case 'important': pq.important = true; break
          case 'muted': pq.muted = true; break
          default: pq.text.push(tok)
        }
        break
      case 'has':
        if (value.toLowerCase() === 'attachment') pq.hasAttachment = true
        else pq.text.push(tok)
        break
      case 'after': {
        const d = parseDate(value)
        if (d !== null) pq.after = d
        else pq.text.push(tok)
        break
      }
      case 'before': {
        const d = parseDate(value)
        if (d !== null) pq.before = d
        else pq.text.push(tok)
        break
      }
      case 'newer_than': {
        const ms = relativeMs(value)
        if (ms !== null) pq.after = now - ms
        else pq.text.push(tok)
        break
      }
      case 'older_than': {
        const ms = relativeMs(value)
        if (ms !== null) pq.before = now - ms
        else pq.text.push(tok)
        break
      }
      default:
        pq.text.push(unquote(tok))
    }
  }
  return pq
}

export function hasLocalTerms(pq: ParsedQuery): boolean {
  return (
    pq.text.length > 0 ||
    pq.notText.length > 0 ||
    !!pq.from || !!pq.to || !!pq.cc || !!pq.subject || !!pq.label || !!pq.notLabel || !!pq.filename ||
    pq.unread !== undefined ||
    pq.starred !== undefined ||
    pq.important !== undefined ||
    pq.muted !== undefined ||
    pq.hasAttachment !== undefined ||
    pq.scope !== undefined ||
    pq.after !== undefined ||
    pq.before !== undefined
  )
}
