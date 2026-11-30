/**
 * Builds the printable HTML document for an open conversation (wave 3:
 * Ctrl+P, outlook scheme). Pure — App ships the generated HTML over
 * thread:print to a hidden main-process window that renders it and opens the
 * system print dialog. Reuses the reader's HTML sanitization (stripActiveMarkup)
 * and escapes text/header content, with the same script-less CSP as the
 * reader iframe but with remote images allowed.
 */

// Printable document for the open conversation (wave 3: Ctrl+P, outlook
// scheme). Pure — App builds the HTML with the translator and ships it over
// thread:print; a hidden main-process window renders it and opens the system
// print dialog. Bodies reuse the reader's safety rails: stripActiveMarkup for
// HTML (no <meta>/<base> refresh or re-target tricks), escaping for text and
// every header line. Same script-less CSP as the reader iframe, but remote
// images are allowed — printing is an explicit user action on a conversation
// the user is looking at.

import { stripActiveMarkup } from '../../../shared/html'
import { displayName, emailOf } from '../../../shared/address'
import type { MessageRow, ThreadRow } from '../../../shared/types'
import type { TFunction } from '../i18n'

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

export function buildPrintDocument(thread: ThreadRow, messages: MessageRow[], t: TFunction): string {
  const subject = thread.subject || t('common.noSubject')
  const sections = messages.map((m) => {
    const name = displayName(m.from)
    const email = emailOf(m.from)
    const when = new Date(m.headerDate ?? m.date).toLocaleString()
    return [
      '<section>',
      '<div class="hdr">',
      `<div><strong>${esc(t('reader.fromLine', { name, email }))}</strong></div>`,
      `<div>${esc(t('reader.toLine', { value: m.to }))}</div>`,
      m.cc ? `<div>${esc(t('reader.ccLine', { value: m.cc }))}</div>` : '',
      `<div>${esc(when)}</div>`,
      '</div>',
      m.bodyHtml !== null ? stripActiveMarkup(m.bodyHtml) : `<pre>${esc(m.bodyText ?? '')}</pre>`,
      '</section>',
    ].join('')
  })
  return [
    '<!doctype html><html><head><meta charset="utf-8">',
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src * data:; style-src 'unsafe-inline'">`,
    `<title>${esc(subject)}</title>`,
    '<style>',
    'body{margin:24px;font-family:system-ui;font-size:13px;line-height:1.6;color:#202124}',
    'h1{font-size:18px;margin:0 0 16px}',
    'section{border-top:1px solid #ddd;padding:12px 0}',
    '.hdr{margin-bottom:10px;color:#5f6368}',
    'pre{white-space:pre-wrap;font-family:inherit}',
    'img{max-width:100%}',
    '</style></head><body>',
    `<h1>${esc(subject)}</h1>`,
    ...sections,
    '</body></html>',
  ].join('')
}
