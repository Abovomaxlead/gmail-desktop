// Tests: Undo send — selecting cancellable pending messages.

import { expect, test } from 'vitest'
import type { OutboxRow } from '../src/shared/types'
import { undoTarget } from '../src/renderer/src/lib/undoSend'

function row(id: number, state: OutboxRow['state'], nextAttemptAt: number): OutboxRow {
  return {
    id,
    accountId: 1,
    payload: { from: 'me@example.com', to: ['you@example.com'], cc: [], bcc: [], subject: 'hi', text: '', html: '', attachments: [] },
    state,
    attempts: 0,
    nextAttemptAt,
    lastError: null,
  }
}

test('picks the most recent pending row still inside its undo window', () => {
  expect(undoTarget([row(1, 'pending', 5_000), row(2, 'pending', 6_000)], 1_000)?.id).toBe(2)
  // Order in the array must not matter — recency is the id.
  expect(undoTarget([row(2, 'pending', 6_000), row(1, 'pending', 5_000)], 1_000)?.id).toBe(2)
})

test('ignores expired windows and non-pending states', () => {
  const rows = [row(1, 'pending', 900), row(2, 'sending', 5_000), row(3, 'failed', 5_000), row(4, 'sent', 5_000)]
  expect(undoTarget(rows, 1_000)).toBeNull()
})

test('boundary: a row firing exactly now is no longer cancellable', () => {
  expect(undoTarget([row(1, 'pending', 1_000)], 1_000)).toBeNull()
})

test('empty outbox has no undo target', () => {
  expect(undoTarget([], 1_000)).toBeNull()
})
