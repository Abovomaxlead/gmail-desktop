// Tests: Label sync — skips replace and notify when client returns empty label list.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { replaceLabels, listLabelRows } from '../src/main/store/labels'
import { syncLabels } from '../src/main/sync/labels'

test('syncLabels skips replace and notify when the client returns an empty list', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  replaceLabels(db, a, [{ id: 'Label_1', name: 'Clients', type: 'user' }])

  let notified = false
  await syncLabels(db, a, { listLabels: async () => [] }, () => {
    notified = true
  })

  expect(listLabelRows(db, a).map((l) => l.id)).toEqual(['Label_1'])
  expect(notified).toBe(false)
})
