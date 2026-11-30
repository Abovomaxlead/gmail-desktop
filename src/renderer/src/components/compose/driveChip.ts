/**
 * Builds the inline link chip inserted into the compose body when the user
 * picks a Drive file — a bordered card with the file-type icon and name,
 * matching how Gmail renders a Drive link in a received message. A chip is a
 * plain anchor: the app never attaches or reshares the file, so recipients
 * without access see Google's normal request-access page.
 *
 * The chip is an atomic block in the editor (contenteditable="false"), so its
 * text cannot be edited into something that no longer matches the file it
 * links to. It carries a remove control that exists ONLY while composing:
 * `stripComposeOnly` takes it back out before the body is sent or saved, and
 * `decorateChips` puts it back on chips restored from a draft.
 */

import type { DriveFile } from '../../../../shared/types'
import { escapeAttr, escapeHtml } from './escape'
import { normalizeWebUrl } from '../../../../shared/urls'
import type { TFunction } from '../../i18n'

export const CHIP_ATTR = 'data-drive-chip'
const REMOVE_ATTR = 'data-chip-remove'
// Everything carrying this is composer furniture, stripped on the way out.
const COMPOSE_ONLY_ATTR = 'data-compose-only'

// An inline SVG rather than a "×" character on purpose: the plain-text part of
// the message is taken from the body's innerText, and a text glyph here would
// show up as a stray × next to every file name in the text/plain alternative.
// An SVG contributes no text at all.
function removeControlHtml(t: TFunction): string {
  const label = escapeAttr(t('composer.removeDriveChip'))
  return (
    `<span ${COMPOSE_ONLY_ATTR}="1" ${REMOVE_ATTR}="1" role="button" tabindex="0" ` +
    `contenteditable="false" title="${label}" aria-label="${label}" ` +
    // Placement and the hover reveal live in index.css (.compose-body
    // [data-chip-remove]) — an inline style cannot express :hover.
    `style="padding:3px;cursor:pointer;color:#5f6368;line-height:0">` +
    `<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true" focusable="false">` +
    `<path d="M1 1l10 10M11 1L1 11" stroke="currentColor" stroke-width="1.6" ` +
    `fill="none" stroke-linecap="round"/></svg></span>`
  )
}

// Drive returns a 16px icon URL; the same path serves a 32px variant, which
// stays crisp at the 18px we render and on high-DPI screens.
function iconUrl(iconLink: string): string | null {
  const safe = normalizeWebUrl(iconLink)
  return safe ? safe.replace('/16/', '/32/') : null
}

export function driveChipHtml(file: DriveFile, t: TFunction): string {
  const href = normalizeWebUrl(file.webViewLink)
  if (!href) return ''
  const icon = iconUrl(file.iconLink)
  // Inline-block + vertical-align rather than flexbox: this markup is sent as
  // mail, and flex is unreliable in several mail clients. If the recipient
  // blocks remote images the icon simply drops out and the bordered name still
  // reads as a file.
  const iconImg = icon
    ? `<img src="${escapeAttr(icon)}" width="18" height="18" alt="" ` +
      `style="vertical-align:middle;margin-right:8px;border:0">`
    : ''
  const card =
    `<a href="${escapeAttr(href)}" target="_blank" rel="noopener noreferrer" ` +
    `style="display:inline-block;max-width:100%;padding:6px 12px;border:1px solid #dadce0;` +
    `border-radius:8px;background:#ffffff;font-family:Arial,sans-serif;font-size:13px;` +
    `line-height:20px;text-decoration:none;color:#202124">` +
    `${iconImg}<span style="vertical-align:middle">${escapeHtml(file.name)}</span></a>`
  // The wrapper is what makes the chip a single uneditable object; the remove
  // control sits inside it so it travels with the chip and is removed with it.
  return (
    // position:relative anchors the remove control to this box. Harmless in
    // mail, where the control no longer exists.
    `<span ${CHIP_ATTR}="1" contenteditable="false" ` +
    `style="display:inline-block;position:relative;max-width:100%;vertical-align:middle">` +
    `${card}${removeControlHtml(t)}</span>`
  )
}

/**
 * Removes composer-only furniture from a body's HTML. Runs on every payload
 * built from the body — the remove control must reach neither the recipient
 * nor the saved draft.
 *
 * Scans for the matching close tag by counting depth rather than taking the
 * first `</span>`: the control contains nested elements, and a non-greedy
 * match would cut it in half and leave a dangling tag behind.
 */
export function stripComposeOnly(html: string): string {
  let out = html
  for (;;) {
    const open = new RegExp(`<span\\b[^>]*\\b${COMPOSE_ONLY_ATTR}="1"[^>]*>`, 'i').exec(out)
    if (!open) return out
    const tag = /<\/?span\b[^>]*>/gi
    tag.lastIndex = open.index
    let depth = 0
    let end = out.length
    let m: RegExpExecArray | null
    while ((m = tag.exec(out)) !== null) {
      if (m[0][1] === '/') {
        depth--
        if (depth === 0) {
          end = m.index + m[0].length
          break
        }
      } else depth++
    }
    out = out.slice(0, open.index) + out.slice(end)
  }
}

/**
 * Gives every chip in `root` its remove control back. Chips come out of a
 * saved draft stripped (see above), so without this a reopened draft would
 * show chips that cannot be clicked away.
 */
export function decorateChips(root: HTMLElement, t: TFunction): void {
  for (const chip of root.querySelectorAll<HTMLElement>(`[${CHIP_ATTR}]`)) {
    if (chip.querySelector(`[${REMOVE_ATTR}]`)) continue
    chip.insertAdjacentHTML('beforeend', removeControlHtml(t))
  }
}

/** The chip a remove control belongs to, or null if `target` is not one. */
export function chipToRemove(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element)) return null
  return target.closest(`[${REMOVE_ATTR}]`)?.closest<HTMLElement>(`[${CHIP_ATTR}]`) ?? null
}
