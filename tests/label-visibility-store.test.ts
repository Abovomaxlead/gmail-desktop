// Tests: Label visibility settings — defaults and persists labelList and messageList visibility.

import { describe, it, expect, beforeEach } from 'vitest'
import Database from 'better-sqlite3'
import { migrate } from '../src/main/store/db'
import { replaceLabels, listLabelRows, setLabelVisibility } from '../src/main/store/labels'

function makeDb() {
  const db = new Database(':memory:')
  db.pragma('foreign_keys = ON')
  migrate(db)
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'a@x.nl')`).run()
  return db
}

describe('label visibility + unread count in the store', () => {
  let db: ReturnType<typeof makeDb>
  beforeEach(() => {
    db = makeDb()
  })

  it('defaults visibility to show/labelShow when Gmail omits the fields', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelShow')
    expect(row.messageListVisibility).toBe('show')
  })

  it('persists visibility coming from Gmail', () => {
    replaceLabels(db, 1, [
      { id: 'L1', name: 'Work', type: 'user', labelListVisibility: 'labelHide', messageListVisibility: 'hide' },
    ])
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelHide')
    expect(row.messageListVisibility).toBe('hide')
  })

  it('setLabelVisibility updates a single label without a resync', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    setLabelVisibility(db, 1, 'L1', 'labelShowIfUnread', 'hide')
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelShowIfUnread')
    expect(row.messageListVisibility).toBe('hide')
  })

  it('replaceLabels preserves locally-set visibility on re-sync (Gmail omits the field)', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    setLabelVisibility(db, 1, 'L1', 'labelHide', 'hide')
    // A later sync where Gmail returns no visibility must not clobber it back to defaults.
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelHide')
  })

  it('computes unreadCount from unread threads carrying the label', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    db.prepare(`INSERT INTO threads (account_id, id, unread, label_ids) VALUES (1, 't1', 1, '["L1"]')`).run()
    db.prepare(`INSERT INTO threads (account_id, id, unread, label_ids) VALUES (1, 't2', 0, '["L1"]')`).run()
    const [row] = listLabelRows(db, 1)
    expect(row.count).toBe(2)
    expect(row.unreadCount).toBe(1)
  })
})
