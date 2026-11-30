// Tests: View counts — thread aggregation by view type.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { upsertMessages, upsertThread } from '../src/main/store/threads'
import { addSnooze } from '../src/main/store/snoozes'
import { upsertDraftRow } from '../src/main/store/drafts'
import { getViewCounts } from '../src/main/store/view-counts'
import type { ComposePayload, MessageRow, ThreadRow } from '../src/shared/types'

const mkThread = (over: Partial<ThreadRow>): ThreadRow => ({
  id: 'tX',
  snippet: 's',
  subject: 'subj',
  participants: 'p',
  lastMessageAt: 1,
  unread: false,
  labelIds: ['INBOX'],
  ...over,
})

const mkMessage = (over: Partial<MessageRow>): MessageRow => ({
  id: 'mX',
  threadId: 'tX',
  from: 'someone@example.com',
  to: 'me@example.com',
  cc: '',
  subject: 'subj',
  date: 1,
  headerDate: null,
  messageIdHeader: '',
  referencesHeader: '',
  bodyHtml: null,
  bodyText: null,
  attachments: [],
  labelIds: [],
  ...over,
})

const payload = (): ComposePayload => ({
  from: 'me@x.com', to: ['bob@y.com'], cc: [], bcc: [], subject: 'Draft hi', text: 'hi', html: '<p>hi</p>', attachments: [],
})

test('getViewCounts: inbox is UNREAD-in-inbox, other views are total thread counts', () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id

  // Inbox: 2 threads, 1 unread
  upsertThread(db, accountId, mkThread({ id: 't-inbox-unread', unread: true, labelIds: ['INBOX', 'UNREAD'] }))
  upsertThread(db, accountId, mkThread({ id: 't-inbox-read', unread: false, labelIds: ['INBOX'] }))

  // Starred: 2 threads
  upsertThread(db, accountId, mkThread({ id: 't-star-1', labelIds: ['INBOX', 'STARRED'] }))
  upsertThread(db, accountId, mkThread({ id: 't-star-2', labelIds: ['STARRED'] }))

  // Sent: 1 thread
  upsertThread(db, accountId, mkThread({ id: 't-sent', labelIds: ['SENT'] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm-sent', threadId: 't-sent', labelIds: ['SENT'] })])

  // Spam: 1 thread
  upsertThread(db, accountId, mkThread({ id: 't-spam', labelIds: ['SPAM'] }))

  // Trash: 2 threads
  upsertThread(db, accountId, mkThread({ id: 't-trash-1', labelIds: ['TRASH'] }))
  upsertThread(db, accountId, mkThread({ id: 't-trash-2', labelIds: ['TRASH'] }))

  // Archive: 1 archived (received) thread
  upsertThread(db, accountId, mkThread({ id: 't-archive', labelIds: [] }))
  upsertMessages(db, accountId, [mkMessage({ id: 'm-archive', threadId: 't-archive', labelIds: [] })])

  // Gmail categories: 1 social, 1 updates, 1 promotions (0 forums)
  upsertThread(db, accountId, mkThread({ id: 't-social', labelIds: ['INBOX', 'CATEGORY_SOCIAL'] }))
  upsertThread(db, accountId, mkThread({ id: 't-updates', labelIds: ['CATEGORY_UPDATES'] }))
  upsertThread(db, accountId, mkThread({ id: 't-promo', labelIds: ['INBOX', 'CATEGORY_PROMOTIONS'] }))

  // Important: 2 (Gmail's importance markers are the IMPORTANT label)
  upsertThread(db, accountId, mkThread({ id: 't-imp1', labelIds: ['INBOX', 'IMPORTANT'] }))
  upsertThread(db, accountId, mkThread({ id: 't-imp2', labelIds: ['IMPORTANT'] }))

  // Snoozed: 2
  addSnooze(db, accountId, 't-inbox-unread', Date.now() + 1000)
  addSnooze(db, accountId, 't-inbox-read', Date.now() + 2000)

  // Drafts: 3
  upsertDraftRow(db, accountId, { draftId: 'd1', payload: payload(), updatedAt: 1 })
  upsertDraftRow(db, accountId, { draftId: 'd2', payload: payload(), updatedAt: 2 })
  upsertDraftRow(db, accountId, { draftId: 'd3', payload: payload(), updatedAt: 3 })

  const counts = getViewCounts(db, accountId)
  expect(counts).toEqual({
    inbox: 1,
    starred: 2,
    important: 2,
    snoozed: 2,
    sent: 1,
    drafts: 3,
    archive: 1,
    spam: 1,
    trash: 2,
    allmail: 11,
    social: 1,
    updates: 1,
    forums: 0,
    promotions: 1,
  })
})

test('getViewCounts is isolated per account', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@example.com', Buffer.from('rt2')).id
  upsertThread(db, a, mkThread({ id: 't1', labelIds: ['SENT'] }))
  expect(getViewCounts(db, b).sent).toBe(0)
  expect(getViewCounts(db, a).sent).toBe(1)
})
