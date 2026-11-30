/**
 * Built-in compose layouts and the pure body-HTML helpers behind the layout
 * picker. Applying a layout replaces the message body but preserves a
 * signature marked with data-signature, so choosing a layout never silently
 * strips the user's sign-off; stripSignatureBlock does the inverse for
 * "save current message as template" so a saved layout never bakes one in;
 * and hasContentBeyondSignature tells the composer whether applying a layout
 * would destroy anything worth confirming first. Templates use inline styles
 * only — no external images, fonts or stylesheets — so they survive Gmail's
 * sanitizer.
 */

import { stripActiveMarkup } from '../../../../shared/html'
import type { TFunction } from '../../i18n'

export interface BuiltinTemplate {
  id: string
  name: string
  html: string
}

// Prepare template HTML for an inert thumbnail. stripActiveMarkup removes
// scripts, inline event handlers, unsafe src schemes and meta/base — but it
// deliberately leaves anchors alone, because the message reader needs working
// links. A preview does not, and a saved template is whatever was in the
// user's compose body, so strip href entirely: a javascript: link then has
// nothing left to activate even if the preview's pointer-events:none were
// ever lost.
export function previewHtml(html: string): string {
  return stripActiveMarkup(html).replace(/\s+href\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
}

const FONT = 'font-family:Arial,sans-serif;color:#202124'

// Built per call rather than as a module constant: every visible string is
// localized, so the templates depend on the active locale. `t` is threaded in
// (TFunction from ../../i18n) to keep this module pure and testable.
export function builtinTemplates(t: TFunction): BuiltinTemplate[] {
  return [
    {
      id: 'business',
      name: t('layout.business'),
      html:
        `<div style="${FONT};font-size:14px;line-height:1.6">` +
        `<p>${t('layout.business.greeting')}</p><p><br></p><p><br></p>` +
        `<p>${t('layout.business.signoff')}</p></div>`,
    },
    {
      id: 'announcement',
      name: t('layout.announcement'),
      html:
        `<div style="${FONT}">` +
        `<h1 style="font-size:24px;margin:0 0 12px">${t('layout.announcement.heading')}</h1>` +
        `<p style="font-size:14px;line-height:1.6"><br></p>` +
        `<p style="font-size:14px;line-height:1.6"><br></p></div>`,
    },
    {
      id: 'newsletter',
      name: t('layout.newsletter'),
      html:
        `<div style="${FONT};max-width:600px">` +
        `<h2 style="font-size:20px;border-bottom:2px solid #1a73e8;padding-bottom:8px;margin:0 0 16px">` +
        `${t('layout.newsletter.heading')}</h2>` +
        `<h3 style="font-size:16px;margin:16px 0 4px">${t('layout.newsletter.section')}</h3>` +
        `<p style="font-size:14px;line-height:1.6;margin:0"><br></p>` +
        `<h3 style="font-size:16px;margin:16px 0 4px">${t('layout.newsletter.section')}</h3>` +
        `<p style="font-size:14px;line-height:1.6;margin:0"><br></p></div>`,
    },
    {
      id: 'invitation',
      name: t('layout.invitation'),
      html:
        `<div style="${FONT};text-align:center">` +
        `<h2 style="font-size:22px;margin:0 0 8px">${t('layout.invitation.heading')}</h2>` +
        `<p style="font-size:14px;margin:0 0 16px">${t('layout.invitation.details')}</p>` +
        `<p style="font-size:14px;line-height:1.6"><br></p></div>`,
    },
    {
      id: 'thanks',
      name: t('layout.thanks'),
      html:
        `<div style="${FONT};font-size:14px;line-height:1.6">` +
        `<p>${t('layout.thanks.greeting')}</p><p>${t('layout.thanks.body')}</p><p><br></p></div>`,
    },
  ]
}

// Locate the signature wrapper and its MATCHING close tag. A non-greedy regex
// would stop at the first </div>, truncating the nested-div markup that real
// Gmail sendAs signatures use — and the result would look intact in the
// composer because browsers auto-close the dangling tag.
function findSignatureBlock(html: string): { start: number; end: number } | null {
  const open = /<div\b[^>]*\bdata-signature="1"[^>]*>/i.exec(html)
  if (!open) return null
  const start = open.index
  const tag = /<\/?div\b[^>]*>/gi
  tag.lastIndex = start
  let depth = 0
  let m: RegExpExecArray | null
  while ((m = tag.exec(html)) !== null) {
    if (m[0][1] === '/') {
      depth--
      if (depth === 0) return { start, end: m.index + m[0].length }
    } else {
      depth++
    }
  }
  // Unbalanced markup (a hand-edited draft): treat everything from the wrapper
  // on as the block rather than dropping the signature entirely.
  return { start, end: html.length }
}

function extractSignatureBlock(html: string): string | null {
  const at = findSignatureBlock(html)
  return at ? html.slice(at.start, at.end) : null
}

// Remove a marked signature block, keeping whatever surrounds it. Used when
// saving the current message as a template: storing the body verbatim bakes
// the signature into the template, so every later apply appends the *live*
// signature after one the template already carries — two sign-offs. Worse, the
// baked-in marker is the FIRST data-signature occurrence from then on, so
// extractSignatureBlock starts carrying the template's stale copy instead of
// the user's current one.
export function stripSignatureBlock(html: string): string {
  const at = findSignatureBlock(html)
  return at ? html.slice(0, at.start) + html.slice(at.end) : html
}

// Elements that are content in their own right even when they contribute no
// text: an inserted Drive chip, a proposed-slot list, a pasted image, or the
// blockquote a reply/forward seed puts the quoted conversation in.
const CONTENTFUL_TAG = /<(img|a|ul|ol|table|blockquote|hr|h[1-6])\b/i

// True when applying a layout would destroy something the user would miss:
// anything in the body beyond whitespace and the marked signature, which
// applyTemplate is the only thing it carries over. An untouched body is a
// handful of empty divs/paragraphs and <br>s, so those do not count — asking
// for confirmation there would be noise on the common path.
export function hasContentBeyondSignature(html: string): boolean {
  const rest = stripSignatureBlock(html)
  if (CONTENTFUL_TAG.test(rest)) return true
  const text = rest.replace(/<[^>]*>/g, ' ').replace(/&nbsp;/gi, ' ')
  return /\S/.test(text)
}

// Replace the body with `templateHtml`, carrying over a marked signature. When
// no marker is found (an old draft, or a signature the user edited out of its
// wrapper) the body is replaced outright — guessing the boundary by matching
// text would be worse than losing the marker.
export function applyTemplate(currentBodyHtml: string, templateHtml: string): string {
  const signature = extractSignatureBlock(currentBodyHtml)
  return signature ? `${templateHtml}${signature}` : templateHtml
}
