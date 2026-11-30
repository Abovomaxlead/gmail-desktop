// Tests: Database initialization — creates all tables, runs idempotent migrations, enforces foreign keys.

import { expect, test } from 'vitest'
import { ensureAdditiveColumns, migrate, openDb } from '../src/main/store/db'

test('openDb creates all tables', () => {
  const db = openDb(':memory:')
  const names = (
    db.prepare(`SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name`).all() as { name: string }[]
  ).map((r) => r.name)
  for (const t of ['accounts', 'labels', 'threads', 'messages', 'outbox', 'sync_state', 'image_allowances', 'compose_templates']) {
    expect(names).toContain(t)
  }
})

test('migrate is idempotent', () => {
  const db = openDb(':memory:')
  migrate(db) // second run must not throw or re-run migrations
  expect(db.pragma('user_version', { simple: true })).toBe(13)
})

test('ensureAdditiveColumns re-adds transfers columns when user_version drift skipped the migration', () => {
  const db = openDb(':memory:')
  // Simulate a DB carried over from another branch: version pushed past this
  // branch's migration count, and the additive columns never actually added.
  db.exec(`ALTER TABLE transfers DROP COLUMN kind`)
  db.exec(`ALTER TABLE transfers DROP COLUMN target_message_id`)
  db.pragma('user_version = 99')
  migrate(db) // no-op: version is ahead
  ensureAdditiveColumns(db)
  const cols = (db.pragma(`table_info(transfers)`) as { name: string }[]).map((c) => c.name)
  expect(cols).toContain('kind')
  expect(cols).toContain('target_message_id')
  // Idempotent: a second call is a no-op and must not throw.
  expect(() => ensureAdditiveColumns(db)).not.toThrow()
})

test('migrate does not crash when an additive-column migration re-runs against an already-present column', () => {
  const db = openDb(':memory:') // fully migrated: transfers.kind/target_message_id exist
  // Reproduce the real-world drift: an earlier build's ensureAdditiveColumns added
  // transfers.kind/target_message_id while the DB sat at v10, then the dedicated
  // migration (index 10) was appended. Re-running migrate must treat the ALTER as
  // already-applied, not choke on the column it would add already existing.
  db.pragma('user_version = 10')
  expect(() => migrate(db)).not.toThrow()
  expect(db.pragma('user_version', { simple: true })).toBe(13)
})

test('migration 4 creates the settings table', () => {
  const db = openDb(':memory:')
  const names = (
    db.prepare(`SELECT name FROM sqlite_master WHERE type = 'table'`).all() as { name: string }[]
  ).map((r) => r.name)
  expect(names).toContain('settings')
  expect(() => db.prepare(`SELECT key, value FROM settings`).all()).not.toThrow()
})

test('foreign keys are enforced', () => {
  const db = openDb(':memory:')
  expect(() =>
    db.prepare(`INSERT INTO threads (account_id, id) VALUES (999, 't1')`).run(),
  ).toThrow(/FOREIGN KEY/)
})

test('migration 2 creates v2 tables and columns', () => {
  const db = openDb(':memory:')
  const tables = db.prepare(`SELECT name FROM sqlite_master WHERE type IN ('table','trigger')`).all() as { name: string }[]
  const names = tables.map((t) => t.name)
  for (const t of ['snoozes', 'drafts', 'transfers', 'messages_fts', 'messages_fts_ai', 'messages_fts_ad', 'messages_fts_au']) {
    expect(names).toContain(t)
  }
  expect(() => db.prepare(`SELECT backfill_cursor, backfill_done FROM sync_state`).all()).not.toThrow()
  expect(() => db.prepare(`SELECT color FROM labels`).all()).not.toThrow()
  expect(() => db.prepare(`SELECT notifications_muted FROM accounts`).all()).not.toThrow()
})

test('migration 3 adds messages.label_ids', () => {
  const db = openDb(':memory:')
  expect(() => db.prepare(`SELECT label_ids FROM messages`).all()).not.toThrow()
})

test('migration 5 adds accounts.color and accounts.badge_enabled', () => {
  const db = openDb(':memory:')
  expect(() => db.prepare(`SELECT color, badge_enabled FROM accounts`).all()).not.toThrow()
  db.prepare(`INSERT INTO accounts (email) VALUES ('a@example.com')`).run()
  const row = db.prepare(`SELECT color, badge_enabled FROM accounts WHERE email = 'a@example.com'`).get() as {
    color: string | null
    badge_enabled: number
  }
  expect(row.color).toBeNull()
  expect(row.badge_enabled).toBe(1)
})

test('migration 6 adds nullable messages.header_date', () => {
  const db = openDb(':memory:')
  expect(() => db.prepare(`SELECT header_date FROM messages`).all()).not.toThrow()
  db.prepare(`INSERT INTO accounts (email) VALUES ('a@example.com')`).run()
  db.prepare(`INSERT INTO messages (account_id, id, thread_id) VALUES (1, 'm1', 't1')`).run()
  const row = db.prepare(`SELECT header_date FROM messages WHERE id = 'm1'`).get() as { header_date: number | null }
  expect(row.header_date).toBeNull()
})

test('fts index follows message insert, update, delete', () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (email) VALUES ('a@example.com')`).run()
  db.prepare(
    `INSERT INTO messages (account_id, id, thread_id, from_addr, subject, body_text) VALUES (1, 'm1', 't1', 'Bob <bob@x.com>', 'Quarterly numbers', 'the spreadsheet is attached')`,
  ).run()
  const hit = () => db.prepare(`SELECT rowid FROM messages_fts WHERE messages_fts MATCH 'spreadsheet'`).all()
  expect(hit()).toHaveLength(1)
  db.prepare(`UPDATE messages SET body_text = 'totally different' WHERE id = 'm1'`).run()
  expect(hit()).toHaveLength(0)
  db.prepare(`DELETE FROM messages WHERE id = 'm1'`).run()
  expect(db.prepare(`SELECT rowid FROM messages_fts`).all()).toHaveLength(0)
})
