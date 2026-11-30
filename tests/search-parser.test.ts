// Tests: Search query parser — operator extraction and text tokenization.

import { expect, test } from 'vitest'
import { parseQuery } from '../src/shared/search'

test('plain words become text terms', () => {
  expect(parseQuery('quarterly numbers')).toEqual({
    text: ['quarterly', 'numbers'],
    notText: [],
    anyText: false,
  })
})

test('operators are extracted; quoted values keep spaces', () => {
  const pq = parseQuery('from:bob@x.com subject:"q3 report" is:unread is:starred has:attachment label:Clients rest')
  expect(pq.from).toBe('bob@x.com')
  expect(pq.subject).toBe('q3 report')
  expect(pq.unread).toBe(true)
  expect(pq.starred).toBe(true)
  expect(pq.hasAttachment).toBe(true)
  expect(pq.label).toBe('Clients')
  expect(pq.text).toEqual(['rest'])
})

test('is:/has: values case-fold', () => {
  expect(parseQuery('is:UNREAD').unread).toBe(true)
})

test('before/after parse yyyy/mm/dd to epoch ms', () => {
  const pq = parseQuery('after:2026/01/15 before:2026/02/01')
  expect(pq.after).toBe(Date.UTC(2026, 0, 15))
  expect(pq.before).toBe(Date.UTC(2026, 1, 1))
})

test('unknown operators and malformed dates fall through as text', () => {
  expect(parseQuery('weird:thing after:soon').text).toEqual(['weird:thing', 'after:soon'])
})

// --- extended operator set ---

// A fixed "now" so relative ages are deterministic.
const NOW = Date.UTC(2026, 6, 30)
const DAY = 86_400_000

test('cc and filename are extracted', () => {
  const pq = parseQuery('cc:ada@x.com filename:report.pdf')
  expect(pq.cc).toBe('ada@x.com')
  expect(pq.filename).toBe('report.pdf')
})

test('is:read is the inverse of is:unread, not a text term', () => {
  expect(parseQuery('is:read').unread).toBe(false)
  expect(parseQuery('is:unread').unread).toBe(true)
})

test('is:important and is:muted are extracted', () => {
  expect(parseQuery('is:important').important).toBe(true)
  expect(parseQuery('is:muted').muted).toBe(true)
})

test('in: maps known scopes and treats anything else as a label', () => {
  expect(parseQuery('in:spam').scope).toBe('spam')
  expect(parseQuery('in:anywhere').scope).toBe('anywhere')
  expect(parseQuery('in:Clients').label).toBe('Clients')
  expect(parseQuery('in:Clients').scope).toBeUndefined()
})

test('category: maps onto the CATEGORY_ label', () => {
  expect(parseQuery('category:promotions').label).toBe('CATEGORY_PROMOTIONS')
})

test('newer_than/older_than resolve against the supplied now', () => {
  expect(parseQuery('newer_than:7d', NOW).after).toBe(NOW - 7 * DAY)
  expect(parseQuery('older_than:1y', NOW).before).toBe(NOW - 365 * DAY)
  expect(parseQuery('older_than:3m', NOW).before).toBe(NOW - 90 * DAY)
})

test('malformed relative ages fall through as text', () => {
  expect(parseQuery('newer_than:soon', NOW).text).toEqual(['newer_than:soon'])
})

test('after/before also accept ISO dashes', () => {
  expect(parseQuery('after:2026-01-15').after).toBe(Date.UTC(2026, 0, 15))
})

test('a leading dash excludes a text term', () => {
  const pq = parseQuery('invoice -draft')
  expect(pq.text).toEqual(['invoice'])
  expect(pq.notText).toEqual(['draft'])
})

test('a negated label becomes notLabel', () => {
  expect(parseQuery('-label:Clients').notLabel).toBe('Clients')
  expect(parseQuery('-in:Clients').notLabel).toBe('Clients')
})

test('a negated operator we cannot invert is kept as an excluded term', () => {
  expect(parseQuery('-from:bob@x.com').notText).toEqual(['from:bob@x.com'])
})

test('bare OR marks the text terms as alternatives', () => {
  const pq = parseQuery('invoice OR quote')
  expect(pq.text).toEqual(['invoice', 'quote'])
  expect(pq.anyText).toBe(true)
})

test('a bare AND is accepted and changes nothing', () => {
  const pq = parseQuery('invoice AND quote')
  expect(pq.text).toEqual(['invoice', 'quote'])
  expect(pq.anyText).toBe(false)
})

test('a lone dash stays a text term', () => {
  expect(parseQuery('-').text).toEqual(['-'])
})

test('from/to/cc "me" resolve to the signed-in address', () => {
  const pq = parseQuery('from:me to:ME cc:me', 0, 'ada@x.com')
  expect(pq.from).toBe('ada@x.com')
  expect(pq.to).toBe('ada@x.com')
  expect(pq.cc).toBe('ada@x.com')
})

test('"me" is left alone when no signed-in address is given', () => {
  expect(parseQuery('from:me').from).toBe('me')
})
