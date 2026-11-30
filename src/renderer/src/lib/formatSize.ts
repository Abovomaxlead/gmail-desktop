/**
 * Human-readable byte-size formatter for attachments (e.g. "337.6 KB", "4.2 MB").
 * Rounds to at most one decimal and localizes the unit via the i18n translator.
 */

import type { TFunction } from '../i18n'

const KB = 1024
const MB = KB * 1024
const GB = MB * 1024

function round1(n: number): number {
  return Math.round(n * 10) / 10
}

// Human-readable attachment size ("337.6 KB", "4.2 MB"). `t` is threaded in
// so the unit sentence is localized (tests pass the en translator). At most
// one decimal; whole numbers render without a trailing ".0".
export function formatSize(bytes: number, t: TFunction): string {
  if (bytes < KB) return t('size.b', { size: bytes })
  if (bytes < MB) return t('size.kb', { size: round1(bytes / KB) })
  if (bytes < GB) return t('size.mb', { size: round1(bytes / MB) })
  return t('size.gb', { size: round1(bytes / GB) })
}
