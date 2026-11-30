// Tests: Thread actions — archive, move, mute, mark read, star, trash, spam, and label operations.

import { expect, test } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, listThreads, upsertThread } from '../src/main/store/threads'
import {
  archiveThread,
  moveThread,
  muteThreadAction,
  reportSpamThread,
  setThreadImportant,
  setThreadLabelsAction,
  setThreadReadAction,
  setThreadStarred,
  trashThreadAction,
  untrashThreadAction,
  type ThreadActor,
  type ThreadUntrasher,
} from '../src/main/sync/actions'
import { threadFull } from './fixtures/thread-full'

function setup(): { db: DB; accountId: number; actor: ThreadActor; calls: string[] } {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  upsertThread(db, accountId, {
    id: 't1',
    snippet: 's',
    subject: 'subj',
    participants: 'p',
    lastMessageAt: 1,
    unread: true,
    labelIds: ['INBOX', 'UNREAD'],
  })
  const calls: string[] = []
  const actor: ThreadActor = {
    modifyThread: async (id, add, remove) => calls.push(`modify ${id} +${add.join()} -${remove.join()}`),
    trashThread: async (id) => calls.push(`trash ${id}`),
  }
  return { db, accountId, actor, calls }
}

test('archiveThread calls the API then removes INBOX locally', async () => {
  const { db, accountId, actor, calls } = setup()
  await archiveThread(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['modify t1 + -INBOX'])
  expect(listThreads(db, accountId)).toHaveLength(0)
  expect(getThread(db, accountId, 't1')).not.toBeNull() // row kept, just no longer in inbox
})

test('trashThreadAction calls the API then deletes local rows', async () => {
  const { db, accountId, actor, calls } = setup()
  await trashThreadAction(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['trash t1'])
  expect(getThread(db, accountId, 't1')).toBeNull()
})

test('setThreadReadAction toggles UNREAD both remotely and locally', async () => {
  const { db, accountId, actor, calls } = setup()
  await setThreadReadAction(db, accountId, 't1', true, actor, () => {})
  expect(calls).toEqual(['modify t1 + -UNREAD'])
  expect(getThread(db, accountId, 't1')!.unread).toBe(false)
  await setThreadReadAction(db, accountId, 't1', false, actor, () => {})
  expect(getThread(db, accountId, 't1')!.unread).toBe(true)
})

test('a failing API call leaves the store untouched', async () => {
  const { db, accountId } = setup()
  const failing: ThreadActor = {
    modifyThread: async () => {
      throw new Error('boom')
    },
    trashThread: async () => {
      throw new Error('boom')
    },
  }
  await expect(archiveThread(db, accountId, 't1', failing, () => {})).rejects.toThrow('boom')
  expect(listThreads(db, accountId)).toHaveLength(1)
})

test('setThreadLabelsAction is server-first and updates the store', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const calls: unknown[] = []
  const actor = {
    modifyThread: async (...a: unknown[]) => calls.push(a),
    trashThread: async () => {},
  }
  await setThreadLabelsAction(db, accountId, 't1', ['Label_1'], [], actor, () => {})
  expect(calls).toEqual([['t1', ['Label_1'], []]])
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('Label_1')
})

test('setThreadLabelsAction leaves the store untouched when the API fails', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const actor = { modifyThread: async () => { throw new Error('nope') }, trashThread: async () => {} }
  await expect(setThreadLabelsAction(db, accountId, 't1', ['Label_1'], [], actor, () => {})).rejects.toThrow()
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('Label_1')
})

test('setThreadStarred is sugar over setThreadLabelsAction with STARRED', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const calls: unknown[] = []
  const actor = {
    modifyThread: async (...a: unknown[]) => calls.push(a),
    trashThread: async () => {},
  }
  await setThreadStarred(db, accountId, 't1', true, actor, () => {})
  expect(calls).toEqual([['t1', ['STARRED'], []]])
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('STARRED')
  await setThreadStarred(db, accountId, 't1', false, actor, () => {})
  expect(calls[1]).toEqual(['t1', [], ['STARRED']])
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('STARRED')
})

test('moveThread adds the target label and removes the source view label', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  const calls: unknown[] = []
  const actor = { modifyThread: async (...a: unknown[]) => calls.push(a), trashThread: async () => {} }
  await moveThread(db, accountId, 't1', 'Label_1', 'INBOX', actor, () => {})
  expect(calls).toEqual([['t1', ['Label_1'], ['INBOX']]])
  const t = getThread(db, accountId, 't1')!
  expect(t.labelIds).toContain('Label_1')
  expect(t.labelIds).not.toContain('INBOX')
})

test('moveThread to TRASH trashes the thread', async () => {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, { id: 't1', snippet: '', subject: '', participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] })
  let trashed = 0
  const actor = { modifyThread: async () => {}, trashThread: async () => { trashed++ } }
  await moveThread(db, accountId, 't1', 'TRASH', 'INBOX', actor, () => {})
  expect(trashed).toBe(1)
  expect(getThread(db, accountId, 't1')).toBeNull()
})

// --- wave-3 shortcut actions: spam / mute / important (sugar over setThreadLabelsAction) ---

test('reportSpamThread adds SPAM and removes INBOX, server-first', async () => {
  const { db, accountId, actor, calls } = setup()
  await reportSpamThread(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['modify t1 +SPAM -INBOX'])
  const row = getThread(db, accountId, 't1')!
  expect(row.labelIds).toContain('SPAM')
  expect(row.labelIds).not.toContain('INBOX')
  expect(listThreads(db, accountId)).toHaveLength(0) // gone from the inbox list
})

test('muteThreadAction adds the hidden MUTE label and archives', async () => {
  const { db, accountId, actor, calls } = setup()
  await muteThreadAction(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['modify t1 +MUTE -INBOX'])
  const row = getThread(db, accountId, 't1')!
  expect(row.labelIds).toContain('MUTE')
  expect(row.labelIds).not.toContain('INBOX')
})

test('setThreadImportant sets an absolute IMPORTANT state, both ways', async () => {
  const { db, accountId, actor, calls } = setup()
  await setThreadImportant(db, accountId, 't1', true, actor, () => {})
  expect(calls).toEqual(['modify t1 +IMPORTANT -'])
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('IMPORTANT')
  await setThreadImportant(db, accountId, 't1', false, actor, () => {})
  expect(calls[1]).toBe('modify t1 + -IMPORTANT')
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('IMPORTANT')
})

test('a failing API call leaves spam/mute/important untouched locally', async () => {
  const { db, accountId } = setup()
  const failing: ThreadActor = {
    modifyThread: async () => {
      throw new Error('boom')
    },
    trashThread: async () => {},
  }
  await expect(reportSpamThread(db, accountId, 't1', failing, () => {})).rejects.toThrow('boom')
  await expect(muteThreadAction(db, accountId, 't1', failing, () => {})).rejects.toThrow('boom')
  await expect(setThreadImportant(db, accountId, 't1', true, failing, () => {})).rejects.toThrow('boom')
  expect(getThread(db, accountId, 't1')!.labelIds).toEqual(['INBOX', 'UNREAD'])
})

test('untrashThreadAction untrashes server-first, then re-reads the thread into the store', async () => {
  const { db, accountId, calls } = setup()
  // Trashing deletes the local rows, so undo cannot be a label patch.
  const untrasher: ThreadUntrasher = {
    modifyThread: async (id, add, remove) => calls.push(`modify ${id} +${add.join()} -${remove.join()}`),
    trashThread: async (id) => calls.push(`trash ${id}`),
    untrashThread: async (id) => calls.push(`untrash ${id}`),
    getThreadFull: async (id) => {
      calls.push(`get ${id}`)
      return threadFull
    },
  }
  await trashThreadAction(db, accountId, 't1', untrasher, () => {})
  expect(getThread(db, accountId, 't1')).toBeNull()

  await untrashThreadAction(db, accountId, threadFull.id, untrasher, () => {})
  expect(calls).toEqual(['trash t1', `untrash ${threadFull.id}`, `get ${threadFull.id}`])
  expect(getThread(db, accountId, threadFull.id)).not.toBeNull()
})
