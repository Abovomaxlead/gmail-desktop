/**
 * Splits a message body into the part the sender wrote and the quoted history
 * below it, so the reader can collapse the quote behind a "···" toggle the way
 * Gmail does. Pure and defensive: when no quote marker is found, or the split
 * would hide everything (a body that is nothing but a quote), the whole body is
 * returned as visible and nothing is collapsed.
 */

export interface QuotedSplit {
  /** What the sender wrote — always rendered. */
  visible: string
  /** The quoted history, or '' when there is nothing to collapse. */
  quoted: string
}

/**
 * Markers that begin a quoted history, as emitted by the common clients. Each is
 * matched case-insensitively; the earliest hit in the body wins, so a Gmail reply
 * to an Outlook reply collapses at the outermost quote rather than the inner one.
 *
 * `<blockquote>` deliberately requires a cite/quote marker: a bare blockquote is
 * ordinary formatting and appears mid-message in newsletters.
 */
const HTML_MARKERS: RegExp[] = [
  /<div[^>]*class=["'][^"']*gmail_quote/i,
  /<blockquote[^>]*type=["']cite["']/i,
  /<blockquote[^>]*class=["'][^"']*(?:gmail_quote|quote)/i,
  /<div[^>]*id=["'](?:appendonly|divRplyFwdMsg)["']/i,
  /<div[^>]*class=["'][^"']*(?:yahoo_quoted|protonmail_quote|moz-cite-prefix)/i,
  /-{3,}\s*original message\s*-{3,}/i,
  /<div[^>]*name=["']quote["']/i,
]

// Rough text content of an HTML fragment, for "is there anything left to show?"
// checks only — not a sanitizer and never rendered.
function textOf(html: string): string {
  return html
    .replace(/<(script|style)[\s\S]*?<\/\1>/gi, ' ')
    .replace(/<[^>]*>/g, ' ')
    .replace(/&nbsp;/gi, ' ')
    .replace(/&[a-z]+;|&#\d+;/gi, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

/**
 * Split an HTML body at the first quoted-history marker. The quote is only
 * separated when the sender actually wrote something above it — otherwise the
 * reader would open on an empty message with everything hidden.
 */
export function splitQuotedHtml(html: string): QuotedSplit {
  let cut = -1
  for (const marker of HTML_MARKERS) {
    const m = marker.exec(html)
    if (m && (cut === -1 || m.index < cut)) cut = m.index
  }
  if (cut <= 0) return { visible: html, quoted: '' }

  const visible = html.slice(0, cut)
  const quoted = html.slice(cut)
  // Nothing written above the quote, or nothing meaningful below it: keep the
  // body whole rather than offering a toggle that hides everything or nothing.
  if (!textOf(visible)) return { visible: html, quoted: '' }
  if (!textOf(quoted)) return { visible: html, quoted: '' }
  return { visible, quoted }
}

// A plain-text line that starts a quoted history: a '>' quote, an attribution
// line ("On <date>, <someone> wrote:"), or a client's separator banner.
function isTextQuoteStart(line: string): boolean {
  const l = line.trim()
  if (l.startsWith('>')) return true
  if (/^-{3,}\s*original message\s*-{3,}$/i.test(l)) return true
  if (/^on\b.*\bwrote:$/i.test(l)) return true
  if (/^_{10,}$/.test(l)) return true
  return false
}

/**
 * Split a plain-text body at the first quoted line. Mirrors splitQuotedHtml's
 * guarantees: no split unless there is text above the quote and content below it.
 */
export function splitQuotedText(text: string): QuotedSplit {
  const lines = text.split('\n')
  const at = lines.findIndex(isTextQuoteStart)
  if (at <= 0) return { visible: text, quoted: '' }

  const visible = lines.slice(0, at).join('\n')
  const quoted = lines.slice(at).join('\n')
  if (!visible.trim() || !quoted.trim()) return { visible: text, quoted: '' }
  // Trailing blank lines before the quote are the sender's spacing, not content.
  return { visible: visible.replace(/\s+$/, ''), quoted }
}
