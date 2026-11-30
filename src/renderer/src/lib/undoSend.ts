/**
 * Undo-send targeting logic for the outbox. Determines which pending outbox
 * entry, if any, the "undo send" shortcut (z / Ctrl+Z) would currently cancel.
 */

import type { OutboxRow } from '../../../shared/types'

/**
 * The outbox row an "undo send" (z / Ctrl+Z) would cancel: the most recent
 * (highest id) entry still pending inside its undo window. Null when nothing
 * is cancellable — the binding's `when` guard keeps the key unclaimed then.
 */
export function undoTarget(outbox: OutboxRow[], now: number): OutboxRow | null {
  let best: OutboxRow | null = null
  for (const o of outbox) {
    if (o.state !== 'pending' || o.nextAttemptAt <= now) continue
    if (best === null || o.id > best.id) best = o
  }
  return best
}
