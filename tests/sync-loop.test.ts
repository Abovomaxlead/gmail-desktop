// Tests: Sync loop — delta sync ticks and error isolation.

import { afterEach, expect, test, vi } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount, setConnectionState } from '../src/main/store/accounts'
import { setHistoryId } from '../src/main/store/sync-state'
import { startSyncLoop, type SyncLoopClient } from '../src/main/sync/loop'
import type { AppContext } from '../src/main/context'

function stubClient(overrides: Partial<SyncLoopClient> = {}): SyncLoopClient {
  return {
    getProfile: async () => ({ emailAddress: 'me@x.com', historyId: '1' }),
    listHistory: async () => ({ historyId: '2', history: [] }),
    listInboxThreads: async () => [],
    listThreadStubs: async () => ({ threads: [] }),
    getThreadMetadata: async () => ({ id: 't', messages: [] }),
    getThreadFull: async () => ({ id: 't', messages: [] }),
    listLabels: async () => [],
    modifyThread: async () => {},
    trashThread: async () => {},
    ...overrides,
  }
}

test('startSyncLoop syncs only connected accounts and skips disconnected ones', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
  setConnectionState(db, b, 'reconnect_needed')
  setHistoryId(db, a, '1')
  setHistoryId(db, b, '1')
  const hit: number[] = []
  const ctx = { db, broadcast: () => {} } as unknown as AppContext
  // The construction-time tick() is the real production fan-out (used by both the
  // periodic interval and sync-now) — no test-only wrapper involved.
  const { timer } = startSyncLoop(
    ctx,
    (id) => stubClient({ listHistory: async () => (hit.push(id), { historyId: '2', history: [] }) }),
    { onNewMail: () => {}, onSnoozeWake: () => {} },
    1_000_000,
    1_000_000,
  )
  try {
    await new Promise((r) => setTimeout(r, 0))
    await new Promise((r) => setTimeout(r, 0))
    expect(hit).toEqual([a])
  } finally {
    clearInterval(timer)
  }
})

test('a failing account does not block the others', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@x.com', Buffer.from('rt')).id
  setHistoryId(db, a, '1')
  setHistoryId(db, b, '1')
  const ok: number[] = []
  const ctx = { db, broadcast: () => {} } as unknown as AppContext
  const { timer } = startSyncLoop(
    ctx,
    (id) =>
      stubClient({
        listHistory: async () => {
          if (id === a) throw new Error('boom')
          ok.push(id)
          return { historyId: '2', history: [] }
        },
      }),
    { onNewMail: () => {}, onSnoozeWake: () => {} },
    1_000_000,
    1_000_000,
  )
  try {
    await new Promise((r) => setTimeout(r, 0))
    await new Promise((r) => setTimeout(r, 0))
    expect(ok).toEqual([b])
  } finally {
    clearInterval(timer)
  }
})

afterEach(() => {
  vi.useRealTimers()
})

test('startSyncLoop does not start a new delta pass while one is still in flight', async () => {
  vi.useFakeTimers()
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, a, '1')

  let calls = 0
  let active = 0
  let maxConcurrent = 0
  let releaseFirstCall: (() => void) | undefined
  const firstCallGate = new Promise<void>((resolve) => {
    releaseFirstCall = resolve
  })
  const client = stubClient({
    listHistory: async () => {
      calls++
      active++
      maxConcurrent = Math.max(maxConcurrent, active)
      if (calls === 1) await firstCallGate
      active--
      return { historyId: '2', history: [] }
    },
  })
  const ctx = { db, broadcast: () => {} } as unknown as AppContext

  const { timer } = startSyncLoop(ctx, () => client, { onNewMail: () => {}, onSnoozeWake: () => {} }, 10, 1_000_000)
  try {
    // The initial tick() starts the first (hanging) delta pass. The pass first
    // awaits the offline action queue (a no-op with nothing queued), so the delta
    // call itself lands one microtask later.
    await Promise.resolve()
    expect(calls).toBe(1)

    // Advance through several intervals while the first pass is still pending: no overlap allowed.
    // Each interval firing routes through the same per-account guard as tickAccount, so these
    // demands collapse into a single pending rerun instead of starting concurrent passes.
    await vi.advanceTimersByTimeAsync(35)
    expect(calls).toBe(1)
    expect(maxConcurrent).toBe(1)

    // Let the first pass finish: the coalesced rerun (queued by the interval firings above) fires
    // immediately (call #2), and by the time the next scheduled interval tick lands it is idle
    // again and starts a fresh pass (call #3) — but never two deltas in flight at once.
    releaseFirstCall!()
    await vi.advanceTimersByTimeAsync(10)
    expect(calls).toBe(3)
    expect(maxConcurrent).toBe(1)
  } finally {
    clearInterval(timer)
  }
})

test('tickNow runs a pass on demand but never doubles one in flight', async () => {
  vi.useFakeTimers()
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, a, '1')

  let calls = 0
  let active = 0
  let maxConcurrent = 0
  let releaseFirstCall: (() => void) | undefined
  const firstCallGate = new Promise<void>((resolve) => {
    releaseFirstCall = resolve
  })
  const client = stubClient({
    listHistory: async () => {
      calls++
      active++
      maxConcurrent = Math.max(maxConcurrent, active)
      if (calls === 1) await firstCallGate
      active--
      return { historyId: '2', history: [] }
    },
  })
  const ctx = { db, broadcast: () => {} } as unknown as AppContext

  // Interval effectively never fires: only tickNow drives passes here.
  const { timer, tickNow } = startSyncLoop(ctx, () => client, { onNewMail: () => {}, onSnoozeWake: () => {} }, 1_000_000, 1_000_000)
  try {
    await Promise.resolve()
    expect(calls).toBe(1) // the initial tick's (hanging) pass

    // Demand a sync while the first pass is still in flight: guarded, no overlap — coalesced
    // into a single pending rerun via the same per-account guard tickAccount uses.
    tickNow()
    await vi.advanceTimersByTimeAsync(0)
    expect(calls).toBe(1)
    expect(maxConcurrent).toBe(1)

    // Once the first pass finishes, the coalesced rerun (queued by the tickNow() above) fires
    // immediately (call #2). By the time the explicit tickNow() below runs, that rerun has
    // already completed, so it starts a genuinely new, third pass — but still never overlapping.
    releaseFirstCall!()
    await vi.advanceTimersByTimeAsync(0)
    tickNow()
    await vi.advanceTimersByTimeAsync(0)
    expect(calls).toBe(3)
    expect(maxConcurrent).toBe(1)
  } finally {
    clearInterval(timer)
  }
})

test('tickAccount coalesces overlapping triggers into one rerun', async () => {
  const db = openDb(':memory:')
  const acc = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, acc, '1')
  // Start disconnected so startSyncLoop's immediate tick() skips this account
  // (tick() filters to connected accounts). We connect it after construction
  // so only tickAccount drives the gated listHistory below.
  setConnectionState(db, acc, 'reconnect_needed')

  let active = 0
  let maxConcurrent = 0
  let runs = 0
  let release: () => void = () => {}
  const gate = () => new Promise<void>((r) => (release = r))

  const handle = startSyncLoop(
    { db, broadcast: () => {} } as unknown as AppContext,
    () =>
      stubClient({
        listHistory: async () => {
          runs++
          active++
          maxConcurrent = Math.max(maxConcurrent, active)
          await gate()
          active--
          return { historyId: '2', history: [] }
        },
      }),
    { onNewMail: () => {}, onSnoozeWake: () => {} },
    999_999, // long interval so the interval timer never fires during the test
  )
  clearInterval(handle.timer)
  setConnectionState(db, acc, 'connected') // now eligible for tickAccount

  handle.tickAccount(acc) // starts run #1
  handle.tickAccount(acc) // in-flight -> should queue exactly one rerun
  handle.tickAccount(acc) // still in-flight -> collapses into the same single rerun
  await Promise.resolve()
  release() // finish run #1
  await new Promise((r) => setTimeout(r, 0))
  release() // finish the single rerun
  await new Promise((r) => setTimeout(r, 0))

  expect(maxConcurrent).toBe(1) // never two deltas for one account at once
  expect(runs).toBe(2) // original + exactly one coalesced rerun
})

test('a push tickAccount for an account already mid-flight from the periodic pass does not start a second concurrent delta', async () => {
  const db = openDb(':memory:')
  const acc = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, acc, '1')

  let active = 0
  let maxConcurrent = 0
  let runs = 0
  let release: () => void = () => {}
  const gate = () => new Promise<void>((r) => (release = r))

  const handle = startSyncLoop(
    { db, broadcast: () => {} } as unknown as AppContext,
    () =>
      stubClient({
        listHistory: async () => {
          runs++
          active++
          maxConcurrent = Math.max(maxConcurrent, active)
          await gate()
          active--
          return { historyId: '2', history: [] }
        },
      }),
    { onNewMail: () => {}, onSnoozeWake: () => {} },
    999_999, // long interval so the timer never fires again during the test
  )
  clearInterval(handle.timer)

  // The construction-time tick() started the periodic delta pass (run #1), gated
  // in-flight on the manually released promise inside listHistory. The pass first
  // awaits the offline action queue, so flush a microtask before counting.
  await Promise.resolve()
  expect(runs).toBe(1)

  // A push arrives for the SAME account while the periodic pass is still in flight.
  handle.tickAccount(acc)
  await Promise.resolve()

  // Critical: the push must NOT start a second concurrent runDelta for this account.
  expect(maxConcurrent).toBe(1)
  expect(runs).toBe(1) // the push was coalesced, not run immediately

  release() // finish the in-flight periodic pass
  await new Promise((r) => setTimeout(r, 0))

  expect(runs).toBe(2) // exactly one coalesced rerun fired once the periodic pass finished
  expect(maxConcurrent).toBe(1) // still never more than one concurrent delta for this account

  release() // finish the coalesced rerun
  await new Promise((r) => setTimeout(r, 0))
  expect(runs).toBe(2) // no further reruns
})

test('a coalesced rerun re-checks connection state and skips an account that disconnected mid-flight', async () => {
  const db = openDb(':memory:')
  const acc = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, acc, '1')

  let runs = 0
  let release: () => void = () => {}
  const gate = () => new Promise<void>((r) => (release = r))

  const handle = startSyncLoop(
    { db, broadcast: () => {} } as unknown as AppContext,
    () =>
      stubClient({
        listHistory: async () => {
          runs++
          await gate()
          return { historyId: '2', history: [] }
        },
      }),
    { onNewMail: () => {}, onSnoozeWake: () => {} },
    999_999, // long interval so the timer never fires again during the test
  )
  clearInterval(handle.timer)

  // The construction-time tick() started run #1, gated in-flight. The pass first
  // awaits the offline action queue, so flush a microtask before counting.
  await Promise.resolve()
  expect(runs).toBe(1)

  // A push arrives for the same account while the pass is still in flight: it can't run
  // immediately (guarded), so it queues exactly one coalesced rerun.
  handle.tickAccount(acc)
  await Promise.resolve()
  expect(runs).toBe(1) // still just the original pass, rerun is only queued

  // The account disconnects before the in-flight pass finishes.
  setConnectionState(db, acc, 'reconnect_needed')

  release() // finish the in-flight pass; the queued rerun fires next
  await new Promise((r) => setTimeout(r, 0))
  await new Promise((r) => setTimeout(r, 0))

  // The coalesced rerun must re-validate connection state (same guarantee as any other
  // tickAccount trigger) instead of blindly replaying the stale run closure — since the
  // account is now disconnected, it must be skipped, not fired as a second delta.
  expect(runs).toBe(1)
})
