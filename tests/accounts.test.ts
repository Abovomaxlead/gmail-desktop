// Tests: Account store operations — upsert, get, remove, reorder, and connection state management.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import {
  getAccountByEmail,
  getRefreshTokenEnc,
  listAccounts,
  removeAccount,
  reorderAccounts,
  setBadgeEnabled,
  setColor,
  setConnectionState,
  setNotifySound,
  upsertAccount,
} from '../src/main/store/accounts'

test('upsertAccount inserts and returns the row', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  expect(a.email).toBe('a@example.com')
  expect(a.connectionState).toBe('connected')
  expect(listAccounts(db)).toHaveLength(1)
  expect(getRefreshTokenEnc(db, a.id)?.toString()).toBe('tok-1')
})

test('upsertAccount on existing email replaces the token and reconnects', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  setConnectionState(db, a.id, 'reconnect_needed')
  const again = upsertAccount(db, 'a@example.com', Buffer.from('tok-2'))
  expect(again.id).toBe(a.id)
  expect(again.connectionState).toBe('connected')
  expect(getRefreshTokenEnc(db, a.id)?.toString()).toBe('tok-2')
  expect(listAccounts(db)).toHaveLength(1)
})

test('getAccountByEmail returns null for unknown email', () => {
  const db = openDb(':memory:')
  expect(getAccountByEmail(db, 'nobody@example.com')).toBeNull()
})

test('a freshly inserted account defaults to color=null, badgeEnabled=true', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  expect(a.color).toBeNull()
  expect(a.badgeEnabled).toBe(true)
})

test('setColor round-trips a color and can clear it back to null', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  setColor(db, a.id, '#0b57d0')
  expect(getAccountByEmail(db, 'a@example.com')?.color).toBe('#0b57d0')
  setColor(db, a.id, null)
  expect(getAccountByEmail(db, 'a@example.com')?.color).toBeNull()
})

test('setBadgeEnabled round-trips both directions', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  setBadgeEnabled(db, a.id, false)
  expect(getAccountByEmail(db, 'a@example.com')?.badgeEnabled).toBe(false)
  setBadgeEnabled(db, a.id, true)
  expect(getAccountByEmail(db, 'a@example.com')?.badgeEnabled).toBe(true)
})

test('removeAccount deletes the account row and cascades to its threads/messages', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('tok-1'))
  db.prepare(`INSERT INTO threads (account_id, id) VALUES (?, 't1')`).run(a.id)
  db.prepare(`INSERT INTO messages (account_id, id, thread_id) VALUES (?, 'm1', 't1')`).run(a.id)
  removeAccount(db, a.id)
  expect(listAccounts(db)).toHaveLength(0)
  expect(db.prepare(`SELECT * FROM threads WHERE account_id = ?`).all(a.id)).toHaveLength(0)
  expect(db.prepare(`SELECT * FROM messages WHERE account_id = ?`).all(a.id)).toHaveLength(0)
})

test('listAccounts defaults to id order; reorderAccounts sets a persisted custom order', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('t'))
  const b = upsertAccount(db, 'b@example.com', Buffer.from('t'))
  const c = upsertAccount(db, 'c@example.com', Buffer.from('t'))
  // default: insertion (id) order
  expect(listAccounts(db).map((x) => x.email)).toEqual(['a@example.com', 'b@example.com', 'c@example.com'])

  // reorder to c, a, b
  reorderAccounts(db, [c.id, a.id, b.id])
  expect(listAccounts(db).map((x) => x.id)).toEqual([c.id, a.id, b.id])

  // persists across a fresh listAccounts (and the order is stable)
  expect(listAccounts(db).map((x) => x.id)).toEqual([c.id, a.id, b.id])

  // a later partial reorder re-numbers by the given sequence
  reorderAccounts(db, [b.id, c.id, a.id])
  expect(listAccounts(db).map((x) => x.id)).toEqual([b.id, c.id, a.id])
})

test('a freshly inserted account defaults to notifySound=chime', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('t'))
  expect(a.notifySound).toBe('chime')
})

test('setNotifySound persists the chosen sound', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('t'))
  setNotifySound(db, a.id, 'pop')
  expect(getAccountByEmail(db, 'a@example.com')?.notifySound).toBe('pop')
  setNotifySound(db, a.id, 'none')
  expect(getAccountByEmail(db, 'a@example.com')?.notifySound).toBe('none')
})
