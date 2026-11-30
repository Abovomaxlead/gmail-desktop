/**
 * Builds outgoing RFC 2822 MIME messages from a ComposePayload for sending via
 * the Gmail API. Assembles multipart/alternative (plain text + HTML) bodies,
 * optionally nested in multipart/mixed with base64-encoded attachments, with
 * header encoding/sanitization; also base64url-encodes the final MIME for the
 * Gmail `raw` message field.
 */

import { formatAddress } from '../../shared/address'
import type { ComposePayload } from '../../shared/types'

const CRLF = '\r\n'
// Fixed boundaries are safe: every body part is base64-encoded, so the
// boundary string cannot occur inside part content.
const ALT = 'gmn-alt-0000000000'
const MIX = 'gmn-mix-0000000000'

function base64Lines(buf: Buffer): string {
  const b64 = buf.toString('base64')
  const lines: string[] = []
  for (let i = 0; i < b64.length; i += 76) lines.push(b64.slice(i, i + 76))
  return lines.join(CRLF)
}

function encodeHeaderValue(value: string): string {
  if (/^[\x20-\x7e]*$/.test(value)) return value
  return `=?UTF-8?B?${Buffer.from(value, 'utf8').toString('base64')}?=`
}

function headerSafe(value: string): string {
  return value.replace(/[\r\n\0]+/g, ' ').trim()
}

/**
 * Render a From value as a valid header. Send-as aliases carry a display name,
 * so `from` may arrive as `Name <a@b>`; a raw copy would emit an unencoded 8-bit
 * name for anything non-ASCII. Split the name off, RFC 2047-encode it when it is
 * non-ASCII (an encoded word must NOT be quoted), and otherwise quote it only
 * when it contains a character that would break the address parse.
 */
function fromHeader(from: string): string {
  const safe = headerSafe(from)
  const m = /^(.*?)<([^<>]+)>\s*$/.exec(safe)
  if (!m) return safe
  const email = m[2].trim()
  const name = m[1].trim().replace(/^"(.*)"$/, '$1')
  if (!name) return email
  const encoded = encodeHeaderValue(name)
  if (encoded !== name) return `${encoded} <${email}>`
  return formatAddress({ name, email })
}

function safeFilename(name: string): string {
  const cleaned = headerSafe(name).replace(/["\\]/g, '_')
  return cleaned || 'attachment'
}

function safeMimeType(type: string): string {
  return /^[\w.+-]+\/[\w.+-]+$/.test(type) ? type : 'application/octet-stream'
}

function textPart(mimeType: string, content: string): string {
  return [
    `Content-Type: ${mimeType}; charset=UTF-8`,
    'Content-Transfer-Encoding: base64',
    '',
    base64Lines(Buffer.from(content, 'utf8')),
  ].join(CRLF)
}

export function buildMime(p: ComposePayload): string {
  const headers = [
    `From: ${fromHeader(p.from)}`,
    `To: ${p.to.map(headerSafe).join(', ')}`,
    ...(p.cc.length > 0 ? [`Cc: ${p.cc.map(headerSafe).join(', ')}`] : []),
    ...(p.bcc.length > 0 ? [`Bcc: ${p.bcc.map(headerSafe).join(', ')}`] : []),
    `Subject: ${encodeHeaderValue(headerSafe(p.subject))}`,
    ...(p.inReplyTo ? [`In-Reply-To: ${headerSafe(p.inReplyTo)}`] : []),
    ...(p.references ? [`References: ${headerSafe(p.references)}`] : []),
    'MIME-Version: 1.0',
  ]

  const alternative = [
    `--${ALT}`,
    textPart('text/plain', p.text),
    `--${ALT}`,
    textPart('text/html', p.html),
    `--${ALT}--`,
  ].join(CRLF)

  if (p.attachments.length === 0) {
    return [...headers, `Content-Type: multipart/alternative; boundary="${ALT}"`, '', alternative].join(CRLF)
  }

  const attachmentParts = p.attachments.map((a) =>
    [
      `--${MIX}`,
      `Content-Type: ${safeMimeType(a.mimeType)}; name="${safeFilename(a.filename)}"`,
      'Content-Transfer-Encoding: base64',
      `Content-Disposition: attachment; filename="${safeFilename(a.filename)}"`,
      '',
      base64Lines(Buffer.from(a.contentBase64, 'base64')),
    ].join(CRLF),
  )

  return [
    ...headers,
    `Content-Type: multipart/mixed; boundary="${MIX}"`,
    '',
    `--${MIX}`,
    `Content-Type: multipart/alternative; boundary="${ALT}"`,
    '',
    alternative,
    ...attachmentParts,
    `--${MIX}--`,
  ].join(CRLF)
}

export function toRawBase64Url(mime: string): string {
  return Buffer.from(mime, 'utf8').toString('base64url')
}
