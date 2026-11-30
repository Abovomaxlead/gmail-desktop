/**
 * Attachment-count label helper for the reader's attachment section.
 * Provides the localized singular/plural "N attachment(s)" string shown above the attachment cards.
 */

import type { TFunction } from '../i18n'

// "N attachment(s)" — singular/plural label shown above the attachment cards.
// `t` is threaded in so the label is localized (tests pass the en translator).
export function attachmentLabel(count: number, t: TFunction): string {
  return count === 1 ? t('reader.attachmentOne', { count }) : t('reader.attachmentMany', { count })
}
