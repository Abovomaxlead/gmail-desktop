// Tests: Transfer deduplication — filtering already-copied messages.

import { describe, it, expect, beforeEach } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { enqueueTransfers, markTransferDone, forgetTransfersForLabel, planLabelTargets } from '../src/main/store/transfers'

function seedAccounts(db: DB): void {
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'a@x.com'), (2, 'b@x.com')`).run()
}

describe('planLabelTargets', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
    // Target label Y (the one being dragged) and label X (a prior copy target).
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'Y', 'Y', 'user'), (2, 'X', 'X', 'user')`).run()
  })

  it('imports messages the target account has never seen', () => {
    const plan = planLabelTargets(db, 1, 2, ['m1', 'm2'], 'Y')
    expect(plan.toImport).toEqual(['m1', 'm2'])
    expect(plan.toApply).toEqual([])
  })

  it('applies the label (no import) to a message already copied under another label', () => {
    // m1 was copied earlier under label X, with its target-side id recorded.
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'X', unread: false, targetMessageId: 'tgt-m1' }])
    markTransferDone(db, (db.prepare(`SELECT id FROM transfers WHERE message_id='m1'`).get() as { id: number }).id, 'tgt-m1')

    const plan = planLabelTargets(db, 1, 2, ['m1', 'm2'], 'Y')
    expect(plan.toImport).toEqual(['m2'])
    expect(plan.toApply).toEqual([{ messageId: 'm1', targetMessageId: 'tgt-m1' }])
  })

  it('reports a null targetMessageId for old copies that never recorded one', () => {
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'X', unread: false }])
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m1'`).run()
    const plan = planLabelTargets(db, 1, 2, ['m1'], 'Y')
    expect(plan.toApply).toEqual([{ messageId: 'm1', targetMessageId: null }])
    expect(plan.toImport).toEqual([])
  })

  it('skips a message already under the dragged label', () => {
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'Y', unread: false, targetMessageId: 'tgt-m1' }])
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m1'`).run()
    const plan = planLabelTargets(db, 1, 2, ['m1'], 'Y')
    expect(plan.toImport).toEqual([])
    expect(plan.toApply).toEqual([])
  })

  it('imports again when the only prior copy row failed (never landed)', () => {
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'Y', unread: false }])
    db.prepare(`UPDATE transfers SET state='failed' WHERE message_id='m1'`).run()
    const plan = planLabelTargets(db, 1, 2, ['m1'], 'Y')
    expect(plan.toImport).toEqual(['m1'])
    expect(plan.toApply).toEqual([])
  })

  it('imports again when the only prior copy landed under a since-deleted label', () => {
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'GONE', unread: false, targetMessageId: 'tgt-m1' }])
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m1'`).run()
    // Label 'GONE' does not exist in the target account -> the copy is gone.
    const plan = planLabelTargets(db, 1, 2, ['m1'], 'Y')
    expect(plan.toImport).toEqual(['m1'])
    expect(plan.toApply).toEqual([])
  })
})

describe('forgetTransfersForLabel', () => {
  let db: DB
  beforeEach(() => {
    db = openDb(':memory:')
    seedAccounts(db)
  })

  it('deletes only rows for the given target account + label, across all states, and re-enables copying', () => {
    // Both copied-under labels exist in the target account (a live copy has a live label).
    db.prepare(`INSERT INTO labels (account_id, id, name, type) VALUES (2, 'L', 'Lbl', 'user'), (2, 'OTHER', 'Other', 'user')`).run()
    // Four messages copied into account 2 under label 'L', one in each non-terminal
    // and terminal state, to prove the reset ignores state entirely.
    enqueueTransfers(db, [
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm1', threadSubject: 's', targetLabelId: 'L', unread: false },
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm2', threadSubject: 's', targetLabelId: 'L', unread: false },
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm5', threadSubject: 's', targetLabelId: 'L', unread: false },
      { sourceAccountId: 1, targetAccountId: 2, messageId: 'm6', threadSubject: 's', targetLabelId: 'L', unread: false },
    ])
    db.prepare(`UPDATE transfers SET state='done' WHERE message_id='m1'`).run()
    // m2 stays 'pending'
    db.prepare(`UPDATE transfers SET state='copying' WHERE message_id='m5'`).run()
    db.prepare(`UPDATE transfers SET state='failed' WHERE message_id='m6'`).run()
    // A different label in the same target account — must survive
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 2, messageId: 'm3', threadSubject: 's', targetLabelId: 'OTHER', unread: false }])
    // Same label id but a different target account — must survive
    db.prepare(`INSERT INTO accounts (id, email) VALUES (3, 'c@x.com')`).run()
    enqueueTransfers(db, [{ sourceAccountId: 1, targetAccountId: 3, messageId: 'm4', threadSubject: 's', targetLabelId: 'L', unread: false }])

    const deleted = forgetTransfersForLabel(db, 2, 'L')
    expect(deleted).toBe(4)

    // The other label + other account rows are untouched
    const remaining = db.prepare(`SELECT message_id FROM transfers ORDER BY message_id`).all() as { message_id: string }[]
    expect(remaining.map((r) => r.message_id)).toEqual(['m3', 'm4'])

    // m1/m2 are importable again under 'L'; m3 (still under OTHER) is not re-imported
    const plan = planLabelTargets(db, 1, 2, ['m1', 'm2', 'm3'], 'L')
    expect(plan.toImport.sort()).toEqual(['m1', 'm2'])
  })

  it('returns 0 when the label was never a copy target', () => {
    expect(forgetTransfersForLabel(db, 2, 'NOPE')).toBe(0)
  })
})
