// Tests: compose template store — CRUD over the compose_templates table.

import { expect, test } from 'vitest'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { openDb, ensureAdditiveTables } from '../src/main/store/db'
import {
  createTemplate,
  deleteTemplate,
  listTemplates,
  renameTemplate,
} from '../src/main/store/compose_templates'

test('createTemplate returns the stored row', () => {
  const db = openDb(':memory:')
  const row = createTemplate(db, 'Offerte', '<p>Beste</p>')
  expect(row.id).toBeGreaterThan(0)
  expect(row.name).toBe('Offerte')
  expect(row.html).toBe('<p>Beste</p>')
  expect(row.createdAt).toBeGreaterThan(0)
})

test('listTemplates returns newest first', () => {
  const db = openDb(':memory:')
  const a = createTemplate(db, 'A', '<p>a</p>')
  const b = createTemplate(db, 'B', '<p>b</p>')
  expect(listTemplates(db).map((r) => r.id)).toEqual([b.id, a.id])
})

test('listTemplates is empty on a fresh database', () => {
  expect(listTemplates(openDb(':memory:'))).toEqual([])
})

test('renameTemplate changes only the name', () => {
  const db = openDb(':memory:')
  const row = createTemplate(db, 'Oud', '<p>x</p>')
  renameTemplate(db, row.id, 'Nieuw')
  const [stored] = listTemplates(db)
  expect(stored.name).toBe('Nieuw')
  expect(stored.html).toBe('<p>x</p>')
})

test('deleteTemplate removes the row', () => {
  const db = openDb(':memory:')
  const row = createTemplate(db, 'Weg', '<p>x</p>')
  deleteTemplate(db, row.id)
  expect(listTemplates(db)).toEqual([])
})

test('reopening a database file carried from a sibling branch recreates the table', () => {
  const dir = mkdtempSync(join(tmpdir(), 'gmail-native-drift-'))
  const file = join(dir, 'mail.db')
  try {
    const first = openDb(file)
    // Simulate a database created on worktree-ai-assistant-spec, where
    // migration index 11 created ai_chats instead and left user_version at 12.
    first.exec('DROP TABLE compose_templates')
    first.exec('CREATE TABLE ai_chats (id INTEGER PRIMARY KEY)')
    first.pragma('user_version = 12')
    first.close()

    // Reopening is the path a real user hits — openDb must re-assert the table
    // itself, without the test calling ensureAdditiveTables for it.
    const second = openDb(file)
    expect(() => listTemplates(second)).not.toThrow()
    expect(listTemplates(second)).toEqual([])
    second.close()
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('ensureAdditiveTables is idempotent', () => {
  const db = openDb(':memory:')
  createTemplate(db, 'Behouden', '<p>x</p>')
  ensureAdditiveTables(db)
  ensureAdditiveTables(db)
  // Re-asserting must not drop or clear an existing table.
  expect(listTemplates(db).map((r) => r.name)).toEqual(['Behouden'])
})
