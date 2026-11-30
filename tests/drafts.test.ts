// Tests: Draft management — creates/updates drafts locally and refreshes from remote.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { listDraftRows, upsertDraftRow } from '../src/main/store/drafts'
import { discardDraft, refreshDrafts, saveDraft } from '../src/main/sync/drafts'
import type { ComposePayload } from '../src/shared/types'

const payload = (): ComposePayload => ({
  from: 'me@x.com', to: ['bob@y.com'], cc: [], bcc: [], subject: 'Draft hi', text: 'hello', html: '<p>hello</p>', attachments: [],
})

test('saveDraft creates then updates, storing the mapping locally', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const calls: string[] = []
  const client = {
    createDraft: async () => (calls.push('create'), { id: 'd1' }),
    updateDraft: async (id: string) => (calls.push(`update:${id}`), { id }),
  }
  const id1 = await saveDraft(db, accountId, null, payload(), client, () => {})
  const id2 = await saveDraft(db, accountId, id1, payload(), client, () => {})
  expect([id1, id2]).toEqual(['d1', 'd1'])
  expect(calls).toEqual(['create', 'update:d1'])
  expect(listDraftRows(db, accountId)).toHaveLength(1)
})

test('refreshDrafts replaces local rows from the remote list', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const client = {
    listDrafts: async () => [{ id: 'd9', message: { id: 'm9', threadId: 't9' } }],
    getDraft: async () => ({
      id: 'd9',
      message: {
        id: 'm9', threadId: 't9', internalDate: '1234',
        payload: {
          mimeType: 'text/plain',
          headers: [
            { name: 'To', value: 'ann@y.com' }, { name: 'Subject', value: 'Phone draft' },
          ],
          body: { data: Buffer.from('typed on my phone').toString('base64url') },
        },
      },
    }),
  }
  await refreshDrafts(db, accountId, client, () => {})
  const rows = listDraftRows(db, accountId)
  expect(rows).toHaveLength(1)
  expect(rows[0].draftId).toBe('d9')
  expect(rows[0].payload.subject).toBe('Phone draft')
  expect(rows[0].payload.to).toEqual(['ann@y.com'])
  expect(rows[0].payload.text).toBe('typed on my phone')
})

test('refreshDrafts preserves a locally-autosaved draft newer than the remote snapshot', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const future = Date.now() + 24 * 60 * 60 * 1000
  upsertDraftRow(db, accountId, {
    draftId: 'local-only',
    payload: { ...payload(), draftId: 'local-only' },
    updatedAt: future,
  })

  const client = {
    listDrafts: async () => [{ id: 'd9', message: { id: 'm9', threadId: 't9' } }],
    getDraft: async () => ({
      id: 'd9',
      message: {
        id: 'm9', threadId: 't9', internalDate: '1234',
        payload: {
          mimeType: 'text/plain',
          headers: [
            { name: 'To', value: 'ann@y.com' }, { name: 'Subject', value: 'Phone draft' },
          ],
          body: { data: Buffer.from('typed on my phone').toString('base64url') },
        },
      },
    }),
  }
  await refreshDrafts(db, accountId, client, () => {})
  const rows = listDraftRows(db, accountId)
  expect(rows.map((r) => r.draftId).sort()).toEqual(['d9', 'local-only'])
  const local = rows.find((r) => r.draftId === 'local-only')
  expect(local?.updatedAt).toBe(future)
})

test('refreshDrafts preserves labelIds chosen in the composer', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  // The composer autosaved this draft with three labels picked from its
  // labels submenu. Gmail's stored draft MIME cannot carry them, so the
  // rebuild below has no way to re-derive them — they must be carried
  // forward from the local row instead of being overwritten away.
  upsertDraftRow(db, accountId, {
    draftId: 'd9',
    payload: { ...payload(), draftId: 'd9', labelIds: ['Label_1', 'Label_2', 'Label_3'] },
    updatedAt: Date.now() - 60_000,
  })

  const client = {
    listDrafts: async () => [{ id: 'd9', message: { id: 'm9', threadId: 't9' } }],
    getDraft: async () => ({
      id: 'd9',
      message: {
        id: 'm9', threadId: 't9', internalDate: '1234',
        payload: {
          mimeType: 'text/plain',
          headers: [
            { name: 'To', value: 'ann@y.com' }, { name: 'Subject', value: 'Phone draft' },
          ],
          body: { data: Buffer.from('typed on my phone').toString('base64url') },
        },
      },
    }),
  }
  await refreshDrafts(db, accountId, client, () => {})
  const [row] = listDraftRows(db, accountId)
  expect(row.payload.labelIds).toEqual(['Label_1', 'Label_2', 'Label_3'])
  // The rest of the payload still comes from the freshly-fetched remote draft.
  expect(row.payload.subject).toBe('Phone draft')
})

test('refreshDrafts leaves labelIds unset for a draft that never had any', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const client = {
    listDrafts: async () => [{ id: 'd9', message: { id: 'm9', threadId: 't9' } }],
    getDraft: async () => ({
      id: 'd9',
      message: {
        id: 'm9', threadId: 't9', internalDate: '1234',
        payload: { mimeType: 'text/plain', headers: [{ name: 'Subject', value: 'S' }], body: { data: '' } },
      },
    }),
  }
  await refreshDrafts(db, accountId, client, () => {})
  const [row] = listDraftRows(db, accountId)
  expect(row.payload.labelIds).toBeUndefined()
})

// --- discarding ------------------------------------------------------------
// Gmail's drafts.delete is permanent: a discarded draft does not land in Trash.

test('discardDraft deletes remotely and locally, and reports the change', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  upsertDraftRow(db, accountId, { draftId: 'd1', payload: payload(), updatedAt: 1 })
  const deleted: string[] = []
  let notified = 0
  await discardDraft(db, accountId, 'd1', { deleteDraft: async (id) => void deleted.push(id) }, () => notified++)
  expect(deleted).toEqual(['d1'])
  expect(listDraftRows(db, accountId)).toHaveLength(0)
  expect(notified).toBe(1)
})

test('a draft already gone from Gmail is still removed locally', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  upsertDraftRow(db, accountId, { draftId: 'd1', payload: payload(), updatedAt: 1 })
  // Deleting the same draft twice, or from two devices, 404s the second time.
  // Leaving the row behind would show a draft that reappears on every refresh.
  await discardDraft(db, accountId, 'd1', { deleteDraft: async () => { throw new Error('404') } }, () => {})
  expect(listDraftRows(db, accountId)).toHaveLength(0)
})

test('discarding one draft leaves the others alone', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'me@x.com', Buffer.from('rt')).id
  const other = upsertAccount(db, 'other@x.com', Buffer.from('rt')).id
  upsertDraftRow(db, accountId, { draftId: 'd1', payload: payload(), updatedAt: 1 })
  upsertDraftRow(db, accountId, { draftId: 'd2', payload: payload(), updatedAt: 2 })
  upsertDraftRow(db, other, { draftId: 'd1', payload: payload(), updatedAt: 3 })
  await discardDraft(db, accountId, 'd1', { deleteDraft: async () => {} }, () => {})
  expect(listDraftRows(db, accountId).map((r) => r.draftId)).toEqual(['d2'])
  // Same draft id under another account must survive — the delete is scoped.
  expect(listDraftRows(db, other).map((r) => r.draftId)).toEqual(['d1'])
})
