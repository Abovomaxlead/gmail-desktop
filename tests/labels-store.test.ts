// Tests: Labels store — replaces, updates, removes labels and calculates per-label counts.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { upsertThread, listThreadsByLabel } from '../src/main/store/threads'
import { listLabelRows, replaceLabels } from '../src/main/store/labels'

test('replaceLabels upserts, updates, and removes labels', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  replaceLabels(db, a, [
    { id: 'Label_1', name: 'Clients', type: 'user', color: { backgroundColor: '#fb4c2f', textColor: '#ffffff' } },
    { id: 'Label_2', name: 'Old', type: 'user' },
  ])
  replaceLabels(db, a, [{ id: 'Label_1', name: 'Clients/Acme', type: 'user' }])
  const rows = listLabelRows(db, a)
  expect(rows.map((l) => l.id)).toEqual(['Label_1'])
  expect(rows[0].name).toBe('Clients/Acme')
  expect(rows[0].color).toBeNull()
})

test('label counts are total threads with that label, not in trash — and per-label thread listing', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  replaceLabels(db, a, [{ id: 'Label_1', name: 'Clients', type: 'user' }])
  upsertThread(db, a, { id: 't1', snippet: '', subject: 's', participants: '', lastMessageAt: 1, unread: true, labelIds: ['INBOX', 'Label_1'] })
  upsertThread(db, a, { id: 't2', snippet: '', subject: 's', participants: '', lastMessageAt: 2, unread: false, labelIds: ['Label_1'] })
  upsertThread(db, a, { id: 't3', snippet: '', subject: 's', participants: '', lastMessageAt: 3, unread: false, labelIds: ['TRASH', 'Label_1'] })
  upsertThread(db, a, { id: 't4', snippet: '', subject: 's', participants: '', lastMessageAt: 4, unread: false, labelIds: ['TRASH'] })
  // count is a *total* (t1 unread + t2 read both count), and trashed t3 is excluded.
  expect(listLabelRows(db, a).find((l) => l.id === 'Label_1')?.count).toBe(2)
  expect(listThreadsByLabel(db, a, 'Label_1').map((t) => t.id).sort()).toEqual(['t1', 't2', 't3'])
  expect(listThreadsByLabel(db, a, 'ALL').map((t) => t.id).sort()).toEqual(['t1', 't2']) // TRASH excluded
  expect(listThreadsByLabel(db, a, 'TRASH').map((t) => t.id).sort()).toEqual(['t3', 't4'])
})
