// Tests: inbox-type sectioning — groupThreads partitions the loaded page into a
// priority section (unread / starred / important first) plus "everything else",
// and falls back to date buckets for the default inbox type.

import { describe, it, expect } from 'vitest'
import { groupThreads } from '../src/renderer/src/lib/dateGroups'
import type { ThreadRow } from '../src/shared/types'

const NOW = 1_700_000_000_000 // fixed "now" for deterministic date buckets

function thread(id: string, over: Partial<ThreadRow> = {}): ThreadRow {
  return {
    id,
    snippet: '',
    subject: id,
    participants: '',
    lastMessageAt: NOW,
    unread: false,
    labelIds: [],
    ...over,
  }
}

describe('groupThreads', () => {
  it('default type groups by date bucket', () => {
    const groups = groupThreads([thread('a'), thread('b')], 'default', NOW)
    expect(groups).toHaveLength(1)
    expect(groups[0].label).toBe('Today')
    expect(groups[0].items.map((t) => t.id)).toEqual(['a', 'b'])
  })

  it('unread type floats unread into their own section, order preserved', () => {
    const groups = groupThreads(
      [thread('read1'), thread('unread1', { unread: true }), thread('read2'), thread('unread2', { unread: true })],
      'unread',
      NOW,
    )
    expect(groups.map((g) => g.label)).toEqual(['Unread', 'Everything else'])
    expect(groups[0].items.map((t) => t.id)).toEqual(['unread1', 'unread2'])
    expect(groups[1].items.map((t) => t.id)).toEqual(['read1', 'read2'])
  })

  it('starred type sections on the STARRED label', () => {
    const groups = groupThreads(
      [thread('x'), thread('star', { labelIds: ['STARRED'] })],
      'starred',
      NOW,
    )
    expect(groups.map((g) => g.label)).toEqual(['Starred', 'Everything else'])
    expect(groups[0].items.map((t) => t.id)).toEqual(['star'])
  })

  it('important type sections on the IMPORTANT label', () => {
    const groups = groupThreads(
      [thread('imp', { labelIds: ['IMPORTANT'] }), thread('y')],
      'important',
      NOW,
    )
    expect(groups.map((g) => g.label)).toEqual(['Important', 'Everything else'])
    expect(groups[0].items.map((t) => t.id)).toEqual(['imp'])
  })

  it('drops an empty priority section', () => {
    const groups = groupThreads([thread('a'), thread('b')], 'unread', NOW)
    expect(groups.map((g) => g.label)).toEqual(['Everything else'])
  })
})
