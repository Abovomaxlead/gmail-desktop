/**
 * HTML sanitizer that strips markup which can navigate or re-target the
 * sandboxed message iframe and neutralizes active/dangerous markup before
 * HTML is injected. Used by BOTH the message reader (sanitizes incoming mail
 * before it enters a sandboxed iframe) and the signature editor (injects HTML
 * directly via innerHTML, so this is the security boundary there). This is a
 * pragmatic, tag-level regex pass — not a full HTML parser — matching the
 * surrounding renderer's dependency-free style. It only ever TIGHTENS:
 * everything previously stripped stays stripped, and additions (scripts,
 * inline event handlers, unsafe img/src schemes) can only make output safer.
 */

// Only these schemes are allowed on a `src`. https and data:image/* cover both
// remote and inline (data-URI) signature images; a schemeless value (relative
// path or protocol-relative //host) has no active scheme and is left as-is.
// Everything else (javascript:, data:text/html, vbscript:, file:, cid:, …) is
// dropped.
function isSafeSrc(rawValue: string): boolean {
  const value = rawValue.trim()
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(value)
  if (!scheme) return true // relative or protocol-relative — no active scheme
  const name = scheme[1].toLowerCase()
  if (name === 'https') return true
  // http images in RECEIVED mail rendered before this filter existed and stay
  // behind the per-sender image allowance; keep them renderable.
  if (name === 'http') return true
  if (name === 'data') return /^data:image\//i.test(value)
  return false
}

export function stripActiveMarkup(html: string): string {
  return (
    html
      // <script>…</script> (and any stray/self-closing script tag). innerHTML
      // never executes injected scripts, but the reader iframe and defense in
      // depth both benefit from removing them outright.
      .replace(/<\s*script\b[^>]*>[\s\S]*?<\s*\/\s*script\s*>/gi, '')
      .replace(/<\s*\/?\s*script\b[^>]*>/gi, '')
      // Inline event handlers (onerror, onclick, onload, …). Requires the
      // attribute to be whitespace-delimited so we don't corrupt lookalikes
      // inside quoted URLs/text (e.g. "?onx=1").
      .replace(/\s+on\w+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
      // Drop a `src` attribute whose scheme isn't allowed, keeping the element.
      .replace(/\s+src\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi, (match, dq, sq, uq) => {
        const value = dq ?? sq ?? uq ?? ''
        return isSafeSrc(value) ? match : ''
      })
      // <meta>/<base> can refresh-navigate or re-target the frame. Void
      // elements, so a tag-level regex is reliable.
      .replace(/<\s*\/?\s*(meta|base)\b[^>]*>/gi, '')
  )
}
