/**
 * Maps arbitrary Gmail label hex colors onto the app's fixed design chip
 * palette. Finds the nearest design color pair (by RGB distance) for a given
 * label color, falling back to a neutral gray chip when the color is
 * missing or unparseable.
 */

export interface LabelColorPair {
  fg: string
  bg: string
}

/** Neutral chip used when a thread has no user label, or the label has no color. */
const FALLBACK_PAIR: LabelColorPair = { fg: '#5f6368', bg: '#f1f3f4' }

/** The design's LABELS palette (docs/design/Gmail.dc.html, `LABELS`): representative
 * swatch color `c` plus the chip's foreground/background pair. */
const DESIGN_LABEL_PAIRS: (LabelColorPair & { c: string })[] = [
  { c: '#0b57d0', fg: '#0b57d0', bg: '#e8f0fe' }, // work
  { c: '#188038', fg: '#188038', bg: '#e6f4ea' }, // finance
  { c: '#12a4af', fg: '#00777f', bg: '#e0f7f9' }, // travel
  { c: '#8430ce', fg: '#8430ce', bg: '#f3e8fd' }, // news
  { c: '#1a73e8', fg: '#1a73e8', bg: '#e8f0fe' }, // social
  { c: '#e37400', fg: '#b06000', bg: '#fef7e0' }, // promo
]

function hexToRgb(hex: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim())
  if (!m) return null
  const n = parseInt(m[1], 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

function distanceSq(a: [number, number, number], b: [number, number, number]): number {
  return (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2
}

/**
 * Maps a Gmail label's raw hex color to the nearest Gmail design chip pair
 * (nearest by RGB distance to each pair's representative swatch). Falls back to
 * a neutral gray chip when the color is missing or unparseable.
 */
export function mapLabelColorToDesignPair(color: string | null | undefined): LabelColorPair {
  if (!color) return FALLBACK_PAIR
  const rgb = hexToRgb(color)
  if (!rgb) return FALLBACK_PAIR

  let best: LabelColorPair = FALLBACK_PAIR
  let bestDist = Infinity
  for (const pair of DESIGN_LABEL_PAIRS) {
    const pairRgb = hexToRgb(pair.c)
    if (!pairRgb) continue
    const d = distanceSq(rgb, pairRgb)
    if (d < bestDist) {
      bestDist = d
      best = { fg: pair.fg, bg: pair.bg }
    }
  }
  return best
}
