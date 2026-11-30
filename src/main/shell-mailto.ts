/**
 * Converts OS-level `mailto:` links into a ComposeSeed the renderer's composer
 * understands, and extracts a `mailto:` argument from process argv (used for
 * cold-launch, second-instance, and macOS open-url handling in index.ts).
 */

import { parseMailto } from '../shared/mailto'
import type { ComposeSeed } from '../shared/types'

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

// Turns a `mailto:` URL (from argv, second-instance, or macOS open-url) into
// the ComposeSeed shape App's openComposer already accepts (see
// shared/reply.ts payloadToSeed / shared/forward.ts forwardSeed) — the body
// is plain text off the wire, so it's escaped to HTML here, once, on the way
// out; Composer internals are untouched.
export function mailtoToComposeSeed(url: string): ComposeSeed | null {
  const parsed = parseMailto(url)
  if (!parsed) return null
  const seed: ComposeSeed = {}
  if (parsed.to) seed.to = parsed.to
  if (parsed.cc) seed.cc = parsed.cc
  if (parsed.subject) seed.subject = parsed.subject
  if (parsed.body) seed.html = escapeHtml(parsed.body).replace(/\n/g, '<br>')
  return seed
}

export function findMailtoArg(argv: string[]): string | undefined {
  return argv.find((a) => a.startsWith('mailto:'))
}
