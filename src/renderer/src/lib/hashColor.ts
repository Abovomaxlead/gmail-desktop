/**
 * Deterministic avatar color picker. Hashes an input string (typically a
 * sender's email/name) to a stable index into the design's fixed 8-color
 * avatar palette, so the same sender always renders with the same color.
 */

// Ported verbatim from docs/design/Gmail.dc.html (Component.hashColor): picks a
// stable avatar background color for a sender from the design's 8-color palette.
const AVATAR_COLORS = ['#0b57d0', '#188038', '#a142f4', '#e8710a', '#d93025', '#12a4af', '#c5221f', '#1a73e8']

export function hashColor(str: string): string {
  let h = 0
  for (let i = 0; i < str.length; i++) h = str.charCodeAt(i) + ((h << 5) - h)
  return AVATAR_COLORS[Math.abs(h) % AVATAR_COLORS.length]
}
