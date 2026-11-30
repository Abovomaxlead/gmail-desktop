// Tests: Reply draft — recipient and header composition.

import { expect, test } from 'vitest'
import { payloadToSeed, replyDraft } from '../src/shared/reply'
import type { MessageRow, ThreadRow } from '../src/shared/types'
import type { SendAsAlias } from '../src/shared/sendAs'

const msg: MessageRow = {
  id: 'm2',
  threadId: 't1',
  from: '"Ada Lovelace" <ada@example.com>',
  to: 'me@mine.com, bob@example.com',
  cc: 'carol@example.com, me@mine.com',
  subject: 'Re: Quarterly numbers',
  date: 1720000100000,
  headerDate: null,
  messageIdHeader: '<msg-2@example.com>',
  referencesHeader: '<msg-1@example.com>',
  bodyHtml: null,
  bodyText: null,
  attachments: [],
  labelIds: ['INBOX'],
}

const thread: ThreadRow = {
  id: 't1',
  snippet: '',
  subject: 'Quarterly numbers',
  participants: '',
  lastMessageAt: 0,
  unread: false,
  labelIds: ['INBOX'],
}

test('plain reply targets only the sender and threads correctly', () => {
  const d = replyDraft(msg, thread, 'me@mine.com', false)
  expect(d.to).toBe('"Ada Lovelace" <ada@example.com>')
  expect(d.cc).toBe('')
  expect(d.subject).toBe('Re: Quarterly numbers')
  expect(d.threadId).toBe('t1')
  expect(d.inReplyTo).toBe('<msg-2@example.com>')
  expect(d.references).toBe('<msg-1@example.com> <msg-2@example.com>')
})

test('reply-all includes To and Cc minus self', () => {
  const d = replyDraft(msg, thread, 'me@mine.com', true)
  expect(d.to).toBe('"Ada Lovelace" <ada@example.com>, bob@example.com')
  expect(d.cc).toBe('carol@example.com')
})

test('subject gains a single Re: prefix', () => {
  const d = replyDraft({ ...msg, subject: 'Quarterly numbers' }, { ...thread, subject: 'Quarterly numbers' }, 'me@mine.com', false)
  expect(d.subject).toBe('Re: Quarterly numbers')
  const d2 = replyDraft(msg, { ...thread, subject: 'Re: Quarterly numbers' }, 'me@mine.com', false)
  expect(d2.subject).toBe('Re: Quarterly numbers')
})

test('references falls back to just the message id when there is no chain', () => {
  const d = replyDraft({ ...msg, referencesHeader: '' }, thread, 'me@mine.com', false)
  expect(d.references).toBe('<msg-2@example.com>')
})

test('reply-all cc drops addresses already in to even with different formatting', () => {
  const m = { ...msg, to: 'me@mine.com, "Bob Example" <bob@example.com>', cc: 'bob@example.com, carol@example.com' }
  const d = replyDraft(m, thread, 'me@mine.com', true)
  expect(d.to).toBe('"Ada Lovelace" <ada@example.com>, "Bob Example" <bob@example.com>')
  expect(d.cc).toBe('carol@example.com')
})

// --- send-as aliases ---

const alias = (email: string, over: Partial<SendAsAlias> = {}): SendAsAlias => ({
  email,
  displayName: '',
  isPrimary: false,
  isDefault: false,
  verified: true,
  signature: '',
  ...over,
})

const toInfo: MessageRow = { ...msg, to: 'info@mine.com, bob@example.com', cc: '' }

test('replyDraft leaves from empty-handed when the account has no aliases', () => {
  expect(replyDraft(msg, thread, 'me@mine.com', false).from).toBe('me@mine.com')
})

test('replyDraft answers from the alias the mail arrived at', () => {
  const aliases = [alias('me@mine.com', { isPrimary: true }), alias('info@mine.com')]
  expect(replyDraft(toInfo, thread, 'me@mine.com', false, aliases).from).toBe('info@mine.com')
})

test('replyDraft falls back to the default alias for mail addressed elsewhere', () => {
  const aliases = [alias('me@mine.com', { isPrimary: true }), alias('info@mine.com', { isDefault: true })]
  expect(replyDraft({ ...msg, to: 'someone@else.com', cc: '' }, thread, 'me@mine.com', false, aliases).from).toBe(
    'info@mine.com',
  )
})

test('reply-all never addresses the reply back to one of our own aliases', () => {
  const aliases = [alias('me@mine.com', { isPrimary: true }), alias('info@mine.com')]
  const seed = replyDraft(toInfo, thread, 'me@mine.com', true, aliases)
  expect(seed.to).toBe('"Ada Lovelace" <ada@example.com>, bob@example.com')
  expect(seed.to).not.toContain('info@mine.com')
})

test('reply-all still drops an alias that appears in Cc', () => {
  const aliases = [alias('me@mine.com', { isPrimary: true }), alias('info@mine.com')]
  const withCc: MessageRow = { ...msg, to: 'bob@example.com', cc: 'info@mine.com, carol@example.com' }
  expect(replyDraft(withCc, thread, 'me@mine.com', true, aliases).cc).toBe('carol@example.com')
})

test('payloadToSeed hands the composer back a bare From address', () => {
  const seed = payloadToSeed({
    from: 'Info Desk <info@mine.com>',
    to: ['a@x.com'],
    cc: [],
    bcc: [],
    subject: 's',
    text: '',
    html: '',
    attachments: [],
  })
  expect(seed.from).toBe('info@mine.com')
})
