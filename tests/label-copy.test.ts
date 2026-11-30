// Tests: Cross-account label copy — enumerates messages and creates/updates labels in target account.

import { describe, it, expect, beforeEach } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { enqueueTransfers } from '../src/main/store/transfers'
import { enumerateLabelMessageIds, planLabelCopy, previewLabelCopy, resolveTargetLabelId } from '../src/main/sync/label-copy'

function seedAccounts(db: DB): void {
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'a@x.com'), (2, 'b@x.com')`).run()
}

function fakeClient(pages: { messages: { id: string; threadId: string }[]; nextPageToken?: string }[]) {
  let call = 0
  const created: { name: string; color?: { backgroundColor: string; textColor: string } }[] = []
  return {
    created,
    listMessageStubs: async () => pages[call++] ?? { messages: [] },
    createLabel: async (body: { name: string; color?: { backgroundColor: string; textColor: string } }) => {
      created.push(body)
      return { id: 'NEW_LABEL_ID' }
    },
  }
}

describe('enumerateLabelMessageIds', () => {
  it('follows nextPageToken across pages', async () => {
    const client = fakeClient([
      { messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't1' }], nextPageToken: 'P2' },
      { messages: [{ id: 'm3', threadId: 't2' }] },
    ])
    expect(await enumerateLabelMessageIds(client, 'L')).toEqual(['m1', 'm2', 'm3'])
  })
})

describe('previewLabelCopy', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })
  it('counts import, apply-label, and skipped against the target account', async () => {
    // Dragged source label 'SRC' is named 'Werk'; the target already has a 'Werk'
    // label (Y) with m1 under it, plus m2 copied earlier under another label (X).
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (1, 'SRC', 'Werk', 'user')`).run()
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'Y', 'Werk', 'user'), (2, 'X', 'Other', 'user')`).run()
    enqueueTransfers(db, [
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'Y', unread: false },
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm2', threadSubject: 's', targetLabelId: 'X', unread: false },
    ])
    db.prepare(`UPDATE transfers SET state='done'`).run()
    const client = fakeClient([{ messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't2' }, { id: 'm3', threadId: 't3' }] }])
    // m3 is new -> import; m2 sits under another label -> apply Werk; m1 already under Werk -> skip.
    expect(await previewLabelCopy(db, client, 1, 2, 'SRC')).toEqual({ total: 3, toImport: 1, toApply: 1, skipped: 1 })
  })
})

describe('planLabelCopy partitions a label drag', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
    // The dragged source label 'SRC' is named 'Werk'.
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (1, 'SRC', 'Werk', 'user')`).run()
  })

  it('imports a newly-added mail under the label and skips ones already there', async () => {
    // 'Werk' (Y) exists in the target with m1, m2, m3 already under it.
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'Y', 'Werk', 'user')`).run()
    enqueueTransfers(db, ['m1', 'm2', 'm3'].map((messageId) => ({
      sourceAccountId: 1, targetAccountId: 2, messageId, threadSubject: 'Werk', targetLabelId: 'Y', unread: false,
    })))
    db.prepare(`UPDATE transfers SET state='done'`).run()

    const client = fakeClient([{ messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't2' }, { id: 'm3', threadId: 't3' }, { id: 'm4', threadId: 't4' }] }])
    const plan = await planLabelCopy(db, client, 1, 2, 'SRC')
    expect(plan.total).toBe(4)
    expect(plan.toImport).toEqual(['m4'])
    expect(plan.toApply).toEqual([])
    expect(plan.alreadyPresent).toBe(3)
    expect(plan.targetLabelId).toBe('Y')
  })

  it('adds the dragged label to a mail already in the mailbox under another label (no import)', async () => {
    // m1 was copied earlier under 'Other' (X) with its target id recorded; the
    // 'Werk' (Y) label also already exists in the target.
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'Y', 'Werk', 'user'), (2, 'X', 'Other', 'user')`).run()
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'X', unread: false, targetMessageId: 'tgt-m1' }])
    db.prepare(`UPDATE transfers SET state='done'`).run()

    const client = fakeClient([{ messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't2' }] }])
    const plan = await planLabelCopy(db, client, 1, 2, 'SRC')
    expect(plan.toApply).toEqual([{ messageId: 'm1', targetMessageId: 'tgt-m1' }])
    expect(plan.toImport).toEqual(['m2'])
    expect(plan.targetLabelId).toBe('Y')
  })

  it('re-labels an existing copy when the target label was renamed (name no longer matches)', async () => {
    // First copy landed under a label since renamed away from 'Werk'.
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'L1', 'Werk-archief', 'user')`).run()
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'L1', unread: false, targetMessageId: 'tgt-m1' }])
    db.prepare(`UPDATE transfers SET state='done'`).run()

    const client = fakeClient([{ messages: [{ id: 'm1', threadId: 't1' }, { id: 'm2', threadId: 't2' }] }])
    const plan = await planLabelCopy(db, client, 1, 2, 'SRC')
    expect(plan.targetLabelId).toBeNull() // no live target label named 'Werk'
    expect(plan.toApply).toEqual([{ messageId: 'm1', targetMessageId: 'tgt-m1' }])
    expect(plan.toImport).toEqual(['m2'])
  })
})

describe('resolveTargetLabelId', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })
  it('reuses an existing same-named user label', async () => {
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'Label_9', 'Klanten', 'user')`).run()
    const client = fakeClient([])
    const id = await resolveTargetLabelId(db, client, 2, 'Klanten')
    expect(id).toBe('Label_9')
    expect(client.created).toEqual([])
  })
  it('creates the label when absent', async () => {
    const client = fakeClient([])
    const id = await resolveTargetLabelId(db, client, 2, 'Klanten')
    expect(id).toBe('NEW_LABEL_ID')
    expect(client.created).toEqual([{ name: 'Klanten' }])
  })
  it('creates the label with the given color', async () => {
    const client = fakeClient([])
    const id = await resolveTargetLabelId(db, client, 2, 'Klanten', { backgroundColor: '#4a86e8', textColor: '#ffffff' })
    expect(id).toBe('NEW_LABEL_ID')
    expect(client.created).toEqual([{ name: 'Klanten', color: { backgroundColor: '#4a86e8', textColor: '#ffffff' } }])
  })
  it('leaves an existing label\'s color untouched even when a color is passed', async () => {
    db.prepare(`INSERT INTO labels (account_id, id, name, type, color) VALUES (2, 'Label_9', 'Klanten', 'user', '#fb4c2f')`).run()
    const client = fakeClient([])
    const id = await resolveTargetLabelId(db, client, 2, 'Klanten', { backgroundColor: '#4a86e8', textColor: '#ffffff' })
    expect(id).toBe('Label_9')
    expect(client.created).toEqual([])
  })
})
