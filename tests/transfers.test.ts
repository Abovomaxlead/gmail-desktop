// Tests: Message transfer — cross-account copying and label handling.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { setConnectionState, upsertAccount } from '../src/main/store/accounts'
import {
  claimNextTransfer, enqueueTransfers, listActiveTransfers, markTransferFailed, recoverInterruptedTransfers,
} from '../src/main/store/transfers'
import { upsertMessages, upsertThread } from '../src/main/store/threads'
import { replaceLabels } from '../src/main/store/labels'
import { processTransfers, type TransferClient } from '../src/main/sync/transfer'
import type { DB } from '../src/main/store/db'
import type { TransferRow, MessageRow } from '../src/shared/types'

function seedMessage(accountId: number, overrides: Partial<MessageRow> = {}): MessageRow {
  return {
    id: 'm1',
    threadId: 't1',
    from: 'sender@x.com',
    to: 'personal@x.com',
    cc: '',
    subject: 'Hello',
    date: 500,
    headerDate: null,
    messageIdHeader: '<m1@x.com>',
    referencesHeader: '',
    bodyHtml: null,
    bodyText: null,
    attachments: [],
    labelIds: ['INBOX'],
    ...overrides,
  }
}

function seed(db: DB) {
  const a = upsertAccount(db, 'personal@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'work@x.com', Buffer.from('rt')).id
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm1', threadSubject: 'Hello', targetLabelId: 'INBOX', unread: true },
  ])
  return { a, b }
}

test('processTransfers fetches raw from source and inserts into target with labels', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`raw:${a}:m1`, `ins:${b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL`])
  expect(listActiveTransfers(db)).toEqual([]) // done rows are not active
})

test('processTransfers preserves the source CATEGORY_ label on the copy so it lands in a Gmail tab', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  upsertMessages(db, a, [seedMessage(a, { labelIds: ['INBOX', 'CATEGORY_UPDATES'] })])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`raw:${a}:m1`, `ins:${b}:RAW64:INBOX,UNREAD,CATEGORY_UPDATES`])
})

test('processTransfers falls back to CATEGORY_PERSONAL when the source has no CATEGORY_ label', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  upsertMessages(db, a, [seedMessage(a, { labelIds: ['INBOX'] })])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`raw:${a}:m1`, `ins:${b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL`])
})

test('processTransfers falls back to CATEGORY_PERSONAL when the source message row is missing locally', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  const done: TransferRow[] = []
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000, (item) => done.push(item))
  expect(log).toEqual([`raw:${a}:m1`, `ins:${b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL`])
  expect(done).toHaveLength(1)
})

test('processTransfers invokes onDone with the completed item after a successful insert', async () => {
  const db = openDb(':memory:')
  const { b } = seed(db)
  const done: TransferRow[] = []
  const clientFor = (): TransferClient => ({
    getMessageRaw: async () => ({ raw: 'RAW64' }),
    insertMessage: async () => ({ id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000, (item) => done.push(item))
  expect(done).toHaveLength(1)
  expect(done[0].messageId).toBe('m1')
  expect(done[0].targetAccountId).toBe(b)
})

test('processTransfers does not invoke onDone when the copy fails', async () => {
  const db = openDb(':memory:')
  seed(db)
  const done: TransferRow[] = []
  const clientFor = (): TransferClient => ({
    getMessageRaw: async () => { throw new Error('boom') },
    insertMessage: async () => ({ id: 'x' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000, (item) => done.push(item))
  expect(done).toEqual([])
})

test('failures back off and eventually stick as failed; interrupted copies recover as failed', async () => {
  const db = openDb(':memory:')
  seed(db)
  const clientFor = (): TransferClient => ({
    getMessageRaw: async () => { throw new Error('boom') },
    insertMessage: async () => ({ id: 'x' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  const row = listActiveTransfers(db)[0]
  expect(row.state).toBe('pending') // first failure → retry scheduled
  expect(row.attempts).toBe(1)
  for (let i = 0; i < 5; i++) {
    db.prepare(`UPDATE transfers SET next_attempt_at = 0`).run()
    await processTransfers(db, clientFor, () => {}, 1000)
  }
  expect(listActiveTransfers(db)[0].state).toBe('failed')

  db.prepare(`UPDATE transfers SET state = 'copying'`).run()
  expect(recoverInterruptedTransfers(db)).toBe(1)
  expect(listActiveTransfers(db)[0].state).toBe('failed')
})

test('processTransfers holds a transfer while the source or target account needs reconnect', async () => {
  const db = openDb(':memory:')
  const { a } = seed(db)
  setConnectionState(db, a, 'reconnect_needed')
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([])
  const row = listActiveTransfers(db)[0]
  expect(row.state).toBe('pending')
  expect(row.attempts).toBe(0)
})

test("'copy' rows record the inserted target message id for later label re-use", async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  const clientFor = (): TransferClient => ({
    getMessageRaw: async () => ({ raw: 'RAW64' }),
    insertMessage: async () => ({ id: 'tgt-42' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  const row = db.prepare(`SELECT target_message_id FROM transfers WHERE source_account_id=? AND target_account_id=?`).get(a, b) as { target_message_id: string }
  expect(row.target_message_id).toBe('tgt-42')
})

test("'label' rows add the label to the recorded target copy without importing", async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'personal@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'work@x.com', Buffer.from('rt')).id
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm1', threadSubject: 'Hi', targetLabelId: 'Y', unread: false, kind: 'label', targetMessageId: 'tgt-9' },
  ])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async () => { throw new Error('should not import for a label row') },
    insertMessage: async () => { throw new Error('should not import for a label row') },
    modifyMessage: async (mid, add, remove) => (log.push(`mod:${id}:${mid}:+${add.join(',')}:-${remove.join(',')}`), {}),
    getRfc822MessageId: async () => { throw new Error('should not need Message-ID when target id is known') },
    findMessageIdByRfc822: async () => null,
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`mod:${b}:tgt-9:+Y:-`])
  expect(listActiveTransfers(db)).toEqual([])
})

test("'label' rows without a recorded id locate the copy by Message-ID and backfill it", async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'personal@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'work@x.com', Buffer.from('rt')).id
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm1', threadSubject: 'Hi', targetLabelId: 'Y', unread: false, kind: 'label' },
  ])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async () => ({ raw: '' }),
    insertMessage: async () => ({ id: 'x' }),
    modifyMessage: async (mid, add) => (log.push(`mod:${id}:${mid}:${add.join(',')}`), {}),
    getRfc822MessageId: async (mid) => (id === a ? `<${mid}@src>` : null),
    findMessageIdByRfc822: async (rfc) => (id === b && rfc === '<m1@src>' ? 'found-tgt' : null),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`mod:${b}:found-tgt:Y`])
  const row = db.prepare(`SELECT target_message_id FROM transfers WHERE message_id='m1'`).get() as { target_message_id: string }
  expect(row.target_message_id).toBe('found-tgt') // backfilled for next time
})

test("'label' rows fail cleanly when the existing copy cannot be located", async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'personal@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'work@x.com', Buffer.from('rt')).id
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm1', threadSubject: 'Hi', targetLabelId: 'Y', unread: false, kind: 'label' },
  ])
  const clientFor = (): TransferClient => ({
    getMessageRaw: async () => ({ raw: '' }),
    insertMessage: async () => ({ id: 'x' }),
    modifyMessage: async () => ({}),
    getRfc822MessageId: async () => '<m1@src>',
    findMessageIdByRfc822: async () => null, // not found in target
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  const row = listActiveTransfers(db)[0]
  expect(row.state).toBe('pending') // first failure retries
  expect(row.lastError).toMatch(/locate the existing copy/)
})

test('processTransfers carries the source message user labels to the target, creating them by name + color', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  replaceLabels(db, a, [
    { id: 'Label_5', name: 'Work', type: 'user', color: { backgroundColor: '#4a86e8', textColor: '#ffffff' } },
  ])
  upsertMessages(db, a, [seedMessage(a, { labelIds: ['INBOX', 'Label_5'] })])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async (mid) => (log.push(`raw:${id}:${mid}`), { raw: 'RAW64' }),
    insertMessage: async (raw, labels) => (log.push(`ins:${id}:${raw}:${labels.join(',')}`), { id: 'new' }),
    createLabel: async (body) => (
      log.push(`mk:${id}:${body.name}:${body.color ? body.color.backgroundColor + '/' + body.color.textColor : 'nocolor'}`),
      { id: 'Label_TGT' }
    ),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([
    `raw:${a}:m1`,
    `mk:${b}:Work:#4a86e8/#ffffff`,
    `ins:${b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT`,
  ])
})

test('processTransfers carries a thread-level user label the message row lacks (in-app applied labels)', async () => {
  const db = openDb(':memory:')
  const { a } = seed(db) // enqueues copy m1 → INBOX, unread
  replaceLabels(db, a, [{ id: 'Label_9', name: 'Klanten', type: 'user', color: { backgroundColor: '#16a766', textColor: '#ffffff' } }])
  // The message row has NO user label; the thread carries it — exactly how the
  // app stores an in-app label apply (threads.label_ids only, not messages).
  upsertMessages(db, a, [seedMessage(a, { threadId: 't1', labelIds: ['INBOX'] })])
  upsertThread(db, a, {
    id: 't1', snippet: '', subject: 'Hello', participants: '', lastMessageAt: 500, unread: true,
    labelIds: ['INBOX', 'Label_9'],
  })
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async () => ({ raw: 'RAW64' }),
    insertMessage: async (_raw, labels) => (log.push(`ins:${labels.join(',')}`), { id: 'new' }),
    createLabel: async (body) => (log.push(`mk:${body.name}`), { id: 'Label_TGT' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual(['mk:Klanten', 'ins:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT'])
})

test('processTransfers keeps the client bound when creating a carried label (no "this" loss)', async () => {
  const db = openDb(':memory:')
  const { a } = seed(db)
  replaceLabels(db, a, [{ id: 'Label_9', name: 'Klanten', type: 'user' }])
  upsertMessages(db, a, [seedMessage(a, { threadId: 't1', labelIds: ['INBOX', 'Label_9'] })])
  let insertedLabels: string[] | null = null
  const clientFor = (): TransferClient => {
    // createLabel depends on `this` — mirrors the real GmailClient's this.request.
    const self = {
      makeId: () => 'Label_TGT',
      getMessageRaw: async () => ({ raw: 'RAW' }),
      insertMessage: async (_r: string, labels: string[]) => {
        insertedLabels = labels
        return { id: 'new' }
      },
      createLabel(_body: { name: string }) {
        return Promise.resolve({ id: this.makeId() })
      },
    }
    return self as unknown as TransferClient
  }
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(insertedLabels).toContain('Label_TGT')
})

test('processTransfers creates a shared user label only once across a thread moved in one run', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db) // enqueues m1
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm2', threadSubject: 'Hello', targetLabelId: 'INBOX', unread: true },
  ])
  replaceLabels(db, a, [{ id: 'Label_5', name: 'Work', type: 'user', color: { backgroundColor: '#4a86e8', textColor: '#ffffff' } }])
  upsertMessages(db, a, [
    seedMessage(a, { id: 'm1', labelIds: ['INBOX', 'Label_5'] }),
    seedMessage(a, { id: 'm2', labelIds: ['INBOX', 'Label_5'] }),
  ])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async () => ({ raw: 'RAW64' }),
    insertMessage: async (_raw, labels) => (log.push(`ins:${labels.join(',')}`), { id: 'new' }),
    createLabel: async () => (log.push('mk'), { id: 'Label_TGT' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log.filter((l) => l === 'mk')).toHaveLength(1) // created once, reused for the second message
  expect(log.filter((l) => l.startsWith('ins:'))).toEqual([
    'ins:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT',
    'ins:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT',
  ])
})

test('processTransfers does NOT carry other user labels on the label-copy path (concrete target label id)', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'personal@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'work@x.com', Buffer.from('rt')).id
  enqueueTransfers(db, [
    { sourceAccountId: a, targetAccountId: b, messageId: 'm1', threadSubject: 'Hello', targetLabelId: 'Label_dragged', unread: false },
  ])
  replaceLabels(db, a, [{ id: 'Label_5', name: 'Work', type: 'user', color: { backgroundColor: '#4a86e8', textColor: '#ffffff' } }])
  upsertMessages(db, a, [seedMessage(a, { labelIds: ['INBOX', 'Label_5'] })])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async () => ({ raw: 'RAW64' }),
    insertMessage: async (_raw, labels) => (log.push(`ins:${labels.join(',')}`), { id: 'new' }),
    createLabel: async () => (log.push('mk'), { id: 'Label_TGT' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`ins:Label_dragged,CATEGORY_PERSONAL`]) // only the dragged label, no create, no carry
})

test('processTransfers does not carry star/importance system markers when moving mail', async () => {
  const db = openDb(':memory:')
  const { a, b } = seed(db)
  upsertMessages(db, a, [seedMessage(a, { labelIds: ['INBOX', 'STARRED', 'IMPORTANT'] })])
  const log: string[] = []
  const clientFor = (id: number): TransferClient => ({
    getMessageRaw: async () => ({ raw: 'RAW64' }),
    insertMessage: async (_raw, labels) => (log.push(`ins:${labels.join(',')}`), { id: 'new' }),
    createLabel: async () => (log.push('mk'), { id: 'x' }),
  })
  await processTransfers(db, clientFor, () => {}, 1000)
  expect(log).toEqual([`ins:INBOX,UNREAD,CATEGORY_PERSONAL`])
})

test('claimNextTransfer respects next_attempt_at', () => {
  const db = openDb(':memory:')
  seed(db)
  db.prepare(`UPDATE transfers SET next_attempt_at = 5000`).run()
  expect(claimNextTransfer(db, 1000)).toBeNull()
  expect(claimNextTransfer(db, 6000)).not.toBeNull()
})
