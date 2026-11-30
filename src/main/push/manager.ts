import { wsTransport, type PushSocket, type PushTransport } from './transport'
import type { PushConfig } from './config'

export interface PushManagerDeps {
  config: PushConfig
  connectedAccountIds: () => number[]
  accessToken: (accountId: number) => Promise<string>
  armWatch: (accountId: number) => Promise<void>
  onSync: (accountId: number) => void
  transport?: PushTransport
  backoffMs?: (attempt: number) => number
  renewMs?: number
  setTimer?: (fn: () => void, ms: number) => { clear: () => void }
}

const DAY_MS = 24 * 60 * 60 * 1000

interface ConnState {
  sock?: PushSocket
  attempt: number
  reconnect?: { clear: () => void }
  renewTimer?: { clear: () => void }
}

export function startPushManager(deps: PushManagerDeps): { stop: () => void } {
  const transport = deps.transport ?? wsTransport
  const backoffMs = deps.backoffMs ?? ((attempt) => Math.min(30_000, 1000 * 2 ** attempt))
  const renewMs = deps.renewMs ?? DAY_MS
  const setTimer =
    deps.setTimer ??
    ((fn, ms) => {
      const t = setTimeout(fn, ms)
      return { clear: () => clearTimeout(t) }
    })

  let stopped = false
  const conns = new Map<number, ConnState>()

  // Renewal is scheduled per-account, anchored to each successful connect (open),
  // not a single global timer — that keeps timer bookkeeping local to the account's
  // own lifecycle and avoids it interfering with reconnect-timer accounting.
  const scheduleRenew = (accountId: number, state: ConnState): void => {
    state.renewTimer?.clear()
    state.renewTimer = setTimer(() => {
      if (stopped) return
      deps
        .armWatch(accountId)
        .catch((e) => console.warn(`[push] watch renewal failed for account ${accountId}:`, e))
        .finally(() => {
          // stop() may have run while armWatch was in flight; if so, don't schedule a
          // fresh timer that stop() has already finished clearing and can no longer reach.
          if (!stopped) scheduleRenew(accountId, state)
        })
    }, renewMs)
  }

  const connect = (accountId: number): void => {
    if (stopped) return
    const state = conns.get(accountId) ?? { attempt: 0 }
    conns.set(accountId, state)

    let sock: PushSocket
    try {
      sock = transport.connect(deps.config.relayUrl)
    } catch (e) {
      console.warn(`[push] connect threw synchronously for account ${accountId}:`, e)
      if (stopped) return
      const delay = backoffMs(state.attempt++)
      state.reconnect = setTimer(() => connect(accountId), delay)
      return
    }
    state.sock = sock

    sock.onOpen(() => {
      void (async () => {
        try {
          const token = await deps.accessToken(accountId)
          sock.send(JSON.stringify({ type: 'auth', accessToken: token }))
          await deps.armWatch(accountId)
          state.attempt = 0
          scheduleRenew(accountId, state)
          deps.onSync(accountId) // catch-up: pull anything missed while disconnected
        } catch (e) {
          console.warn(`[push] open handshake failed for account ${accountId}:`, e)
        }
      })()
    })

    sock.onMessage((data) => {
      let msg: { type?: string }
      try {
        msg = JSON.parse(data) as { type?: string }
      } catch {
        return
      }
      if (msg.type === 'sync') deps.onSync(accountId)
    })

    sock.onError((e) => console.warn(`[push] socket error for account ${accountId}:`, e))

    sock.onClose(() => {
      state.renewTimer?.clear()
      state.renewTimer = undefined
      if (stopped) return
      const delay = backoffMs(state.attempt++)
      state.reconnect = setTimer(() => connect(accountId), delay)
    })
  }

  for (const id of deps.connectedAccountIds()) connect(id)

  return {
    stop: () => {
      stopped = true
      for (const state of conns.values()) {
        state.reconnect?.clear()
        state.renewTimer?.clear()
        state.sock?.close()
      }
      conns.clear()
    },
  }
}
