/**
 * Gmail's fixed label color palette and the lookup that resolves a stored
 * background color to its required backgroundColor/textColor pair for the
 * labels.create/patch API — Gmail rejects any color not in this set.
 */
export const GMAIL_LABEL_COLORS: { bg: string; text: string }[] = [
  { bg: '#fb4c2f', text: '#ffffff' }, { bg: '#ffad47', text: '#000000' },
  { bg: '#fad165', text: '#000000' }, { bg: '#16a766', text: '#ffffff' },
  { bg: '#43d692', text: '#ffffff' }, { bg: '#4a86e8', text: '#ffffff' },
  { bg: '#a479e2', text: '#ffffff' }, { bg: '#f691b3', text: '#ffffff' },
]

/**
 * Resolve a stored background color (the app persists only `backgroundColor`)
 * to the full Gmail bg/text pair, ready for `labels.create`. Returns null when
 * there is no color or the background is not part of Gmail's palette.
 */
export function gmailLabelColorPair(
  bg: string | null | undefined,
): { backgroundColor: string; textColor: string } | null {
  if (!bg) return null
  const entry = GMAIL_LABEL_COLORS.find((c) => c.bg === bg)
  return entry ? { backgroundColor: entry.bg, textColor: entry.text } : null
}
