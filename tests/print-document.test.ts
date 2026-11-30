// Tests: Print document — HTML generation from threads and messages.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { buildPrintDocument } from '../src/renderer/src/lib/printDocument'
import type { MessageRow, ThreadRow } from '../src/shared/types'

function msg(partial: Partial<MessageRow> & { id: string }): MessageRow {
  return {
    threadId: 't1',
    from: 'Ada <ada@x.com>',
    to: 'me@x.com',
    cc: '',
    subject: 's',
    date: 1_700_000_000_000,
    headerDate: null,
    messageIdHeader: '',
    referencesHeader: '',
    bodyHtml: null,
    bodyText: null,
    attachments: [],
    labelIds: [],
    ...partial,
  }
}
function thread(subject: string): ThreadRow {
  return { id: 't1', snippet: '', subject, participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] }
}

test('the subject lands escaped in title and heading; empty falls back to (no subject)', () => {
  const doc = buildPrintDocument(thread('Q3 <review>'), [msg({ id: 'm1', bodyText: 'hi' })], t)
  expect(doc).toContain('<title>Q3 &lt;review&gt;</title>')
  expect(doc).toContain('<h1>Q3 &lt;review&gt;</h1>')
  const untitled = buildPrintDocument(thread(''), [msg({ id: 'm1', bodyText: 'hi' })], t)
  expect(untitled).toContain(`<h1>${t('common.noSubject')}</h1>`)
})

test('header lines are the localized reader lines, escaped; cc only when present', () => {
  const doc = buildPrintDocument(thread('s'), [msg({ id: 'm1', cc: 'x@y.z', bodyText: 'hi' })], t)
  expect(doc).toContain('from: Ada &lt;ada@x.com&gt;')
  expect(doc).toContain(t('reader.toLine', { value: 'me@x.com' }))
  expect(doc).toContain(t('reader.ccLine', { value: 'x@y.z' }))
  const noCc = buildPrintDocument(thread('s'), [msg({ id: 'm1', bodyText: 'hi' })], t)
  expect(noCc).not.toContain('cc:')
})

test('HTML bodies keep their markup but lose <meta>/<base> refresh tricks', () => {
  const doc = buildPrintDocument(
    thread('s'),
    [msg({ id: 'm1', bodyHtml: '<meta http-equiv="refresh" content="0"><base href="https://evil"><p>Hello</p>' })],
    t,
  )
  expect(doc).toContain('<p>Hello</p>')
  expect(doc).not.toContain('http-equiv="refresh"')
  expect(doc).not.toContain('<base href="https://evil"')
})

test('text bodies are escaped inside <pre>', () => {
  const doc = buildPrintDocument(thread('s'), [msg({ id: 'm1', bodyText: 'a < b & <script>' })], t)
  expect(doc).toContain('<pre>a &lt; b &amp; &lt;script&gt;</pre>')
})

test('every message becomes one section; the document carries a script-less CSP', () => {
  const doc = buildPrintDocument(
    thread('s'),
    [msg({ id: 'm1', bodyText: 'one' }), msg({ id: 'm2', bodyText: 'two' })],
    t,
  )
  expect(doc.match(/<section>/g)).toHaveLength(2)
  expect(doc).toContain("default-src 'none'")
  expect(doc).toContain('img-src * data:')
})
