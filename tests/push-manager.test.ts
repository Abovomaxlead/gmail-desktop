import { expect, test } from 'vitest'
import { startPushManager, type PushManagerDeps } from '../src/main/push/manager'
import type { PushSocket, PushTransport } from '../src/main/push/transport'

function fakeSocket() {
  const cbs: Record<string, ((arg?: unknown) => void)[]> = { open: [], message: [], close: [], error: [] }
  const sent: string[] = []
  const sock: PushSocket = {
    send: (d) => sent.push(d),
    close: () => cbs.close.forEach((c) => c()),
    onOpen: (c) => cbs.open.push(c),
    onMessage: (c) => cbs.message.push(c as (a?: unknown) => void),
    onClose: (c) => cbs.close.push(c),
    onError: (c) => cbs.error.push(c as (a?: unknown) => void),
  }
  return {
    sock,
    sent,
    fire: (ev: string, arg?: unknown) => cbs[ev].forEach((c) => c(arg)),
  }
}

function baseDeps(transport: PushTransport, over: Partial<PushManagerDeps> = {}): PushManagerDeps {
  return {
    config: { relayUrl: 'wss://r', topicName: 'projects/p/topics/t' },
    connectedAccountIds: () => [7],
    accessToken: async () => 'tok-7',
    armWatch: async () => {},
    onSync: () => {},
    transport,
    setTimer: (fn, _ms) => ({ clear: () => {} }), // never auto-fire timers in tests
    ...over,
  }
}

test('authenticates and arms watch on open, then routes sync to onSync', async () => {
  const f = fakeSocket()
  const transport: PushTransport = { connect: () => f.sock }
  const synced: number[] = []
  const armed: number[] = []
  const mgr = startPushManager(
    baseDeps(transport, { onSync: (id) => synced.push(id), armWatch: async (id) => void armed.push(id) }),
  )

  f.fire('open')
  await new Promise((r) => setTimeout(r, 0)) // let the async open handler resolve

  expect(JSON.parse(f.sent[0])).toEqual({ type: 'auth', accessToken: 'tok-7' })
  expect(armed).toEqual([7])
  expect(synced).toEqual([7]) // catch-up sync on connect

  f.fire('message', JSON.stringify({ type: 'sync', historyId: '42' }))
  expect(synced).toEqual([7, 7])

  mgr.stop()
})

test('reconnects with backoff after close', async () => {
  let connects = 0
  const sockets: ReturnType<typeof fakeSocket>[] = []
  const transport: PushTransport = {
    connect: () => {
      connects++
      const f = fakeSocket()
      sockets.push(f)
      return f.sock
    },
  }
  const timers: (() => void)[] = []
  const mgr = startPushManager(
    baseDeps(transport, { setTimer: (fn) => (timers.push(fn), { clear: () => {} }) }),
  )
  expect(connects).toBe(1)

  sockets[0].fire('close') // schedules a reconnect via setTimer
  expect(timers.length).toBe(1)
  timers[0]() // fire the scheduled reconnect
  expect(connects).toBe(2)

  mgr.stop()
})

test('does not connect when there are no connected accounts', () => {
  let connects = 0
  const transport: PushTransport = { connect: () => (connects++, fakeSocket().sock) }
  const mgr = startPushManager(baseDeps(transport, { connectedAccountIds: () => [] }))
  expect(connects).toBe(0)
  mgr.stop()
})

test('reschedules watch renewal after each successful renewal (recurrence)', async () => {
  const f = fakeSocket()
  const transport: PushTransport = { connect: () => f.sock }
  const armed: number[] = []
  const renewalTimers: (() => void)[] = []
  const mgr = startPushManager(
    baseDeps(transport, {
      armWatch: async (id) => void armed.push(id),
      setTimer: (fn, _ms) => {
        renewalTimers.push(fn)
        return { clear: () => {} }
      },
    }),
  )

  f.fire('open')
  await new Promise((r) => setTimeout(r, 0)) // let the async open handler resolve

  expect(armed).toEqual([7]) // initial arm from the open handshake
  expect(renewalTimers.length).toBe(1) // scheduleRenew registered exactly one timer

  renewalTimers[0]() // fire the captured renewal callback
  await new Promise((r) => setTimeout(r, 0)) // let armWatch().finally() settle

  expect(armed).toEqual([7, 7]) // recurrence: armWatch was invoked again
  expect(renewalTimers.length).toBe(2) // scheduleRenew re-armed a fresh timer

  mgr.stop()
})

test('does not throw when transport.connect throws synchronously, and schedules a reconnect', () => {
  let connects = 0
  const sockets: ReturnType<typeof fakeSocket>[] = []
  const transport: PushTransport = {
    connect: () => {
      connects++
      if (connects === 1) throw new Error('ENOTFOUND relay')
      const f = fakeSocket()
      sockets.push(f)
      return f.sock
    },
  }
  const timers: (() => void)[] = []
  let mgr!: ReturnType<typeof startPushManager>
  expect(() => {
    mgr = startPushManager(baseDeps(transport, { setTimer: (fn) => (timers.push(fn), { clear: () => {} }) }))
  }).not.toThrow()

  expect(connects).toBe(1)
  expect(timers.length).toBe(1) // reconnect scheduled via setTimer after the sync throw

  timers[0]() // fire the scheduled reconnect
  expect(connects).toBe(2) // connect() retried and succeeded this time

  mgr.stop()
})

test('does not crash and does not sync when the open handshake fails', async () => {
  const f = fakeSocket()
  const transport: PushTransport = { connect: () => f.sock }
  const synced: number[] = []
  const armed: number[] = []
  const mgr = startPushManager(
    baseDeps(transport, {
      accessToken: async () => {
        throw new Error('token fetch failed')
      },
      armWatch: async (id) => void armed.push(id),
      onSync: (id) => synced.push(id),
    }),
  )

  f.fire('open')
  await new Promise((r) => setTimeout(r, 0)) // let the async open handler reject and settle

  expect(armed).toEqual([]) // armWatch never reached — accessToken failed first
  expect(synced).toEqual([]) // no catch-up sync for a failed handshake

  mgr.stop()
})
