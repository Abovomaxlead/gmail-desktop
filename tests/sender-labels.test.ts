// Tests: the outbox sender applies compose-chosen labels after a confirmed send.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { enqueue } from '../src/main/store/outbox'
import { processOutbox } from '../src/main/sync/sender'
import type { ComposePayload } from '../src/shared/types'

function payload(over: Partial<ComposePayload> = {}): ComposePayload {
  return {
    from: 'me@example.com',
    to: ['you@example.com'],
    cc: [],
    bcc: [],
    subject: 'Hoi',
    text: 'hoi',
    html: '<p>hoi</p>',
    attachments: [],
    ...over,
  }
}

function fakeClient(over: Record<string, unknown> = {}) {
  const calls: { id: string; add: string[]; remove: string[] }[] = []
  return {
    calls,
    sendMessage: async () => ({ id: 'msg-1' }),
    deleteDraft: async () => ({}),
    modifyMessage: async (id: string, add: string[], remove: string[]) => {
      calls.push({ id, add, remove })
      return {}
    },
    ...over,
  }
}

test('applies the chosen labels to the sent message', async () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'me@example.com')`).run()
  enqueue(db, 1, payload({ labelIds: ['Label_5', 'Label_9'] }))
  const client = fakeClient()
  await processOutbox(db, 1, client, () => {})
  expect(client.calls).toEqual([{ id: 'msg-1', add: ['Label_5', 'Label_9'], remove: [] }])
})

test('does not call modify when no labels were chosen', async () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'me@example.com')`).run()
  enqueue(db, 1, payload())
  const client = fakeClient()
  await processOutbox(db, 1, client, () => {})
  expect(client.calls).toEqual([])
})

test('a failing modify does not re-queue the message', async () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'me@example.com')`).run()
  enqueue(db, 1, payload({ labelIds: ['Label_5'] }))
  const client = fakeClient({
    modifyMessage: async () => {
      throw new Error('403')
    },
  })
  await expect(processOutbox(db, 1, client, () => {})).resolves.toBeUndefined()
  // The message is already accepted by Gmail; a retry would send a duplicate.
  const remaining = db.prepare(`SELECT state FROM outbox WHERE account_id = 1`).all() as { state: string }[]
  expect(remaining.every((r) => r.state === 'sent')).toBe(true)
})
