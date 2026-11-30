// Tests: MIME message builder — builds multipart/alternative with text, HTML, and base64 encoding.

import { expect, test } from 'vitest'
import { buildMime, toRawBase64Url } from '../src/main/gmail/mime'
import type { ComposePayload } from '../src/shared/types'

const base: ComposePayload = {
  from: 'me@example.com',
  to: ['a@x.com', 'b@x.com'],
  cc: [],
  bcc: [],
  subject: 'Hello world',
  text: 'plain body',
  html: '<p>html body</p>',
  attachments: [],
}

test('a simple message is multipart/alternative with both bodies', () => {
  const mime = buildMime(base)
  expect(mime).toContain('From: me@example.com\r\n')
  expect(mime).toContain('To: a@x.com, b@x.com\r\n')
  expect(mime).toContain('Subject: Hello world\r\n')
  expect(mime).toContain('MIME-Version: 1.0\r\n')
  expect(mime).toContain('Content-Type: multipart/alternative')
  expect(mime).not.toContain('Cc:')
  expect(mime).not.toContain('Bcc:')
  expect(mime).toContain('Content-Type: text/plain; charset=UTF-8')
  expect(mime).toContain('Content-Type: text/html; charset=UTF-8')
  expect(mime).toContain(Buffer.from('plain body', 'utf8').toString('base64'))
  expect(mime).toContain(Buffer.from('<p>html body</p>', 'utf8').toString('base64'))
  // exactly one blank line separates headers from body
  expect(mime.split('\r\n\r\n')[0]).toContain('MIME-Version: 1.0')
})

test('cc and reply headers appear when set', () => {
  const mime = buildMime({
    ...base,
    cc: ['c@x.com'],
    bcc: ['d@x.com'],
    inReplyTo: '<msg-1@example.com>',
    references: '<msg-0@example.com> <msg-1@example.com>',
  })
  expect(mime).toContain('Cc: c@x.com\r\n')
  expect(mime).toContain('Bcc: d@x.com\r\n')
  expect(mime).toContain('In-Reply-To: <msg-1@example.com>\r\n')
  expect(mime).toContain('References: <msg-0@example.com> <msg-1@example.com>\r\n')
})

test('non-ascii subjects are RFC 2047 encoded', () => {
  const mime = buildMime({ ...base, subject: 'Héllo ✓' })
  expect(mime).toContain(`Subject: =?UTF-8?B?${Buffer.from('Héllo ✓', 'utf8').toString('base64')}?=\r\n`)
})

test('attachments switch the message to multipart/mixed', () => {
  const pdf = Buffer.from('fake-pdf-bytes').toString('base64')
  const mime = buildMime({
    ...base,
    attachments: [{ filename: 'q3.pdf', mimeType: 'application/pdf', contentBase64: pdf }],
  })
  expect(mime).toContain('Content-Type: multipart/mixed')
  expect(mime).toContain('Content-Type: multipart/alternative')
  expect(mime).toContain('Content-Type: application/pdf; name="q3.pdf"')
  expect(mime).toContain('Content-Disposition: attachment; filename="q3.pdf"')
  expect(mime).toContain(pdf)
  // mixed wrapper must close after the attachment
  expect(mime.trimEnd().endsWith('--')).toBe(true)
})

test('toRawBase64Url produces url-safe base64 that decodes back', () => {
  const raw = toRawBase64Url(buildMime(base))
  expect(raw).toMatch(/^[A-Za-z0-9_-]+$/)
  expect(Buffer.from(raw, 'base64url').toString('utf8')).toBe(buildMime(base))
})

test('long bodies are wrapped to 76-char base64 lines', () => {
  const mime = buildMime({ ...base, text: 'x'.repeat(5000) })
  const bodyLines = mime.split('\r\n\r\n').slice(1).join('\r\n\r\n').split('\r\n')
  for (const line of bodyLines) expect(line.length).toBeLessThanOrEqual(76)
})

test('crlf in header-bound values cannot forge extra headers', () => {
  const mime = buildMime({
    ...base,
    to: ['a@x.com\r\nBcc: evil@x.com'],
    inReplyTo: '<msg-1@example.com>\r\nX-Injected: 1',
  })
  expect(mime).not.toMatch(/\r\nBcc:/i)
  expect(mime).not.toMatch(/\r\nX-Injected:/i)
  expect(mime).toContain('To: a@x.com Bcc: evil@x.com\r\n')
})

test('hostile attachment metadata is neutralized', () => {
  const mime = buildMime({
    ...base,
    attachments: [
      {
        filename: 'a"; name="b\r\nX-Evil: 1',
        mimeType: 'application/pdf\r\nX-Evil: 1',
        contentBase64: Buffer.from('x').toString('base64'),
      },
    ],
  })
  expect(mime).not.toMatch(/\r\nX-Evil:/i)
  expect(mime).toContain('Content-Type: application/octet-stream; name="a_; name=_b X-Evil: 1"')
})

test('From keeps a bare alias address untouched', () => {
  expect(buildMime({ ...base, from: 'info@corp.com' })).toContain('From: info@corp.com\r\n')
})

test('From renders a send-as display name', () => {
  expect(buildMime({ ...base, from: 'Info Desk <info@corp.com>' })).toContain('From: Info Desk <info@corp.com>\r\n')
})

test('From quotes a display name containing a comma', () => {
  expect(buildMime({ ...base, from: 'Corp, Info <info@corp.com>' })).toContain(
    'From: "Corp, Info" <info@corp.com>\r\n',
  )
})

test('From RFC 2047-encodes a non-ASCII display name instead of quoting it', () => {
  const out = buildMime({ ...base, from: 'Bäckerei Müller <info@corp.com>' })
  expect(out).toContain(`From: =?UTF-8?B?${Buffer.from('Bäckerei Müller', 'utf8').toString('base64')}?= <info@corp.com>`)
})

test('From strips a header injection attempt in the alias', () => {
  const out = buildMime({ ...base, from: 'Evil\r\nBcc: leak@x.com <info@corp.com>' })
  expect(out).not.toMatch(/\r\nBcc: leak@x\.com/)
  expect(out).toContain('info@corp.com')
})
