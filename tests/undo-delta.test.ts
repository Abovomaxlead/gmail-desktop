/**
 * Tests for the pure undo delta logic (shared/undo.ts): inverting the label
 * mutation an action applied, without inventing label state that was never there.
 */
import { describe, expect, it } from 'vitest'
import { inverseDelta, isEmptyDelta } from '../src/shared/undo'

describe('inverseDelta', () => {
  it('re-adds a label the action removed', () => {
    // Archive: −INBOX on an inbox thread.
    expect(inverseDelta(['INBOX', 'UNREAD'], { add: [], remove: ['INBOX'] })).toEqual({
      add: ['INBOX'],
      remove: [],
    })
  })

  it('removes a label the action added', () => {
    // Star.
    expect(inverseDelta(['INBOX'], { add: ['STARRED'], remove: [] })).toEqual({
      add: [],
      remove: ['STARRED'],
    })
  })

  it('inverts both directions at once', () => {
    // Report spam: +SPAM −INBOX.
    expect(inverseDelta(['INBOX'], { add: ['SPAM'], remove: ['INBOX'] })).toEqual({
      add: ['INBOX'],
      remove: ['SPAM'],
    })
  })

  it('does not file a thread into a label it never had', () => {
    // Archiving an already-archived thread must not put it in the inbox on undo.
    expect(inverseDelta(['Label_7'], { add: [], remove: ['INBOX'] })).toEqual({ add: [], remove: [] })
  })

  it('does not remove a label the thread already carried', () => {
    // Marking an already-starred thread starred: undo must leave the star alone.
    expect(inverseDelta(['INBOX', 'STARRED'], { add: ['STARRED'], remove: [] })).toEqual({
      add: [],
      remove: [],
    })
  })

  it('handles a move: back to the old label, off the new one', () => {
    expect(inverseDelta(['INBOX', 'Label_old'], { add: ['Label_new'], remove: ['Label_old'] })).toEqual({
      add: ['Label_old'],
      remove: ['Label_new'],
    })
  })

  it('is a no-op for an empty applied delta', () => {
    expect(inverseDelta(['INBOX'], { add: [], remove: [] })).toEqual({ add: [], remove: [] })
  })

  it('keeps multiple labels in the order the action listed them', () => {
    expect(inverseDelta(['A', 'B'], { add: [], remove: ['B', 'A'] })).toEqual({ add: ['B', 'A'], remove: [] })
  })
})

describe('isEmptyDelta', () => {
  it('is true only when nothing would change', () => {
    expect(isEmptyDelta({ add: [], remove: [] })).toBe(true)
    expect(isEmptyDelta({ add: ['INBOX'], remove: [] })).toBe(false)
    expect(isEmptyDelta({ add: [], remove: ['SPAM'] })).toBe(false)
  })
})
