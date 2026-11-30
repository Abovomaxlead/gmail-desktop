// Tests: Search UI query helpers — chip toggling plus the advanced search
// panel's field→query and query→field conversions.

import { expect, test } from 'vitest'
import {
  buildQuery,
  EMPTY_FIELDS,
  fieldsFromQuery,
  hasToken,
  toggleToken,
  type SearchFields,
} from '../src/renderer/src/lib/searchQuery'

const fields = (over: Partial<SearchFields> = {}): SearchFields => ({ ...EMPTY_FIELDS, ...over })

test('toggling a chip adds it, then removes it again', () => {
  const added = toggleToken('tom', 'has:attachment')
  expect(added).toBe('tom has:attachment')
  expect(hasToken(added, 'has:attachment')).toBe(true)
  expect(toggleToken(added, 'has:attachment')).toBe('tom')
})

test('chip toggling is case-insensitive and keeps the rest of the query', () => {
  expect(hasToken('tom HAS:Attachment', 'has:attachment')).toBe(true)
  expect(toggleToken('tom HAS:Attachment newer_than:7d', 'has:attachment')).toBe('tom newer_than:7d')
})

test('toggling a chip on an empty box yields just the operator', () => {
  expect(toggleToken('', 'from:me')).toBe('from:me')
})

test('buildQuery writes operators, flags and excluded words', () => {
  expect(
    buildQuery(
      fields({
        from: 'bob@x.com',
        subject: 'q3 report',
        hasWords: 'budget final',
        notWords: 'draft',
        hasAttachment: true,
        unread: true,
        within: '7d',
        scope: 'inbox',
      }),
    ),
  ).toBe('from:bob@x.com subject:"q3 report" has:attachment is:unread newer_than:7d in:inbox budget final -draft')
})

test('buildQuery is empty when nothing is filled in', () => {
  expect(buildQuery(fields())).toBe('')
})

test('already-negated excluded words are not double-negated', () => {
  expect(buildQuery(fields({ notWords: '-draft old' }))).toBe('-draft -old')
})

test('fieldsFromQuery reads a query back into the panel', () => {
  expect(fieldsFromQuery('from:bob@x.com subject:"q3 report" has:attachment newer_than:7d in:trash hello -draft')).toEqual(
    fields({
      from: 'bob@x.com',
      subject: 'q3 report',
      hasAttachment: true,
      within: '7d',
      scope: 'trash',
      hasWords: 'hello',
      notWords: 'draft',
    }),
  )
})

test('operators the panel has no field for survive as free text', () => {
  const f = fieldsFromQuery('label:Clients filename:report.pdf tom')
  expect(f.hasWords).toBe('label:Clients filename:report.pdf tom')
  expect(buildQuery(f)).toBe('label:Clients filename:report.pdf tom')
})

test('an unsupported relative age stays free text rather than silently changing', () => {
  expect(fieldsFromQuery('newer_than:2w').within).toBe('')
  expect(fieldsFromQuery('newer_than:2w').hasWords).toBe('newer_than:2w')
})

test('a round trip through the panel preserves the query', () => {
  const query = 'from:me is:starred newer_than:1m in:anywhere invoice -reminder'
  expect(buildQuery(fieldsFromQuery(query))).toBe(query)
})
