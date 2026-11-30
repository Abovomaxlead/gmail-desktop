// Tests: Forward message seed — prefixes Fwd:, quotes original, and starts new thread.

import { expect, test } from 'vitest'
import { forwardSeed } from '../src/shared/forward'
import type { MessageRow } from '../src/shared/types'

const msg = (over: Partial<MessageRow> = {}): MessageRow => ({
  id: 'm1', threadId: 't1', from: 'Bob <bob@y.com>', to: 'me@x.com', cc: '', subject: 'Numbers',
  date: Date.UTC(2026, 6, 1), headerDate: null, messageIdHeader: '<x@y>', referencesHeader: '', bodyHtml: '<p>hi</p>',
  bodyText: 'hi', attachments: [], labelIds: ['INBOX'], ...over,
})

test('forwardSeed prefixes Fwd:, quotes the original, and starts a new thread', () => {
  const seed = forwardSeed(msg())
  expect(seed.subject).toBe('Fwd: Numbers')
  expect(seed.threadId).toBeUndefined()
  expect(seed.html).toContain('Forwarded message')
  expect(seed.html).toContain('Bob &lt;bob@y.com&gt;')
  expect(seed.html).toContain('<p>hi</p>')
})

test('forwardSeed does not double the prefix and falls back to escaped text bodies', () => {
  const seed = forwardSeed(msg({ subject: 'Fwd: Numbers', bodyHtml: null, bodyText: 'a < b' }))
  expect(seed.subject).toBe('Fwd: Numbers')
  expect(seed.html).toContain('a &lt; b')
})
