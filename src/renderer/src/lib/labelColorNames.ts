/**
 * Human-readable names for Gmail's fixed label palette. Pickers show a swatch
 * plus one of these names instead of a raw hex code. Keyed by the palette's
 * background hex; unknown colors fall back to the hex itself.
 */

import type { TFunction } from '../i18n'

const LABEL_COLOR_NAME_KEYS: Record<string, string> = {
  '#fb4c2f': 'labelColor.red',
  '#ffad47': 'labelColor.orange',
  '#fad165': 'labelColor.yellow',
  '#16a766': 'labelColor.green',
  '#43d692': 'labelColor.mint',
  '#4a86e8': 'labelColor.blue',
  '#a479e2': 'labelColor.purple',
  '#f691b3': 'labelColor.pink',
}

export function labelColorName(bg: string, t: TFunction): string {
  const key = LABEL_COLOR_NAME_KEYS[bg]
  return key ? t(key) : bg
}
