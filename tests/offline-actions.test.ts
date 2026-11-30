/**
 * Tests for the offline action queue: classifying a failure as transport vs a
 * real rejection, applying-and-queueing when offline, and replaying the queue in
 * order once the network is back.
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { openDb, type DB } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { getThread, upsertThread } from '../src/main/store/threads'
import {
  backoffMs,
  claimDueActions,
  countPendingActions,
  enqueueAction,
  failAction,
} from '../src/main/store/action-queue'
import {
  isTransientFailure,
  processActionQueue,
  runOrQueue,
  type QueueableActor,
} from '../src/main/sync/offline-actions'

function setup(): { db: DB; accountId: number } {
  const db = openDb(':memory:')
  const accountId = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  upsertThread(db, accountId, {
    id: 't1',
    snippet: 's',
    subject: 'subj',
    participants: 'p',
    lastMessageAt: 1,
    unread: true,
    labelIds: ['INBOX', 'UNREAD'],
  })
  return { db, accountId }
}

const offline = (): never => {
  throw Object.assign(new TypeError('fetch failed'), { cause: { code: 'ENOTFOUND' } })
}

function actor(fail?: () => never): { client: QueueableActor; calls: string[] } {
  const calls: string[] = []
  const client: QueueableActor = {
    modifyThread: async (id, add, remove) => {
      calls.push(`modify ${id} +${add.join()} -${remove.join()}`)
      if (fail) fail()
    },
    trashThread: async (id) => {
      calls.push(`trash ${id}`)
      if (fail) fail()
    },
  }
  return { client, calls }
}

describe('isTransientFailure', () => {
  it('treats a fetch/DNS failure as transient', () => {
    expect(isTransientFailure(Object.assign(new TypeError('fetch failed'), { cause: { code: 'ENOTFOUND' } }))).toBe(true)
    expect(isTransientFailure(Object.assign(new Error('boom'), { code: 'ECONNREFUSED' }))).toBe(true)
    expect(isTransientFailure(new Error('getaddrinfo EAI_AGAIN gmail.googleapis.com'))).toBe(true)
  })

  it('treats 429 and 5xx as transient', () => {
    expect(isTransientFailure(Object.assign(new Error('rate limited'), { status: 429 }))).toBe(true)
    expect(isTransientFailure(Object.assign(new Error('server'), { status: 503 }))).toBe(true)
    expect(isTransientFailure(new Error('Gmail API 502 Bad Gateway'))).toBe(true)
  })

  it('treats a real rejection as permanent', () => {
    expect(isTransientFailure(Object.assign(new Error('not found'), { status: 404 }))).toBe(false)
    expect(isTransientFailure(Object.assign(new Error('forbidden'), { status: 403 }))).toBe(false)
    expect(isTransientFailure(Object.assign(new Error('bad label'), { status: 400 }))).toBe(false)
  })

  it('is false for non-errors', () => {
    expect(isTransientFailure(null)).toBe(false)
    expect(isTransientFailure('offline')).toBe(false)
  })
})

describe('runOrQueue', () => {
  let db: DB
  let accountId: number

  beforeEach(() => {
    ;({ db, accountId } = setup())
  })

  it('applies locally and queues nothing when the call succeeds', async () => {
    const { client, calls } = actor()
    const r = await runOrQueue(db, accountId, 't1', 'modify', [], ['INBOX'], client, () => {})
    expect(r.queued).toBe(false)
    expect(calls).toEqual(['modify t1 + -INBOX'])
    expect(getThread(db, accountId, 't1')?.labelIds).not.toContain('INBOX')
    expect(countPendingActions(db, accountId)).toBe(0)
  })

  it('keeps the change and queues it when offline', async () => {
    const { client } = actor(offline)
    const r = await runOrQueue(db, accountId, 't1', 'modify', ['STARRED'], [], client, () => {})
    expect(r.queued).toBe(true)
    // The user's change stays visible…
    expect(getThread(db, accountId, 't1')?.labelIds).toContain('STARRED')
    // …and is remembered for replay.
    expect(countPendingActions(db, accountId)).toBe(1)
  })

  it('queues a trash and removes the rows locally', async () => {
    const { client } = actor(offline)
    await runOrQueue(db, accountId, 't1', 'trash', [], [], client, () => {})
    expect(getThread(db, accountId, 't1')).toBeNull()
    expect(claimDueActions(db, accountId)[0].kind).toBe('trash')
  })

  it('rethrows a real rejection instead of queueing it', async () => {
    const reject = (): never => {
      throw Object.assign(new Error('no such label'), { status: 400 })
    }
    const { client } = actor(reject)
    await expect(runOrQueue(db, accountId, 't1', 'modify', ['Nope'], [], client, () => {})).rejects.toThrow(
      'no such label',
    )
    expect(countPendingActions(db, accountId)).toBe(0)
    // Local state untouched: the action never happened.
    expect(getThread(db, accountId, 't1')?.labelIds).not.toContain('Nope')
  })
})

describe('processActionQueue', () => {
  let db: DB
  let accountId: number

  beforeEach(() => {
    ;({ db, accountId } = setup())
  })

  it('replays queued actions in the order they were made', async () => {
    enqueueAction(db, accountId, 't1', 'modify', [], ['INBOX'], 1)
    enqueueAction(db, accountId, 't1', 'modify', ['STARRED'], [], 2)
    const { client, calls } = actor()
    const r = await processActionQueue(db, accountId, client, () => {}, 10)
    expect(calls).toEqual(['modify t1 + -INBOX', 'modify t1 +STARRED -'])
    expect(r).toEqual({ sent: 2, dropped: 0 })
    expect(countPendingActions(db, accountId)).toBe(0)
  })

  it('leaves the queue alone while still offline, and backs off', async () => {
    enqueueAction(db, accountId, 't1', 'modify', [], ['INBOX'], 1)
    const { client } = actor(offline)
    const r = await processActionQueue(db, accountId, client, () => {}, 10)
    expect(r).toEqual({ sent: 0, dropped: 0 })
    expect(countPendingActions(db, accountId)).toBe(1)
    // Backed off, so it is no longer due at the same instant.
    expect(claimDueActions(db, accountId, 10)).toHaveLength(0)
  })

  it('stops at the first transient failure rather than burning every retry', async () => {
    enqueueAction(db, accountId, 't1', 'modify', [], ['INBOX'], 1)
    enqueueAction(db, accountId, 't1', 'modify', ['STARRED'], [], 2)
    const { client, calls } = actor(offline)
    await processActionQueue(db, accountId, client, () => {}, 10)
    expect(calls).toHaveLength(1)
    expect(claimDueActions(db, accountId, 10_000_000)).toHaveLength(2)
  })

  it('drops an action Gmail permanently rejects', async () => {
    enqueueAction(db, accountId, 't1', 'modify', ['Gone'], [], 1)
    const reject = (): never => {
      throw Object.assign(new Error('not found'), { status: 404 })
    }
    const { client } = actor(reject)
    const r = await processActionQueue(db, accountId, client, () => {}, 10)
    expect(r).toEqual({ sent: 0, dropped: 1 })
    expect(countPendingActions(db, accountId)).toBe(0)
  })

  it('does nothing and notifies nobody on an empty queue', async () => {
    let notified = 0
    const { client, calls } = actor()
    const r = await processActionQueue(db, accountId, client, () => notified++, 10)
    expect(calls).toEqual([])
    expect(notified).toBe(0)
    expect(r).toEqual({ sent: 0, dropped: 0 })
  })

  it('keeps accounts separate', async () => {
    const other = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
    enqueueAction(db, other, 't9', 'modify', [], ['INBOX'], 1)
    const { client, calls } = actor()
    await processActionQueue(db, accountId, client, () => {}, 10)
    expect(calls).toEqual([])
    expect(countPendingActions(db, other)).toBe(1)
  })
})

describe('backoff', () => {
  it('grows and then caps at five minutes', () => {
    expect(backoffMs(1)).toBe(2_000)
    expect(backoffMs(2)).toBe(4_000)
    expect(backoffMs(3)).toBe(8_000)
    expect(backoffMs(99)).toBe(5 * 60_000)
  })

  it('records the error and the next attempt time', () => {
    const { db, accountId } = setup()
    const id = enqueueAction(db, accountId, 't1', 'modify', [], ['INBOX'], 1)
    failAction(db, id, 'offline', 1_000)
    const [action] = claimDueActions(db, accountId, 10_000_000)
    expect(action.attempts).toBe(1)
    expect(action.lastError).toBe('offline')
    expect(action.nextAttemptAt).toBe(1_000 + 2_000)
  })
})
