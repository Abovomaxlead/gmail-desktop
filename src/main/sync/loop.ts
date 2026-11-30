/**
 * Top-level sync orchestrator for all connected accounts. On a periodic timer (and on
 * demand via `tickNow`, e.g. F9), for every connected account it wakes due snoozes,
 * replays any thread actions queued while offline, runs
 * one delta + label sync pass (guarded so overlapping ticks don't double-run), and pumps
 * the per-account backfill queue with a delay between pages until each account catches
 * up on history.
 */

import type { DB } from '../store/db'
import type { AppContext } from '../context'
import type { GmailApiLabel } from '../gmail/api-types'
import { listAccounts } from '../store/accounts'
import { getSyncState } from '../store/sync-state'
import { runDelta, type DeltaClient, type NewInboxMessage } from './delta'
import { backfillStep, type BackfillClient } from './backfill'
import { syncLabels } from './labels'
import { wakeDueSnoozes } from './snooze'
import type { ThreadActor } from './actions'
import { processActionQueue } from './offline-actions'

export interface SyncLoopClient extends DeltaClient, BackfillClient, ThreadActor {
  listLabels(): Promise<GmailApiLabel[]>
}

/**
 * Runs delta + label sync for a single account, swallowing (and logging) errors from
 * each phase independently so a delta failure doesn't skip the label sync and vice versa.
 */
async function runAccountDeltaAndLabels(
  db: DB,
  accountId: number,
  email: string,
  client: SyncLoopClient,
  notify: () => void,
  onNewMail: (news: NewInboxMessage[]) => void,
  notifyLabels: () => void,
): Promise<void> {
  // Drain first: actions the user took while offline must reach Gmail before the
  // delta pull, or the pull would hand back the pre-action labels and the local
  // store would appear to undo them.
  try {
    await processActionQueue(db, accountId, client, notify)
  } catch (e) {
    console.warn(`[sync] action queue failed for ${email}:`, e)
  }
  try {
    await runDelta(db, accountId, client, notify, (n) => onNewMail([n]))
  } catch (e) {
    console.warn(`[sync] delta failed for ${email}:`, e)
  }
  try {
    await syncLabels(db, accountId, client, notifyLabels)
  } catch (e) {
    console.warn(`[sync] label sync failed for ${email}:`, e)
  }
}

/**
 * The single per-account concurrency guard shared by every trigger (periodic interval,
 * tickNow, and push-driven tickAccount): only one `run` may be in flight for a given
 * accountId at a time. A trigger that arrives while one is in flight is coalesced into
 * a single pending rerun, which fires once immediately after the in-flight run finishes.
 *
 * The rerun is NOT a blind re-invocation of the same `run` closure (that would replay a
 * stale client/email against an account that may have disconnected while the first pass
 * was in flight). Instead the caller supplies `rerun`, which re-enters the caller's own
 * entry point (`tickAccount`) so connection state is re-checked before anything runs.
 */
function withAccountGuard(accountId: number, run: () => Promise<void>, rerun: () => void): Promise<void> {
  if (accountRunning.has(accountId)) {
    accountRerun.add(accountId)
    return Promise.resolve()
  }
  accountRunning.add(accountId)
  return run().finally(() => {
    accountRunning.delete(accountId)
    if (accountRerun.delete(accountId)) {
      rerun()
    }
  })
}

async function pumpBackfill(
  db: DB,
  accountId: number,
  client: SyncLoopClient,
  notify: () => void,
  gapMs: number,
): Promise<void> {
  for (;;) {
    const r = await backfillStep(db, accountId, client, notify)
    if (r === 'done') return
    await new Promise((res) => setTimeout(res, gapMs))
  }
}

const backfilling = new Set<number>()
const accountRunning = new Set<number>()
const accountRerun = new Set<number>()

export interface SyncLoopHandle {
  timer: NodeJS.Timeout
  /**
   * Runs one full pass immediately (F9 / sync-now): delta + labels for every
   * connected account, snooze wake, backfill pump. Same closure the interval
   * calls, so the no-overlap guards apply — a pass already in flight is not
   * doubled, the demand just falls through to it.
   */
  tickNow: () => void
  /** Runs delta + labels for a single account on demand (push trigger). */
  tickAccount: (accountId: number) => void
}

export function startSyncLoop(
  ctx: AppContext,
  clientForAccount: (accountId: number) => SyncLoopClient,
  hooks: {
    onNewMail: (accountId: number, news: NewInboxMessage[]) => void
    onSnoozeWake: (accountId: number, threadId: string, subject: string) => void
  },
  deltaMs = 45_000,
  backfillGapMs = 2_000,
): SyncLoopHandle {
  const tick = (): void => {
    void wakeDueSnoozes(
      ctx.db,
      (id) => clientForAccount(id),
      (accountId) => {
        ctx.broadcast({ scope: 'threads', accountId })
        ctx.broadcast({ scope: 'snoozes', accountId })
      },
      hooks.onSnoozeWake,
    ).catch((e) => console.warn('[snooze]', e))
    // Deliberate fan-out: each connected account ticks independently and concurrently
    // (own per-account guard) — accounts are wholly independent and each has its own
    // Gmail API quota, so there's no benefit to serializing them.
    for (const a of listAccounts(ctx.db).filter((a) => a.connectionState === 'connected')) {
      tickAccount(a.id)
    }
    for (const a of listAccounts(ctx.db).filter((a) => a.connectionState === 'connected')) {
      if (getSyncState(ctx.db, a.id).backfillDone || backfilling.has(a.id)) continue
      backfilling.add(a.id)
      pumpBackfill(ctx.db, a.id, clientForAccount(a.id), () => ctx.broadcast({ scope: 'threads', accountId: a.id }), backfillGapMs)
        .then(() => ctx.broadcast({ scope: 'sync', accountId: a.id }))
        .catch((e) => console.warn(`[sync] backfill paused for ${a.email}:`, e))
        .finally(() => backfilling.delete(a.id))
    }
  }
  const tickAccount = (accountId: number): void => {
    const a = listAccounts(ctx.db).find((x) => x.id === accountId && x.connectionState === 'connected')
    if (!a) return
    void withAccountGuard(
      accountId,
      () =>
        runAccountDeltaAndLabels(
          ctx.db,
          accountId,
          a.email,
          clientForAccount(accountId),
          () => ctx.broadcast({ scope: 'threads', accountId }),
          (news) => hooks.onNewMail(accountId, news),
          () => ctx.broadcast({ scope: 'labels', accountId }),
        ),
      // Coalesced rerun re-enters tickAccount rather than blindly replaying `run`, so it
      // re-checks connection state and picks up a fresh client/email if the account is
      // still connected — and simply no-ops if it disconnected while the pass was in flight.
      () => tickAccount(accountId),
    )
  }
  tick()
  return { timer: setInterval(tick, deltaMs), tickNow: tick, tickAccount }
}
