// Tests: Gmail API mapping — extracts headers, bodies, attachments from Gmail message objects.

import { expect, test } from 'vitest'
import { decodeBase64Url, headerValue, mapMessage, mapThread } from '../src/main/gmail/mapping'
import { threadFull } from './fixtures/thread-full'
import { threadMetadata } from './fixtures/thread-metadata'

test('decodeBase64Url round-trips utf8', () => {
  expect(decodeBase64Url(Buffer.from('héllo ✓', 'utf8').toString('base64url'))).toBe('héllo ✓')
})

test('headerValue is case-insensitive and defaults to empty', () => {
  const headers = [{ name: 'Message-ID', value: '<x@y>' }]
  expect(headerValue(headers, 'message-id')).toBe('<x@y>')
  expect(headerValue(headers, 'Subject')).toBe('')
  expect(headerValue(undefined, 'Subject')).toBe('')
})

test('mapMessage extracts headers, bodies and attachment metadata', () => {
  const m = mapMessage(threadFull.messages![1])
  expect(m.id).toBe('m2')
  expect(m.threadId).toBe('t1')
  expect(m.from).toBe('bob@example.com')
  expect(m.cc).toBe('luca.manuel@abovomaxlead.nl')
  expect(m.date).toBe(1720000100000)
  expect(m.messageIdHeader).toBe('<msg-2@example.com>')
  expect(m.referencesHeader).toBe('<msg-1@example.com>')
  expect(m.headerDate).toBe(Date.parse('Tue, 03 Jul 2024 10:15:00 +0000'))
  expect(m.bodyText).toBe('Reply plain')
  expect(m.bodyHtml).toBe('<p>Reply html</p>')
  expect(m.attachments).toEqual([{ filename: 'q3.pdf', mimeType: 'application/pdf', sizeBytes: 12345, attachmentId: 'att-1' }])
  expect(m.labelIds).toEqual(['INBOX', 'UNREAD'])
})

test('mapMessage parses the RFC822 Date header to epoch ms', () => {
  const base = { id: 'x', threadId: 't', internalDate: '1720000000000' }
  const withDate = mapMessage({
    ...base,
    payload: { mimeType: 'text/plain', headers: [{ name: 'Date', value: 'Wed, 21 Oct 2015 07:28:00 GMT' }] },
  })
  expect(withDate.headerDate).toBe(Date.parse('Wed, 21 Oct 2015 07:28:00 GMT'))
})

test('mapMessage yields null header date when absent or unparseable', () => {
  const base = { id: 'x', threadId: 't', internalDate: '1720000000000' }
  const missing = mapMessage({ ...base, payload: { mimeType: 'text/plain', headers: [{ name: 'From', value: 'a@b.c' }] } })
  const garbage = mapMessage({ ...base, payload: { mimeType: 'text/plain', headers: [{ name: 'Date', value: 'not a date' }] } })
  expect(missing.headerDate).toBeNull()
  expect(garbage.headerDate).toBeNull()
})

test('mapThread aggregates subject, participants, unread and labels', () => {
  const { thread, messages } = mapThread(threadFull)
  expect(messages).toHaveLength(2)
  expect(thread.id).toBe('t1')
  expect(thread.subject).toBe('Quarterly numbers')
  expect(thread.snippet).toBe('Latest reply')
  expect(thread.lastMessageAt).toBe(1720000100000)
  expect(thread.unread).toBe(true)
  expect(thread.labelIds.sort()).toEqual(['INBOX', 'UNREAD'])
  expect(thread.participants).toBe('Ada Lovelace, bob@example.com')
})

test('mapThread works on metadata-format threads (no bodies)', () => {
  const { thread, messages } = mapThread(threadMetadata)
  expect(thread.subject).toBe('Quarterly numbers')
  expect(thread.unread).toBe(true)
  expect(messages[0].bodyHtml).toBeNull()
  expect(messages[0].bodyText).toBeNull()
})
