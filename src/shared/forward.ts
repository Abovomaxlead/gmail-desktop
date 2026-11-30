/**
 * Builds the compose seed for "Forward": prefixes the subject with "Fwd:"
 * (unless already present) and prepends a quoted "---------- Forwarded
 * message ----------" header block (From/Date/Subject/To) before the
 * original message body, HTML-escaping the header values.
 */
import type { ComposeSeed, MessageRow } from './types'

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

export function forwardSeed(msg: MessageRow): ComposeSeed {
  const body = msg.bodyHtml ?? `<div>${esc(msg.bodyText ?? '').replace(/\n/g, '<br>')}</div>`
  return {
    subject: /^fwd:/i.test(msg.subject) ? msg.subject : `Fwd: ${msg.subject}`,
    html: [
      '<br><br>---------- Forwarded message ----------<br>',
      `From: ${esc(msg.from)}<br>`,
      `Date: ${new Date(msg.date).toUTCString()}<br>`,
      `Subject: ${esc(msg.subject)}<br>`,
      `To: ${esc(msg.to)}<br><br>`,
      body,
    ].join(''),
  }
}
